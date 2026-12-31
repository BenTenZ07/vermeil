//! Audio output. A backend owns a render thread that pulls from a lock-free
//! ring; everything the engine needs to know crosses over as atomics.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use anyhow::Result;
use parking_lot::Mutex;
use rtrb::Consumer;

use crate::types::{DeviceCaps, DeviceInfo, OutputConfig, OutputDesc};

pub mod capture;
#[cfg(windows)]
pub mod wasapi;

#[derive(Clone, Debug)]
pub struct StreamSpec {
    pub rate: u32,
    pub channels: u32,
    /// Significant bits in the source; 32 for float and lossy material.
    pub bits: u32,
}

pub trait Backend: Send {
    fn devices(&self) -> Result<Vec<DeviceInfo>>;
    fn default_device_id(&self) -> Option<String>;
    fn caps(&self, device_id: Option<&str>) -> Result<DeviceCaps>;
    /// Opens a stream; it stays silent until `StreamShared::playing` is set.
    fn open(&self, cfg: &OutputConfig, spec: &StreamSpec, gain: f32, rx: Consumer<i32>) -> Result<Stream>;
}

pub fn system_backend() -> Box<dyn Backend> {
    #[cfg(windows)]
    {
        Box::new(wasapi::Wasapi)
    }
    #[cfg(not(windows))]
    {
        compile_error!("Vermeil needs an output backend for this platform: implement `Backend`.");
    }
}

#[derive(Default)]
pub struct StreamShared {
    pub playing: AtomicBool,
    /// Raised by the engine to discard queued audio, lowered by the renderer.
    pub flush: AtomicBool,
    pub closed: AtomicBool,
    /// No more audio is coming, so running dry is not an underrun.
    pub eos: AtomicBool,
    gain: AtomicU32,
    /// Frames taken out of the ring, played or flushed.
    pub consumed: AtomicU64,
    /// `consumed` at the moment of the last flush, before discarding.
    pub flushed_at: AtomicU64,
    pub underruns: AtomicU64,
    pub error: Mutex<Option<String>>,
}

impl StreamShared {
    pub fn new(gain: f32) -> Arc<Self> {
        let s = Self::default();
        s.set_gain(gain);
        Arc::new(s)
    }
    pub fn set_gain(&self, g: f32) {
        self.gain.store(g.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
    pub fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }
}

pub struct Stream {
    pub desc: OutputDesc,
    pub shared: Arc<StreamShared>,
    pub thread: Option<JoinHandle<()>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    I16,
    /// 24 bits packed in three bytes.
    I24,
    /// Left-aligned in four bytes; `valid` bits are significant.
    I32 { valid: u32 },
    F32,
}

impl Sample {
    pub fn bytes(self) -> usize {
        match self {
            Sample::I16 => 2,
            Sample::I24 => 3,
            _ => 4,
        }
    }
    pub fn valid_bits(self) -> u32 {
        match self {
            Sample::I16 => 16,
            Sample::I24 => 24,
            Sample::I32 { valid } => valid,
            Sample::F32 => 32,
        }
    }
}

/// Turns ring samples into device bytes. With the volume at 100% and a wide
/// enough device format this only moves bytes around.
pub struct Renderer {
    rx: Consumer<i32>,
    sample: Sample,
    src_ch: usize,
    out_ch: usize,
    src_bits: u32,
    gain: f32,
    rng: u32,
    /// Sound has been flowing, so running dry now would be heard.
    flowing: bool,
}

impl Renderer {
    pub fn new(rx: Consumer<i32>, sample: Sample, spec: &StreamSpec, out_ch: u32, gain: f32) -> Self {
        Self {
            rx,
            sample,
            src_ch: spec.channels as usize,
            out_ch: out_ch as usize,
            src_bits: spec.bits,
            gain,
            rng: 0x9E37_79B9,
            flowing: false,
        }
    }

    pub fn frame_bytes(&self) -> usize {
        self.out_ch * self.sample.bytes()
    }

    pub fn available(&self) -> usize {
        self.rx.slots() / self.src_ch
    }

    /// Triangular dither, two LSB peak to peak at the output word length.
    fn dither(&mut self, lsb: f64) -> f64 {
        let mut u = || {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            self.rng as f64 / u32::MAX as f64
        };
        (u() - u()) * lsb
    }

