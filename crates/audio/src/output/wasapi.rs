//! Windows output through WASAPI.
//!
//! Exclusive mode hands the driver the file's own sample rate and word
//! length. Shared mode goes through the Windows mixer and is used when the
//! listener asks for it or when the device refuses exclusive access.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use crossbeam_channel::{bounded, Sender};
use rtrb::Consumer;
use wasapi::{
    AudioClient, Device, DeviceEnumerator, Direction, SampleType, ShareMode, StreamMode,
    WasapiError, WaveFormat,
};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

use super::{Backend, Renderer, Sample, Stream, StreamShared, StreamSpec};
use crate::types::*;

pub struct Wasapi;

fn com() {
    // Harmless when the thread is already initialised, whatever its model.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// PKEY_Device_EnumeratorName: the bus the endpoint is attached to.
const BUS_KEY: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 24,
};

fn bus_of(id: &str) -> String {
    let read = || -> windows::core::Result<String> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDevice(&HSTRING::from(id))?;
            Ok(dev.OpenPropertyStore(STGM_READ)?.GetValue(&BUS_KEY)?.to_string())
        }
    };
    read().unwrap_or_default().to_uppercase()
}

fn is_bluetooth(bus: &str) -> bool {
    bus.starts_with("BTH")
}

fn find(id: Option<&str>) -> Result<Device> {
    let en = DeviceEnumerator::new()?;
    match id {
        Some(id) => en
            .get_device(id)
            .map_err(|_| anyhow!("The selected output device is not connected.")),
        None => en
            .get_default_device(Direction::Render)
            .map_err(|_| anyhow!("Windows has no audio output device.")),
    }
}

const BUSY: &str = "Another app has exclusive use of this device.";

fn hresult(e: &WasapiError) -> u32 {
    match e {
        WasapiError::Windows(w) => w.code().0 as u32,
        _ => 0,
    }
}

fn explain(e: &WasapiError, rate: u32) -> String {
    match hresult(e) {
        0x8889_000A => BUSY.into(),
        0x8889_0008 => format!("The device doesn't accept {} kHz in exclusive mode.", rate as f64 / 1000.0),
        0x8889_000E => "Exclusive mode is turned off for this device in Windows sound settings.".into(),
        0x8889_0004 => "The output device was disconnected.".into(),
        0x8889_0010 => "The Windows audio service isn't running.".into(),
        _ => match e {
            WasapiError::UnsupportedFormat => {
                format!("The device doesn't accept {} kHz in exclusive mode.", rate as f64 / 1000.0)
            }
            _ => format!("The device refused exclusive mode ({e})."),
        },
    }
}

fn wave(sample: Sample, rate: u32, ch: u32) -> WaveFormat {
    let (store, valid, ty) = match sample {
        Sample::I16 => (16, 16, SampleType::Int),
        Sample::I24 => (24, 24, SampleType::Int),
        Sample::I32 { valid } => (32, valid as usize, SampleType::Int),
        Sample::F32 => (32, 32, SampleType::Float),
    };
    WaveFormat::new(store, valid, ty, rate as usize, ch as usize, None)
}

/// Device formats in order of preference: first those that hold every source
/// bit, smallest first, then the widest of what's left.
fn candidates(bits: u32) -> Vec<Sample> {
    let all = [
        Sample::I16,
        Sample::I24,
        Sample::I32 { valid: 24 },
        Sample::I32 { valid: 32 },
    ];
    let mut v: Vec<_> = all.iter().copied().filter(|s| s.valid_bits() >= bits).collect();
    v.extend(all.iter().rev().copied().filter(|s| s.valid_bits() < bits));
    v
}

struct Opened {
    client: AudioClient,
    sample: Sample,
    channels: u32,
    desc: OutputDesc,
}

