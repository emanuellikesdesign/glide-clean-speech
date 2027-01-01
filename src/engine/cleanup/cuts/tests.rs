use super::*;

#[test]
fn snap_ignores_distant_silence_and_isolated_zero_crossings() {
    let mut samples = vec![[0.4; 2]; index(200.)];
    samples[index(100.)] = [0.; 2];
    samples[index(120.)..index(126.)].fill([0.01; 2]);
    samples[index(139.)..].fill([0.; 2]);
    let point = snap(&samples, index(100.), 0, samples.len());
    assert!((index(122.)..=index(124.)).contains(&point));
}

#[test]
fn hesitation_requires_a_word_on_each_side() {
    let mut audio = vec![[0.; 2]; index(1500.)];
    audio[index(250.)..index(500.)].fill([0.2; 2]);
    audio[index(1000.)..index(1200.)].fill([0.2; 2]);
    let word = Word { text: "team".into(), start: 500., end: 1000. };
    assert!(hesitations(&audio, &[word]).is_empty());
    assert!(hesitations(&audio, &[]).is_empty());
}

#[test]
fn hesitations_finds_short_voiced_bursts_in_gaps_only() {
    let words = vec![
        Word { text: "a".into(), start: 0., end: 500. },
        Word { text: "b".into(), start: 1000., end: 1500. },
    ];
    // Voiced burst 600..800 ms inside the 500..1000 ms gap -> hesitation.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(600.)..index(800.)].fill([0.3; 2]);
    audio[index(1000.)..index(1500.)].fill([0.3; 2]);
    let h = hesitations(&audio, &words);
    assert_eq!(h, vec![index(600.)..index(800.)]);
    // A short burst flush against a word may be its tail: not a hesitation.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(500.)..index(580.)].fill([0.3; 2]);
    audio[index(900.)..index(1500.)].fill([0.3; 2]);
    let words = vec![
        Word { text: "a".into(), start: 0., end: 500. },
        Word { text: "b".into(), start: 900., end: 1500. },
    ];
    assert!(hesitations(&audio, &words).is_empty());
    // A long one flush against a word is, trimmed 10 ms away from it.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(500.)..index(700.)].fill([0.3; 2]);
    audio[index(900.)..index(1500.)].fill([0.3; 2]);
    assert_eq!(hesitations(&audio, &words), vec![index(510.)..index(700.)]);
    // A burst in a long gap is a real pause, not a hesitation.
    let mut audio = vec![[0.; 2]; index(4000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(1500.)..index(1700.)].fill([0.3; 2]);
    audio[index(3200.)..index(3700.)].fill([0.3; 2]);
    let words = vec![
        Word { text: "a".into(), start: 0., end: 500. },
        Word { text: "b".into(), start: 3200., end: 3700. },
    ];
    assert!(hesitations(&audio, &words).is_empty());
    let words = vec![
        Word { text: "a".into(), start: 0., end: 500. },
        Word { text: "b".into(), start: 1000., end: 1500. },
    ];
    // A very short burst (breath, consonant remnant) is not a hesitation.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(700.)..index(760.)].fill([0.3; 2]);
    audio[index(1000.)..index(1500.)].fill([0.3; 2]);
    assert!(hesitations(&audio, &words).is_empty());
    // Nor is a quiet one below the amplitude floor.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(700.)..index(900.)].fill([0.01; 2]);
    audio[index(1000.)..index(1500.)].fill([0.3; 2]);
    assert!(hesitations(&audio, &words).is_empty());
    // Nor is high-frequency noise (click, consonant): alternating sign
    // gives a huge zero-crossing rate and difference ratio.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    for (i, s) in audio[index(700.)..index(900.)].iter_mut().enumerate() {
        *s = if i % 2 == 0 { [0.3; 2] } else { [-0.3; 2] };
    }
    audio[index(1000.)..index(1500.)].fill([0.3; 2]);
    assert!(hesitations(&audio, &words).is_empty());
    // A tight gap between words is ordinary rhythm, not a hesitation.
    let mut audio = vec![[0.; 2]; index(1200.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(520.)..index(680.)].fill([0.3; 2]);
    audio[index(700.)..index(1200.)].fill([0.3; 2]);
    let tight = vec![
        Word { text: "a".into(), start: 0., end: 500. },
        Word { text: "b".into(), start: 700., end: 1200. },
    ];
    assert!(hesitations(&audio, &tight).is_empty());
    // Bursts separated by a tiny silence merge into one hesitation.
    let mut audio = vec![[0.; 2]; index(2000.)];
    audio[index(0.)..index(500.)].fill([0.3; 2]);
    audio[index(700.)..index(760.)].fill([0.3; 2]);
    audio[index(800.)..index(900.)].fill([0.3; 2]);
    audio[index(1000.)..index(1500.)].fill([0.3; 2]);
    assert_eq!(hesitations(&audio, &words), vec![index(700.)..index(900.)]);
}