    /// Fills `out` with exactly `frames` frames, padding with silence.
    pub fn render(&mut self, shared: &StreamShared, frames: usize, out: &mut Vec<u8>) {
        out.clear();
        if shared.flush.load(Ordering::Acquire) {
            let n = self.available();
            if let Ok(c) = self.rx.read_chunk(n * self.src_ch) {
                c.commit_all();
            }
            let at = shared.consumed.fetch_add(n as u64, Ordering::AcqRel);
            shared.flushed_at.store(at, Ordering::Release);
            shared.flush.store(false, Ordering::Release);
            self.flowing = false;
        }
        let want = frames * self.frame_bytes();
        let take = if shared.playing.load(Ordering::Acquire) { self.available().min(frames) } else { 0 };
        if take > 0 {
            let target = shared.gain();
            let step = (target - self.gain) as f64 / take as f64;
            let start = self.gain as f64;
            let valid = self.sample.valid_bits();
            let untouched = target == 1.0 && self.gain == 1.0;
            let reduce = self.sample != Sample::F32 && self.src_bits > valid;
            let dup = self.out_ch / self.src_ch;
            for f in 0..take {
                let g = start + step * (f + 1) as f64;
                for _ in 0..self.src_ch {
                    let s = self.rx.pop().unwrap_or(0);
                    if self.sample == Sample::F32 {
                        let v = if untouched {
                            s as f64 / 2147483648.0
                        } else {
                            s as f64 / 2147483648.0 * g
                        };
                        for _ in 0..dup {
                            out.extend_from_slice(&(v as f32).to_le_bytes());
                        }
                        continue;
                    }
                    let v = if untouched && !reduce {
                        s
                    } else {
                        let lsb = (1u64 << (32 - valid)) as f64;
                        let x = s as f64 * if untouched { 1.0 } else { g };
                        let d = if s != 0 && valid < 32 { self.dither(lsb) } else { 0.0 };
                        let q = ((x + d) / lsb).round() * lsb;
                        q.clamp(i32::MIN as f64, 2147483648.0 - lsb) as i32
                    };
                    let b = v.to_le_bytes();
                    let b = match self.sample {
                        Sample::I16 => &b[2..],
                        Sample::I24 => &b[1..],
                        _ => &b[..],
                    };
                    for _ in 0..dup {
                        out.extend_from_slice(b);
                    }
                }
            }
            self.gain = target;
            shared.consumed.fetch_add(take as u64, Ordering::AcqRel);
        }
        if take == frames {
            self.flowing = true;
        } else if self.flowing
            && shared.playing.load(Ordering::Acquire)
            && !shared.eos.load(Ordering::Acquire)
        {
            shared.underruns.fetch_add(1, Ordering::Relaxed);
            self.flowing = false;
        }
        out.resize(want, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    fn run(samples: &[i32], bits: u32, sample: Sample, gain: f32) -> Vec<u8> {
        let (mut tx, rx) = RingBuffer::new(samples.len().max(1));
        for &s in samples {
            tx.push(s).unwrap();
        }
        let shared = StreamShared::new(gain);
        shared.playing.store(true, Ordering::Release);
        let spec = StreamSpec { rate: 44100, channels: 1, bits };
        let mut r = Renderer::new(rx, sample, &spec, 1, gain);
        let mut out = Vec::new();
        r.render(&shared, samples.len(), &mut out);
        out
    }

    #[test]
    fn sixteen_bit_is_untouched_in_every_container() {
        let src: Vec<i16> = (i16::MIN..=i16::MAX).collect();
        let wide: Vec<i32> = src.iter().map(|&s| (s as i32) << 16).collect();
        let a = run(&wide, 16, Sample::I16, 1.0);
        assert!(a.chunks(2).zip(&src).all(|(b, &s)| i16::from_le_bytes([b[0], b[1]]) == s));
        let b = run(&wide, 16, Sample::I24, 1.0);
        assert!(b.chunks(3).zip(&src).all(|(b, &s)| b[0] == 0 && i16::from_le_bytes([b[1], b[2]]) == s));
        let c = run(&wide, 16, Sample::I32 { valid: 24 }, 1.0);
        assert!(c.chunks(4).zip(&wide).all(|(b, &s)| i32::from_le_bytes(b.try_into().unwrap()) == s));
        let f = run(&wide, 16, Sample::F32, 1.0);
        assert!(f.chunks(4).zip(&src).all(|(b, &s)| f32::from_le_bytes(b.try_into().unwrap()) * 32768.0 == s as f32));
    }

    #[test]
    fn twenty_four_bit_is_untouched_when_the_device_is_wide_enough() {
        let wide: Vec<i32> = (0..100_000).map(|i: i32| (i.wrapping_mul(7919) << 8) as i32).collect();
        let b = run(&wide, 24, Sample::I24, 1.0);
        assert!(b.chunks(3).zip(&wide).all(|(b, &s)| i32::from_le_bytes([0, b[0], b[1], b[2]]) == s));
    }

    #[test]
    fn reduction_dithers_within_bounds_and_never_wraps() {
        let src = [i32::MAX, i32::MIN, 0, 1 << 16, 12345678];
        let b = run(&src, 24, Sample::I16, 1.0);
        for (b, s) in b.chunks(2).zip(src) {
            let v = (i16::from_le_bytes([b[0], b[1]]) as i64) << 16;
            assert!((v - s as i64).abs() <= 2 << 16, "{v} vs {s}");
        }
    }

    #[test]
    fn gain_halves() {
        let b = run(&[1 << 30], 16, Sample::I24, 0.5);
        let v = i32::from_le_bytes([0, b[0], b[1], b[2]]);
        assert!((v - (1 << 29)).abs() <= 512);
    }
}