fn open_exclusive(dev: &Device, cfg: &OutputConfig, spec: &StreamSpec) -> Result<(AudioClient, Sample, u32), String> {
    let probe = dev.get_iaudioclient().map_err(|e| explain(&e, spec.rate))?;
    let mut layouts = vec![spec.channels];
    if spec.channels == 1 {
        layouts.push(2);
    }
    let mut last = format!("The device doesn't accept {} kHz in exclusive mode.", spec.rate as f64 / 1000.0);
    for ch in layouts {
        for sample in candidates(spec.bits) {
            let Ok(fmt) = probe.is_supported_exclusive_with_quirks(&wave(sample, spec.rate, ch)) else {
                continue;
            };
            let mut client = dev.get_iaudioclient().map_err(|e| explain(&e, spec.rate))?;
            let (def, min) = client.get_device_period().map_err(|e| explain(&e, spec.rate))?;
            // Event-driven streams hold two such buffers. Drivers cap the size.
            let mut want = (cfg.buffer_ms as i64 * 10_000 / 2).clamp(min, 500_000).max(min);
            loop {
                let period = client
                    .calculate_aligned_period_near(want, Some(128), &fmt)
                    .unwrap_or(want);
                let mode = StreamMode::EventsExclusive { period_hns: period };
                match client.initialize_client(&fmt, Direction::Render, mode, None) {
                    Ok(()) => return Ok((client, sample, ch)),
                    Err(e) => {
                        last = explain(&e, spec.rate);
                        // Busy or forbidden won't change with another format.
                        if matches!(hresult(&e), 0x8889_000A | 0x8889_000E | 0x8889_0004) {
                            return Err(last);
                        }
                        if want <= def {
                            break;
                        }
                        want = def;
                        client = dev.get_iaudioclient().map_err(|e| explain(&e, spec.rate))?;
                    }
                }
            }
        }
    }
    Err(last)
}

fn open_shared(dev: &Device, cfg: &OutputConfig, spec: &StreamSpec) -> Result<(AudioClient, Sample, u32)> {
    let mut client = dev.get_iaudioclient()?;
    let mix_ch = client.get_mixformat()?.get_nchannels() as u32;
    let ch = if spec.channels == 1 && mix_ch >= 2 { 2 } else { spec.channels };
    let fmt = wave(Sample::F32, spec.rate, ch);
    client
        .initialize_client(
            &fmt,
            Direction::Render,
            StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: cfg.buffer_ms.max(20) as i64 * 10_000,
            },
            None,
        )
        .map_err(|e| anyhow!(match hresult(&e) {
            0x8889_000A => BUSY.to_string(),
            0x8889_0004 => "The output device was disconnected.".to_string(),
            0x8889_0010 => "The Windows audio service isn't running.".to_string(),
            _ => format!("Windows couldn't open the device ({e})."),
        }))?;
    Ok((client, Sample::F32, ch))
}

fn open_stream(cfg: &OutputConfig, spec: &StreamSpec) -> Result<Opened> {
    let dev = find(cfg.device_id.as_deref())?;
    let id = dev.get_id()?;
    let bluetooth = is_bluetooth(&bus_of(&id));
    let mut fallback = None;
    let mut got = None;
    if cfg.exclusive {
        // Windows can take a moment to let go of a stream that just closed.
        let mut tries = 0;
        let result = loop {
            match open_exclusive(&dev, cfg, spec) {
                Err(why) if why == BUSY && tries < 5 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(60));
                }
                r => break r,
            }
        };
        match result {
            Ok(x) => got = Some(x),
            Err(why) => {
                log::warn!("exclusive mode unavailable: {why}");
                fallback = Some(format!("{why} Playing through the Windows mixer instead."));
            }
        }
    }
    let exclusive = got.is_some();
    let (client, sample, channels) = match got {
        Some(x) => x,
        None => open_shared(&dev, cfg, spec)?,
    };
    let mix = if exclusive { None } else { dev.get_iaudioclient()?.get_mixformat().ok() };
    let mixer_rate = mix.as_ref().map(|m| m.get_samplespersec());
    let heard = mix.as_ref().map_or(channels, |m| channels.min(m.get_nchannels() as u32));
    let frames = client.get_buffer_size()?;
    let desc = OutputDesc {
        device_id: id,
        device_name: dev.get_friendlyname().unwrap_or_else(|_| "Unknown device".into()),
        bluetooth,
        exclusive,
        sample_rate: spec.rate,
        valid_bits: sample.valid_bits(),
        container_bits: sample.bytes() as u32 * 8,
        float: sample == Sample::F32,
        channels: heard,
        mixer_rate,
        buffer_ms: frames as f32 * 1000.0 / spec.rate as f32,
        fallback,
    };
    Ok(Opened { client, sample, channels, desc })
}

