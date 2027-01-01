use super::*;

fn pull_all(m: &mut Mixer, flush: bool) -> (Option<f64>, Vec<[f32; 2]>) {
    let mut first = None;
    let mut out = vec![];
    while let Some(b) = m.pull(flush) {
        let (pts, rate, frames) = decode(&b).expect("mix buffer decodes");
        assert_eq!(rate, RATE);
        first.get_or_insert(pts);
        out.extend(frames);
    }
    (first, out)
}

#[test]
fn sums_sources_on_a_shared_timeline() {
    let mut m = Mixer::new(10.0, true, true, [0.0, 0.0]);
    m.push(AudioKind::System, 10.0, RATE, vec![[0.25, 0.25]; 480]);
    // Nothing until the mic reaches the same point (it may still arrive).
    assert!(m.pull(false).is_none());
    // Mic starts 5 ms later, mono duplicated to both channels.
    m.push(AudioKind::Mic, 10.005, RATE, vec![[0.5, 0.5]; 480]);
    let (pts, out) = pull_all(&mut m, false);
    assert_eq!(pts, Some(10.0));
    assert_eq!(out.len(), 480, "only up to the slower source's horizon");
    assert_eq!(out[0], [0.25, 0.25]);
    assert_eq!(out[240], [0.75, 0.75], "overlap is summed");
    let (pts, rest) = pull_all(&mut m, true);
    assert_eq!(pts, Some(10.01));
    assert_eq!(rest.len(), 240);
    assert_eq!(rest[0], [0.5, 0.5]);
}

#[test]
fn gain_and_clipping() {
    let mut m = Mixer::new(0.0, false, true, [0.0, 6.0]);
    m.push(AudioKind::Mic, 0.0, RATE, vec![[0.4, -0.6]; 100]);
    let (_, out) = pull_all(&mut m, true);
    assert!((out[0][0] - 0.798).abs() < 0.01);
    assert_eq!(out[0][1], -1.0);
    assert_eq!(m.clipped, 100);
}

#[test]
fn small_jitter_snaps_to_continuous() {
    let mut m = Mixer::new(0.0, true, false, [0.0, 0.0]);
    m.push(AudioKind::System, 0.0, RATE, vec![[0.1, 0.1]; 480]);
    // 1 ms late: within SNAP, so no gap of silence is inserted.
    m.push(AudioKind::System, 0.011, RATE, vec![[0.1, 0.1]; 480]);
    let (_, out) = pull_all(&mut m, true);
    assert_eq!(out.len(), 960);
    assert!(out.iter().all(|f| f[0] == 0.1));
}

#[test]
fn resample_44k1_to_48k() {
    let src: Vec<[f32; 2]> = (0..441).map(|i| [i as f32, i as f32]).collect();
    let out = resample(src, 44100.0);
    assert_eq!(out.len(), 480);
    assert_eq!(out[0], [0.0, 0.0]);
}
