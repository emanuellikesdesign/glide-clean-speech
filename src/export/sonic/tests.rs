use super::*;

fn sine(hz: f64, seconds: f64) -> Vec<Stereo> {
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let sample = 0.2 * (std::f64::consts::TAU * hz * i as f64 / RATE).sin() as f32;
            [sample, sample]
        })
        .collect()
}

fn estimated_hz(buf: &[Stereo], channel: usize) -> f64 {
    let start = RATE as usize / 4;
    let end = (start + RATE as usize).min(buf.len());
    let mut crossings = 0usize;
    for pair in buf[start..end].windows(2) {
        if pair[0][channel] <= 0.0 && pair[1][channel] > 0.0 {
            crossings += 1;
        }
    }
    crossings as f64 / ((end - start) as f64 / RATE)
}

fn single_pass_reference(buf: &[Stereo], semitones: f64) -> Vec<Stereo> {
    let mut stream = SonicStream::new(RATE as u32, 2).unwrap();
    stream.set_pitch(2.0f32.powf(semitones as f32 / 12.0));
    let input: Vec<f32> = buf.iter().flat_map(|sample| [sample[0], sample[1]]).collect();
    stream.write_f32(&input);
    stream.flush();
    let available = stream.available_frames();
    let rendered = stream.read_f32(available);
    let mut output: Vec<Stereo> = rendered
        .chunks_exact(2)
        .take(buf.len())
        .map(|sample| [sample[0], sample[1]])
        .collect();
    output.resize(buf.len(), [0.0; 2]);
    output
}

#[test]
fn chunking_matches_single_pass() {
    for semitones in [-1.0, 3.0] {
        let input = sine(220.0, 1.0);
        let expected = single_pass_reference(&input, semitones);
        let mut actual = input;
        apply_pitch(&mut actual, semitones);
        assert_eq!(actual, expected, "semitones {semitones}");
    }
}

#[test]
fn neutral_is_bit_exact() {
    let mut buf = sine(220.0, 0.1);
    let expected = buf.clone();
    apply_pitch(&mut buf, 0.0);
    assert_eq!(buf, expected);
}

#[test]
fn first_warmth_step_stays_close_to_bypass() {
    let dry = sine(8000.0, 0.1);
    let mut wet = dry.clone();
    apply_warmth(&mut wet, 0.01);
    assert_ne!(dry, wet);
    assert!(dry.iter().zip(wet).all(|(a, b)| (a[0] - b[0]).abs() < 0.003));
}

#[test]
fn warmth_neutral_is_bit_exact() {
    let mut buf = sine(220.0, 0.1);
    let expected = buf.clone();
    apply_voice_modulation(&mut buf, 0.0, 0.0);
    assert_eq!(buf, expected);
}

#[test]
fn warmth_preserves_length() {
    let mut buf = sine(220.0, 0.25);
    let frames = buf.len();
    apply_voice_modulation(&mut buf, 0.0, 1.0);
    assert_eq!(buf.len(), frames);
    assert!(buf.iter().flatten().all(|sample| sample.is_finite()));
}

#[test]
fn warmth_attenuates_high_frequencies() {
    let mut buf = sine(8_000.0, 1.0);
    let skip = RATE as usize / 10;
    let rms = |samples: &[Stereo]| {
        (samples[skip..].iter().map(|sample| f64::from(sample[0]) * f64::from(sample[0])).sum::<f64>()
            / (samples.len() - skip) as f64)
            .sqrt()
    };
    let before = rms(&buf);
    apply_warmth(&mut buf, 1.0);
    let after = rms(&buf);
    assert!(after < before * 0.5, "high-frequency RMS {before:.4} -> {after:.4}");
}

#[test]
fn shifts_pitch_and_preserves_length() {
    for semitones in [-3.0, 3.0] {
        let mut buf = sine(220.0, 2.0);
        let frames = buf.len();
        apply_pitch(&mut buf, semitones);
        assert_eq!(buf.len(), frames);
        assert!(buf.iter().flatten().all(|sample| sample.is_finite()));
        let expected = 220.0 * 2.0f64.powf(semitones / 12.0);
        let measured = estimated_hz(&buf, 0);
        assert!(
            (measured / expected - 1.0).abs() < 0.05,
            "semitones {semitones}: expected {expected} Hz, got {measured} Hz"
        );
    }
}

#[test]
fn silence_and_tiny_buffers_are_safe() {
    let mut silence = vec![[0.0; 2]; 128];
    apply_pitch(&mut silence, 3.0);
    assert!(silence.iter().flatten().all(|sample| *sample == 0.0));

    let mut tiny = vec![[0.1, -0.1]; 13];
    apply_pitch(&mut tiny, -3.0);
    assert_eq!(tiny.len(), 13);
    assert!(tiny.iter().flatten().all(|sample| sample.is_finite()));

    let mut empty = vec![];
    apply_pitch(&mut empty, 1.0);
    assert!(empty.is_empty());
}

#[test]
fn stereo_channels_stay_distinct() {
    let mut left = sine(220.0, 1.0);
    let right = sine(330.0, 1.0);
    for (sample, other) in left.iter_mut().zip(right) {
        sample[1] = other[0];
    }
    apply_pitch(&mut left, 2.0);
    assert!(left.iter().any(|sample| sample[0] != sample[1]));
    let left_hz = estimated_hz(&left, 0);
    let right_hz = estimated_hz(&left, 1);
    assert!(
        (left_hz / right_hz - 220.0 / 330.0).abs() < 0.05,
        "left {left_hz}, right {right_hz}"
    );
}

#[test]
fn product_range_is_clamped() {
    let mut high = sine(220.0, 0.2);
    let mut maximum = high.clone();
    apply_pitch(&mut high, 100.0);
    apply_pitch(&mut maximum, 3.0);
    assert_eq!(high, maximum);
}
