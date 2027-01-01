//! Duration-preserving voice pitch using the Apache-2.0 `libsonic` crate.
//!
//! Neutral settings bypass processing entirely. Non-neutral processing uses
//! Sonic's internal 16-bit conversion and returns exactly the input length.

use libsonic::SonicStream;

use super::audio::Stereo;
use crate::capture::mixer::RATE;

/// Apply a pitch shift in semitones, clamped to the product's -3..=3 range.
/// The buffer is replaced only when the effect is active.
pub fn apply_pitch(buf: &mut Vec<Stereo>, semitones: f64) {
    let semitones = semitones.clamp(-3.0, 3.0);
    if semitones.abs() < 1e-6 || buf.is_empty() {
        return;
    }

    fn append(output: &mut Vec<Stereo>, frames: usize, samples: &[f32]) {
        let remaining = frames - output.len();
        output.extend(
            samples
                .chunks_exact(2)
                .take(remaining)
                .map(|sample| [sample[0], sample[1]]),
        );
    }

    let frames = buf.len();
    let mut stream =
        SonicStream::new(RATE as u32, 2).expect("48 kHz stereo is a valid Sonic format");
    stream.set_pitch(2.0f32.powf(semitones as f32 / 12.0));

    // Move the input allocation instead of copying it, and bound Sonic's
    // internal buffering instead of rendering the whole track at once.
    let input = std::mem::take(buf);
    let mut output = Vec::with_capacity(frames);
    for chunk in input.chunks(16_384 * 2) {
        stream.write_f32(bytemuck::cast_slice(chunk));
        let available = stream.available_frames();
        if available > 0 {
            let rendered = stream.read_f32(available);
            append(&mut output, frames, &rendered);
        }
    }
    stream.flush();
    let available = stream.available_frames();
    if available > 0 {
        let rendered = stream.read_f32(available);
        append(&mut output, frames, &rendered);
    }
    output.resize(frames, [0.0; 2]);
    *buf = output;
}

/// Apply gentle, duration-preserving warmth with a one-pole low-pass.
/// Zero (and negative values) bypass the filter bit-for-bit; the product
/// control range is 0..=1, with higher values removing more high frequency.
pub fn apply_warmth(buf: &mut [Stereo], warmth: f64) {
    let warmth = if warmth.is_finite() { warmth.clamp(0.0, 1.0) } else { 0.0 };
    if warmth <= 1e-6 || buf.is_empty() {
        return;
    }
    // Blend in the filter gradually so the first step stays close to bypass.
    let cutoff = 12_000.0 * (3_000.0_f64 / 12_000.0).powf(warmth);
    let rc = 1.0 / (std::f64::consts::TAU * cutoff);
    let dt = 1.0 / RATE;
    let alpha = (dt / (rc + dt)) as f32;
    let mut state = [0.0f32; 2];
    for sample in buf {
        for channel in 0..2 {
            state[channel] += alpha * (sample[channel] - state[channel]);
            sample[channel] += warmth as f32 * (state[channel] - sample[channel]);
        }
    }
}

/// Shared voice processing for microphone and voice-over tracks. Pitch is
/// applied first, then warmth; both preserve the buffer's frame count.
pub fn apply_voice_modulation(buf: &mut Vec<Stereo>, semitones: f64, warmth: f64) {
    apply_pitch(buf, semitones);
    apply_warmth(buf, warmth);
}

#[cfg(test)]
mod tests;
