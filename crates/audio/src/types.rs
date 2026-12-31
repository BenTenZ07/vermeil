use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub codec: String,
    pub container: String,
    pub lossless: bool,
    /// Floating-point PCM. Lossless, but has no integer bit depth.
    pub float: bool,
    pub sample_rate: u32,
    /// `None` for lossy codecs, which have no inherent bit depth.
    pub bits: Option<u32>,
    pub channels: u32,
    pub frames: Option<u64>,
}

impl SourceInfo {
    pub fn seconds(&self) -> f64 {
        self.frames.map_or(0.0, |f| f as f64 / self.sample_rate.max(1) as f64)
    }

    /// Bits that must survive for the decoded signal to be unchanged.
    pub fn needed_bits(&self) -> u32 {
        if self.float || !self.lossless {
            32
        } else {
            self.bits.unwrap_or(32)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputConfig {
    /// `None` follows the Windows default device.
    pub device_id: Option<String>,
    pub exclusive: bool,
    pub buffer_ms: u32,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self { device_id: None, exclusive: true, buffer_ms: 40 }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub bluetooth: bool,
    /// Bus the endpoint hangs off, e.g. `USB`, `HDAUDIO`, `BTHENUM`.
    pub bus: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCaps {
    pub exclusive_allowed: bool,
    pub formats: Vec<CapFormat>,
    pub mixer_rate: u32,
    pub mixer_bits: u32,
    pub mixer_channels: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapFormat {
    pub rate: u32,
    pub bits: Vec<u32>,
}

/// What was actually opened, as opposed to what was asked for.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputDesc {
    pub device_id: String,
    pub device_name: String,
    pub bluetooth: bool,
    pub exclusive: bool,
    /// Format handed to the operating system or driver.
    pub sample_rate: u32,
    pub valid_bits: u32,
    pub container_bits: u32,
    pub float: bool,
    pub channels: u32,
    /// Windows mixer format in shared mode.
    pub mixer_rate: Option<u32>,
    pub buffer_ms: f32,
    /// Why exclusive mode was requested but not used.
    pub fallback: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Every decoded sample value is handed to the driver unchanged.
    BitPerfect,
    /// Lossy file whose decoded signal is delivered without the mixer.
    LossyDirect,
    /// Something between decoder and driver alters, or may alter, samples.
    Altered,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalPath {
    pub source: SourceInfo,
    pub output: OutputDesc,
    pub verdict: Verdict,
    pub reasons: Vec<String>,
}

fn khz(rate: u32) -> String {
    let s = format!("{:.3}", rate as f64 / 1000.0);
    format!("{} kHz", s.trim_end_matches('0').trim_end_matches('.'))
}

impl SignalPath {
    pub fn evaluate(source: &SourceInfo, output: &OutputDesc, gain: f32) -> Self {
        let mut reasons = Vec::new();
        if let Some(why) = &output.fallback {
            reasons.push(why.clone());
        }
        if !output.exclusive {
            match output.mixer_rate {
                Some(m) if m != source.sample_rate => reasons.push(format!(
                    "Windows resamples {} to {} in its shared mixer.",
                    khz(source.sample_rate),
                    khz(m)
                )),
                _ => reasons.push(
                    "The Windows shared mixer processes the signal and can mix in other sounds.".into(),
                ),
            }
        } else {
            if output.sample_rate != source.sample_rate {
                reasons.push(format!("Output runs at {}.", khz(output.sample_rate)));
            }
            if source.float {
                reasons.push(format!(
                    "Floating-point source is converted to {}-bit integers for the device.",
                    output.valid_bits
                ));
            } else if source.lossless && source.needed_bits() > output.valid_bits {
                reasons.push(format!(
                    "The device accepts {} bits, so {}-bit samples are dithered down.",
                    output.valid_bits,
                    source.needed_bits()
                ));
            }
        }
        if output.channels != source.channels {
            reasons.push(if source.channels == 1 {
                "The mono signal is copied to both channels.".into()
            } else {
                format!("{} channels are mixed to {}.", source.channels, output.channels)
            });
        }
        if gain < 1.0 {
            reasons.push("Player volume is below 100%, which scales every sample.".into());
        }
        if output.bluetooth {
            reasons.push("Bluetooth re-encodes audio with a lossy or rate-limited codec.".into());
        }
        let verdict = if !reasons.is_empty() {
            Verdict::Altered
        } else if source.lossless {
            Verdict::BitPerfect
        } else {
            Verdict::LossyDirect
        };
        Self { source: source.clone(), output: output.clone(), verdict, reasons }
    }
}
