//! A backend that records what a driver would have received. Used to prove
//! that playback is bit-exact, and to run the engine without hardware.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use parking_lot::Mutex;
use rtrb::Consumer;

use super::{Backend, Renderer, Sample, Stream, StreamShared, StreamSpec};
use crate::types::*;

#[derive(Clone, Debug)]
pub struct Captured {
    pub rate: u32,
    pub channels: u32,
    pub sample: Sample,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Capture {
    pub streams: Arc<Mutex<Vec<Captured>>>,
    /// Pace output like a real device instead of running flat out.
    pub realtime: bool,
    pub max_bits: Option<u32>,
}

impl Backend for Capture {
    fn devices(&self) -> Result<Vec<DeviceInfo>> {
        Ok(vec![DeviceInfo {
            id: "capture".into(),
            name: "Capture".into(),
            is_default: true,
            bluetooth: false,
            bus: "TEST".into(),
        }])
    }
    fn default_device_id(&self) -> Option<String> {
        Some("capture".into())
    }
    fn caps(&self, _: Option<&str>) -> Result<DeviceCaps> {
        Ok(DeviceCaps {
            exclusive_allowed: true,
            formats: vec![],
            mixer_rate: 48000,
            mixer_bits: 32,
            mixer_channels: 2,
        })
    }
    fn open(&self, cfg: &OutputConfig, spec: &StreamSpec, gain: f32, rx: Consumer<i32>) -> Result<Stream> {
        let bits = spec.bits.min(self.max_bits.unwrap_or(32));
        let sample = match bits {
            0..=16 => Sample::I16,
            17..=24 => Sample::I24,
            _ => Sample::I32 { valid: 32 },
        };
        let shared = StreamShared::new(gain);
        let mut r = Renderer::new(rx, sample, spec, spec.channels, gain);
        let index = {
            let mut s = self.streams.lock();
            s.push(Captured { rate: spec.rate, channels: spec.channels, sample, bytes: vec![] });
            s.len() - 1
        };
        let (streams, sh, rate, realtime) =
            (self.streams.clone(), shared.clone(), spec.rate, self.realtime);
        let thread = std::thread::spawn(move || {
            let period = rate as usize / 100;
            let mut buf = Vec::new();
            while !sh.closed.load(Ordering::Acquire) {
                let before = sh.consumed.load(Ordering::Acquire);
                let flushing = sh.flush.load(Ordering::Acquire);
                r.render(&sh, period, &mut buf);
                // Flushed frames count as consumed but were never rendered.
                let taken = (sh.consumed.load(Ordering::Acquire) - before) as usize;
                let n = if flushing { 0 } else { taken };
                streams.lock()[index].bytes.extend_from_slice(&buf[..n * r.frame_bytes()]);
                if realtime || n == 0 {
                    std::thread::sleep(Duration::from_millis(if realtime { 10 } else { 1 }));
                }
            }
        });
        Ok(Stream {
            desc: OutputDesc {
                device_id: "capture".into(),
                device_name: "Capture".into(),
                bluetooth: false,
                exclusive: cfg.exclusive,
                sample_rate: spec.rate,
                valid_bits: sample.valid_bits(),
                container_bits: sample.bytes() as u32 * 8,
                float: false,
                channels: spec.channels,
                mixer_rate: None,
                buffer_ms: 10.0,
                fallback: None,
            },
            shared,
            thread: Some(thread),
        })
    }
}
