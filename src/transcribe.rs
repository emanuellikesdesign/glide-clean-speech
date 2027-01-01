//! Captions: transcribe the microphone track with Voxtral through Mistral,
//! then time each word with the local word timing tool. Filler analysis uses
//! the same two steps, so a transcript it cached is reused here without
//! another upload. Results go to `recording/transcript.json`.

use anyhow::{Result, anyhow};

use crate::project::recording::Word;

use crate::capture::mixer;
use crate::project::{Package, write_json};

/// Transcribe a package's microphone track into caption words. Returns the
/// number of words, or 0 when the track is silent.
pub fn transcribe_package(pkg: &Package, canceled: &dyn Fn() -> bool) -> Result<usize> {
    let rec = pkg.load_recording()?;
    let mic = rec.meta.mic.as_ref().ok_or_else(|| anyhow!("this recording has no microphone track"))?;
    let stereo = crate::media::read_audio(&pkg.rec(&mic.file), mic.track)?;
    let words = caption_words(&pkg.root.canonicalize()?, &stereo, canceled)?;
    write_json(&pkg.rec("transcript.json"), &words)?;
    Ok(words.len())
}

/// Caption words for a microphone track: nothing for a silent track,
/// otherwise Voxtral's transcript with word timings from the local tool.
pub fn caption_words(root: &std::path::Path, stereo: &[[f32; 2]], canceled: &dyn Fn() -> bool) -> Result<Vec<Word>> {
    let quiet = stereo.iter().all(|s| ((s[0] + s[1]) * 0.5).abs() <= crate::export::audio::SILENT_PEAK);
    if quiet {
        return Ok(Vec::new());
    }
    crate::fillers::timed_mono(root, &downsample(stereo), canceled)
}

/// 48 kHz stereo → 16 kHz mono (box filter over each group of three).
pub fn downsample(stereo: &[[f32; 2]]) -> Vec<f32> {
    let step = (mixer::RATE / RATE).round() as usize;
    stereo
        .chunks(step)
        .map(|c| c.iter().map(|s| (s[0] + s[1]) * 0.5).sum::<f32>() / c.len() as f32)
        .collect()
}

const RATE: f64 = 16_000.0;

/// A 16 kHz mono WAV header around PCM samples, the format Voxtral and the
/// word timing tool both take.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&(RATE as u32).to_le_bytes());
    b.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    b
}

/// Where a package's transcript lives.
pub fn transcript_path(pkg: &Package) -> std::path::PathBuf {
    pkg.rec("transcript.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_averages_and_downmixes() {
        let s = vec![[1.0, 0.0]; 6];
        let m = downsample(&s);
        assert_eq!(m.len(), 2);
        assert!((m[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_silent_track_yields_no_caption_words_without_a_request() {
        let stereo = vec![[0.0, 0.0]; 48_000];
        assert!(caption_words(std::path::Path::new("/unused"), &stereo, &|| false).unwrap().is_empty());
    }

    #[test]
    fn a_recording_without_a_microphone_track_explains_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("NoMic.glide");
        crate::synth::write_package(&path, 1.0, 640, 400).unwrap();
        let error = transcribe_package(&Package::new(&path), &|| false).unwrap_err();
        assert_eq!(error.to_string(), "this recording has no microphone track");
    }

    #[test]
    fn wav_has_a_mono_16_khz_header() {
        let bytes = wav(&[0.0, 1.0]);
        assert_eq!(bytes.len(), 48);
        assert_eq!(&bytes[24..28], &16_000u32.to_le_bytes());
        assert_eq!(&bytes[44..46], &0i16.to_le_bytes());
        assert_eq!(&bytes[46..48], &32767i16.to_le_bytes());
    }
}
