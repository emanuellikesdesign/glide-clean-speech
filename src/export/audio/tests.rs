use super::*;
use crate::project::model::Slice;

#[test]
fn retime_follows_cuts_and_speed() {
    // 2 s ramp at 48 kHz; keep 0..0.5 s and 1..2 s at 2x.
    let src: Vec<Stereo> = (0..96_000).map(|i| [i as f32, 0.0]).collect();
    let slices = [
        Slice { start: 0.0, end: 500.0, ..Default::default() },
        Slice { start: 1000.0, end: 2000.0, speed: 2.0, ..Default::default() },
    ];
    let map = TimeMap::new(&slices, 2000.0);
    let mut out = vec![[0.0; 2]; (map.duration() / 1000.0 * RATE) as usize];
    retime(&src, &map, &slices, |_| 1.0, &mut out);
    assert_eq!(out.len(), 48_000);
    assert!((out[100][0] - 100.0).abs() < 1.0);
    // The second slice starts with source 1.0 s and ends at source 2.0 s.
    assert_eq!(out[24_000][0], 48_000.0);
    assert!((out[47_999][0] - 96_000.0).abs() < 1_200.0, "{}", out[47_999][0]);
    // Halfway it plays what was recorded halfway through the slice, give or
    // take the 10 ms each frame may move.
    assert!((out[36_000][0] - 72_000.0).abs() < 1_200.0, "{}", out[36_000][0]);
}

#[test]
fn stretched_audio_does_not_include_a_sample_before_the_cut() {
    let mut src = vec![[0.; 2]; 48_000];
    src[4800] = [1.; 2];
    let slices = [Slice { start: 100.005, end: 900., speed: 1.5, ..Default::default() }];
    let map = TimeMap::new(&slices, 1000.);
    let mut out = vec![[0.; 2]; (map.duration() * RATE / 1000.) as usize];
    retime(&src, &map, &slices, |_| 1., &mut out);
    assert!(!out.is_empty() && out.iter().all(|s| *s == [0.; 2]));
}

#[test]
fn retime_keeps_the_pitch_of_a_sped_up_slice() {
    let src: Vec<Stereo> = (0..96_000)
        .map(|i| {
            let v = 0.3 * (std::f64::consts::TAU * 440.0 * i as f64 / RATE).sin() as f32;
            [v, 0.0]
        })
        .collect();
    for speed in [1.5, 2.0] {
        let slices = [
            Slice { start: 0.0, end: 1000.0, ..Default::default() },
            Slice { start: 1000.0, end: 2000.0, speed, ..Default::default() },
        ];
        let map = TimeMap::new(&slices, 2000.0);
        let mut out = vec![[0.0; 2]; (map.duration() / 1000.0 * RATE) as usize];
        retime(&src, &map, &slices, |_| 1.0, &mut out);
        let second = &out[24_000..];
        let skip = second.len() / 4;
        let hz = crate::audiocheck::steady_tone_hz(&second[skip..second.len() - skip]);
        let off = 12.0 * (hz / 440.0).log2();
        assert!(off.abs() < 1.0, "{speed}x played 440 Hz at {hz:.1} Hz ({off:+.2} semitones)");
        // The other channel is carried along untouched.
        assert!(out.iter().all(|s| s[1] == 0.0));
    }
}

#[test]
fn agc_evens_out_quiet_and_loud_passages() {
    // 3 s of quiet "speech" then 3 s loud (a modulated tone), 12 dB apart.
    let n = (RATE * 3.0) as usize;
    let tone = |i: usize, a: f32| {
        let t = i as f32 / RATE as f32;
        a * (t * 220.0 * std::f32::consts::TAU).sin() * (0.6 + 0.4 * (t * 3.0 * std::f32::consts::TAU).sin())
    };
    let mut buf: Vec<Stereo> = (0..2 * n).map(|i| { let v = tone(i, if i < n { 0.05 } else { 0.2 }); [v, v] }).collect();
    let rms = |b: &[Stereo]| (b.iter().map(|s| s[0] * s[0]).sum::<f32>() / b.len() as f32).sqrt();
    let before = 20.0 * (rms(&buf[n..]) / rms(&buf[n / 2..n])).log10();
    agc(&mut buf, 0.006);
    // Compare the settled second halves of each passage.
    let after = 20.0 * (rms(&buf[n + n / 2..]) / rms(&buf[n / 2..n])).log10();
    assert!(before > 11.0 && after < before - 4.0, "loud/quiet gap {before:.1} dB -> {after:.1} dB");
}

#[test]
fn duck_envelope_ramps_around_spans() {
    let r = RATE as usize;
    let env = duck_envelope(4 * r, &[(r, 2 * r)], 0.2);
    assert_eq!(env[0], 1.0);
    assert!((env[r + 10] - 0.2).abs() < 1e-6);
    assert!(env[r - (RATE * 0.075) as usize] > 0.2 && env[r - (RATE * 0.075) as usize] < 1.0);
    assert_eq!(env[3 * r], 1.0);
}

#[test]
fn enhance_keeps_level_sane() {
    let mut buf: Vec<Stereo> = (0..48_000).map(|i| {
        let v = (i as f32 * 0.05).sin() * 0.02;
        [v, v]
    }).collect();
    enhance_voice(&mut buf);
    let peak = buf.iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
    assert!(peak > 0.02 && peak <= 0.2, "{peak}");
}
