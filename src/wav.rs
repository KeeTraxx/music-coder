//! WAV rendering.

use crate::perform::Performance;
use crate::synth;
use rustysynth::SoundFont;
use std::path::Path;
use std::sync::Arc;

pub const SAMPLE_RATE: u32 = 44_100;
/// Longest tail rendered after the last note, for decay.
pub const MAX_TAIL_SECS: f64 = 2.0;

/// Render the song to a 44.1 kHz stereo 16-bit WAV file.
pub fn write_wav(
    soundfont: &Arc<SoundFont>,
    perf: &Performance,
    dest: &Path,
) -> Result<(), String> {
    let (left, right) = synth::render_offline(soundfont, perf, SAMPLE_RATE, &[], MAX_TAIL_SECS)?;
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let err = |e: hound::Error| format!("could not write {}: {e}", dest.display());
    let mut writer = hound::WavWriter::create(dest, spec).map_err(err)?;
    let to_i16 = |s: f32| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
    for (l, r) in left.iter().zip(&right) {
        writer.write_sample(to_i16(*l)).map_err(err)?;
        writer.write_sample(to_i16(*r)).map_err(err)?;
    }
    writer.finalize().map_err(err)
}
