use super::*;
use crate::capture::mixer::RATE;

fn tone(hz: f64, seconds: f64) -> Vec<Stereo> {
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let v = 0.3 * (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32;
            [v, v]
        })
        .collect()
}

fn semitones(measured: f64, hz: f64) -> f64 {
    12.0 * (measured / hz).log2()
}

#[test]
fn keeps_a_tones_pitch_at_every_speed() {
    for hz in [220.0, 440.0] {
        let src = tone(hz, 2.0);
        let plain = crate::audiocheck::steady_tone_hz(&src);
        assert!(semitones(plain, hz).abs() < 0.1, "{plain} Hz for {hz} Hz");
        for speed in [0.5, 0.75, 1.25, 1.5, 2.0, 3.0] {
            let out = stretch(&src, (src.len() as f64 / speed) as usize);
            // Measure the middle: the crossfades at either end of a tone are
            // the only places a steady tone isn't steady.
            let skip = (RATE as usize / 2).min(out.len() / 4);
            let middle = &out[skip..out.len() - skip];
            let measured = crate::audiocheck::steady_tone_hz(middle);
            let off = semitones(measured, hz);
            assert!(off.abs() < 1.0, "{speed}× turned {hz} Hz into {measured:.1} Hz ({off:+.2} semitones)");
        }
    }
}

#[test]
fn resampling_would_have_raised_it() {
    // What the stretch replaces: playing every second sample is an octave up.
    let src = tone(440.0, 1.0);
    let resampled: Vec<Stereo> = src.iter().step_by(2).copied().collect();
    assert!((semitones(crate::audiocheck::steady_tone_hz(&resampled), 440.0) - 12.0).abs() < 0.2);
}

#[test]
fn fills_the_playback_exactly_and_starts_with_the_source() {
    let src = tone(330.0, 1.0);
    for out_len in [1, 479, 480, 481, 1000, 20_000, src.len() - 1, src.len(), src.len() * 2] {
        let out = stretch(&src, out_len);
        assert_eq!(out.len(), out_len);
        assert!(out.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
        let head = HOP.min(out_len);
        assert_eq!(&out[..head], &src[..head], "the first 10 ms are the source itself ({out_len})");
    }
}

#[test]
fn slice_lengths_that_fit_no_grid_still_stretch() {
    // Lengths off the 12-sample search grid and the 16-sample peaks, where
    // the last frames have a single position left to start from.
    for (len, out_len) in [(48_007, 24_000), (48_007, 96_000), (47_995, 96_000), (48_007, 24_003), (48_007, 32_005), (48_007, 96_014), (48_013, 16_005), (47_999, 95_998), (47_995, 100_003)] {
        let src = tone(330.0, 1.5)[..len].to_vec();
        let out = stretch(&src, out_len);
        assert_eq!(out.len(), out_len);
        assert!(out.iter().all(|s| s[0].is_finite() && s[0].abs() <= 0.3 + 1e-5), "({len}, {out_len})");
        let hz = crate::audiocheck::steady_tone_hz(&out[out_len / 4..out_len / 2]);
        assert!((12.0 * (hz / 330.0).log2()).abs() < 1.0, "({len}, {out_len}): {hz:.1} Hz");
    }
}

#[test]
fn unchanged_speed_is_the_source() {
    let mut src = tone(440.0, 0.5);
    // A little noise and a second tone, so nothing lines up perfectly.
    let mut seed = 7u32;
    for s in src.iter_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s[0] += ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.02;
        s[1] += 0.1 * (s[0] * 37.0).sin();
    }
    let out = stretch(&src, src.len());
    let worst = out.iter().zip(&src).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0f32, f32::max);
    assert!(worst < 1e-5, "at 1x the frames should add back to the source (off by {worst})");
}

#[test]
fn silence_stays_silent_and_short_fragments_resample() {
    let silence = vec![[0.0f32; 2]; 48_000];
    assert!(stretch(&silence, 24_000).iter().all(|s| *s == [0.0; 2]));
    let fragment = tone(440.0, 0.01);
    let out = stretch(&fragment, fragment.len() * 2);
    assert_eq!(out.len(), fragment.len() * 2);
    assert_eq!(out[0], fragment[0]);
    assert_eq!(out[fragment.len() * 2 - 1], fragment[fragment.len() - 1]);
}

#[test]
fn follows_the_speed_within_the_search() {
    // A tone that swells from silence between 1.0 and 1.1 s of the source.
    let src: Vec<Stereo> = tone(440.0, 2.0)
        .into_iter()
        .enumerate()
        .map(|(i, mut s)| {
            let t = (i as f64 / RATE - 1.0).clamp(0.0, 0.1) / 0.1;
            let v = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
            s[0] *= v as f32;
            s[1] = s[0];
            s
        })
        .collect();
    for speed in [0.5, 1.5, 2.0] {
        let out = stretch(&src, (src.len() as f64 / speed) as usize);
        let level = |x: &[Stereo], level: f32| x.iter().position(|s| s[0].abs() > level).expect("the tone is there");
        // Sound may lead or lag the picture by the 10 ms search, and a fade
        // spreads 10 ms of playback over the frames it joins.
        let slack = SEARCH as f64 * 1000.0 / RATE as f64 + HOP as f64 * 1000.0 / RATE as f64 * speed + 2.0;
        for threshold in [0.01, 0.29] {
            let expected = level(&src, threshold) as f64 / RATE * 1000.0;
            let actual = level(&out, threshold) as f64 / RATE * 1000.0 * speed;
            assert!((actual - expected).abs() <= slack, "{speed}×: {threshold} is reached at {actual:.1} ms of the source, not {expected:.1} ms");
        }
    }
}