fn render_thread(
    cfg: OutputConfig,
    spec: StreamSpec,
    rx: Consumer<i32>,
    shared: Arc<StreamShared>,
    ready: Sender<Result<OutputDesc>>,
) {
    com();
    let o = match open_stream(&cfg, &spec) {
        Ok(o) => o,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let mut task = 0u32;
    let mmcss = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
    let gain = shared.gain();
    let mut r = Renderer::new(rx, o.sample, &spec, o.channels, gain);
    let run = |r: &mut Renderer| -> std::result::Result<(), WasapiError> {
        let event = o.client.set_get_eventhandle()?;
        let render = o.client.get_audiorenderclient()?;
        let _ = ready.send(Ok(o.desc.clone()));
        let mut buf = Vec::new();
        let mut running = false;
        // Whether the device buffer already holds audio from before a pause.
        let mut primed = false;
        while !shared.closed.load(Ordering::Acquire) {
            if !shared.playing.load(Ordering::Acquire) {
                if running {
                    o.client.stop_stream()?;
                    running = false;
                }
                if shared.flush.load(Ordering::Acquire) {
                    r.render(&shared, 0, &mut buf);
                    // Drop what the device still holds from before the seek.
                    o.client.reset_stream()?;
                    primed = false;
                }
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            if running {
                match event.wait_for_event(1000) {
                    Ok(()) => {}
                    Err(WasapiError::EventTimeout) => {
                        // A healthy device ticks constantly; asking for its
                        // state surfaces the real error if it's gone.
                        o.client.get_current_padding()?;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            }
            if running || !primed {
                let frames = o.client.get_available_space_in_frames()? as usize;
                if frames > 0 {
                    r.render(&shared, frames, &mut buf);
                    render.write_to_device(&buf, None)?;
                }
                primed = true;
            }
            if !running {
                o.client.start_stream()?;
                running = true;
            }
        }
        if running {
            o.client.stop_stream()?;
        }
        Ok(())
    };
    if let Err(e) = run(&mut r) {
        log::warn!("output stopped: {e}");
        let msg = match hresult(&e) {
            0x8889_0004 => "The output device was disconnected.".to_string(),
            _ => format!("The output device stopped responding ({e})."),
        };
        *shared.error.lock() = Some(msg);
    }
    if let Ok(h) = mmcss {
        let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
    }
}

/// COM work happens on short-lived MTA threads, so callers can live anywhere.
fn on_mta<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        s.spawn(|| {
            com();
            f()
        })
        .join()
        .expect("audio query thread panicked")
    })
}

impl Backend for Wasapi {
    fn devices(&self) -> Result<Vec<DeviceInfo>> {
        on_mta(|| {
            let en = DeviceEnumerator::new()?;
            let default = en
                .get_default_device(Direction::Render)
                .and_then(|d| d.get_id())
                .unwrap_or_default();
            let all = en.get_device_collection(Direction::Render)?;
            let mut out = Vec::new();
            for i in 0..all.get_nbr_devices()? {
                let Ok(d) = all.get_device_at_index(i) else { continue };
                let id = d.get_id()?;
                let bus = bus_of(&id);
                out.push(DeviceInfo {
                    is_default: id == default,
                    name: d.get_friendlyname().unwrap_or_else(|_| "Unknown device".into()),
                    bluetooth: is_bluetooth(&bus),
                    bus,
                    id,
                });
            }
            Ok(out)
        })
    }

    fn default_device_id(&self) -> Option<String> {
        on_mta(|| find(None).ok()?.get_id().ok())
    }

    fn caps(&self, device_id: Option<&str>) -> Result<DeviceCaps> {
        on_mta(|| {
            let dev = find(device_id)?;
            let client = dev.get_iaudioclient()?;
            let mix = client.get_mixformat()?;
            let mut allowed = true;
            let mut formats = Vec::new();
            for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000] {
                let mut bits = Vec::new();
                for s in candidates(16) {
                    let fmt = wave(s, rate, 2);
                    if let Err(e) = client.is_supported(&fmt, ShareMode::Exclusive) {
                        if hresult(&e) == 0x8889_000E {
                            allowed = false;
                        }
                    }
                    if client.is_supported_exclusive_with_quirks(&fmt).is_ok()
                        && !bits.contains(&s.valid_bits())
                    {
                        bits.push(s.valid_bits());
                    }
                }
                if !bits.is_empty() {
                    formats.push(CapFormat { rate, bits });
                }
            }
            Ok(DeviceCaps {
                exclusive_allowed: allowed,
                formats,
                mixer_rate: mix.get_samplespersec(),
                mixer_bits: mix.get_validbitspersample() as u32,
                mixer_channels: mix.get_nchannels() as u32,
            })
        })
    }

    fn open(&self, cfg: &OutputConfig, spec: &StreamSpec, gain: f32, rx: Consumer<i32>) -> Result<Stream> {
        let shared = StreamShared::new(gain);
        let (tx, ready) = bounded(1);
        let (cfg, spec, sh) = (cfg.clone(), spec.clone(), shared.clone());
        let thread = std::thread::Builder::new()
            .name("vermeil-output".into())
            .spawn(move || render_thread(cfg, spec, rx, sh, tx))?;
        let desc = ready
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| anyhow!("The output device didn't respond."))??;
        Ok(Stream { desc, shared, thread: Some(thread) })
    }
}
