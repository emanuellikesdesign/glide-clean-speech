//! Convert aligned word anchors to source-time edits. The audio is decoded
//! 48 kHz stereo; voice-over coordinates are relative to the narration file.
use std::ops::Range;

use crate::engine::typing;
use crate::project::model::{Timeline, VoiceOver};
use crate::project::recording::Word;

pub(crate) const SAMPLES_PER_MS: usize = 48;
const SEARCH: usize = 30 * SAMPLES_PER_MS;
const PAD: usize = 30 * SAMPLES_PER_MS;

#[derive(Clone, Debug)]
pub struct Cut {
    pub start: f64,
    pub end: f64,
    pub words: String,
}

fn index(ms: f64) -> usize {
    (ms * SAMPLES_PER_MS as f64).round() as usize
}

fn energy(s: &[f32; 2]) -> f64 {
    (s[0] as f64).powi(2) + (s[1] as f64).powi(2)
}

/// Find a continuous pause between acoustic anchors. Ignore isolated zero
/// crossings and brief stops inside a consonant.
fn pause(audio: &[[f32; 2]], gap: Range<usize>) -> Range<usize> {
    let mut longest = gap.start..gap.start;
    let mut start = gap.start;
    const BLOCK: usize = 5 * SAMPLES_PER_MS;
    for (i, block) in audio[gap.clone()].chunks_exact(BLOCK).enumerate() {
        let end = gap.start + (i + 1) * BLOCK;
        if block.iter().map(energy).sum::<f64>() > 2. * BLOCK as f64 * 0.015_f64.powi(2) {
            start = end;
        } else if end - start > longest.len() {
            longest = start..end;
        }
    }
    if longest.len() >= 15 * SAMPLES_PER_MS {
        longest
    } else {
        let mid = gap.start + gap.len() / 2;
        mid..mid
    }
}

/// Minimise 4 ms sliding energy, then the boundary sample itself. Prefer
/// the nominal point when a silent region has many identical minima.
fn snap(audio: &[[f32; 2]], target: usize, lo: usize, hi: usize) -> usize {
    let radius = 2 * SAMPLES_PER_MS;
    let a = target.saturating_sub(SEARCH).max(lo);
    let b = (target + SEARCH).min(hi);
    let mut sum = audio[a.saturating_sub(radius)..(a + radius).min(audio.len())]
        .iter()
        .map(energy)
        .sum::<f64>();
    let mut best = (f64::INFINITY, usize::MAX, target);
    for i in a..=b {
        let sample = audio.get(i).map_or(0., energy);
        let score = (sum.max(0.) + sample, i.abs_diff(target), i);
        if score < best {
            best = score;
        }
        if i >= radius {
            sum -= energy(&audio[i - radius]);
        }
        if let Some(s) = audio.get(i + radius) {
            sum += energy(s);
        }
    }
    best.2
}

pub fn plan(audio: &[[f32; 2]], words: &[Word], range: Range<usize>) -> Option<Cut> {
    let selected = words.get(range.clone())?;
    let first = selected.first()?;
    let last = selected.last()?;
    let prev = range.start.checked_sub(1).map(|i| &words[i]);
    let next = words.get(range.end);
    let left = prev.map_or(0, |w| index(w.end))..index(first.start);
    let right = index(last.end)..next.map_or(audio.len(), |w| index(w.start));
    if left.start > left.end
        || left.end >= right.start
        || right.start > right.end
        || right.end > audio.len()
    {
        return None;
    }
    let l = pause(audio, left.clone());
    let r = pause(audio, right.clone());
    let sentence = prev.is_some_and(|w| w.text.ends_with(['.', '!', '?']))
        || last.text.ends_with(['.', '!', '?']);
    let target_gap = if sentence { 125 } else { 60 } * SAMPLES_PER_MS;
    let keep_left = (target_gap / 2)
        .max(target_gap.saturating_sub(r.len()))
        .min(l.len());
    let keep_right = (target_gap - keep_left).min(r.len());
    let tolerance = if sentence {
        12 * SAMPLES_PER_MS
    } else {
        SEARCH
    };
    let a = if prev.is_none() {
        0
    } else if l.is_empty() {
        snap(audio, (l.start + PAD).min(left.end), left.start, left.end)
    } else {
        let nominal = l.start + keep_left;
        snap(
            audio,
            nominal,
            l.start.max(nominal.saturating_sub(tolerance)),
            l.end.min(nominal + tolerance),
        )
    };
    let b = if next.is_none() {
        audio.len()
    } else if r.is_empty() {
        snap(
            audio,
            r.end.saturating_sub(PAD).max(right.start),
            right.start,
            right.end,
        )
    } else {
        let nominal = r.end - keep_right;
        snap(
            audio,
            nominal,
            r.start.max(nominal.saturating_sub(tolerance)),
            r.end.min(nominal + tolerance),
        )
    };
    if b <= a + 20 * SAMPLES_PER_MS || (a == 0 && b == audio.len()) {
        return None;
    }
    Some(Cut {
        start: a as f64 / SAMPLES_PER_MS as f64,
        end: b as f64 / SAMPLES_PER_MS as f64,
        words: selected
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    })
}

/// Short voiced bursts in the gaps between aligned words: hesitations the
/// transcript missed. Sample ranges on the 48 kHz stereo timeline. A burst
/// must sit clear of the neighbouring words, sit inside a gap short enough
/// to be a hesitation rather than a real pause, and look like a hum rather
/// than speech or noise: long enough, loud enough, few zero crossings and
/// little high-frequency energy (first-difference ratio). Bursts separated
/// by a tiny silence are merged first, so "uh-uh-uh" counts as one.
pub fn hesitations(audio: &[[f32; 2]], words: &[Word]) -> Vec<Range<usize>> {
    const BLOCK: usize = 5 * SAMPLES_PER_MS;
    // Real hesitations run 150+ ms; shorter bursts in a gap are usually
    // breath, consonant tails or ordinary inter-word rhythm.
    const MIN: usize = 150 * SAMPLES_PER_MS;
    const MIN_GAP: usize = 300 * SAMPLES_PER_MS;
    const MAX: usize = 900 * SAMPLES_PER_MS;
    const MARGIN: usize = 20 * SAMPLES_PER_MS;
    // A burst flush against a word may be that word's tail: trim it away.
    const TRIM: usize = 10 * SAMPLES_PER_MS;
    const MAX_GAP: usize = 2500 * SAMPLES_PER_MS;
    const MERGE: usize = 40 * SAMPLES_PER_MS;
    // ~-36 dBFS per 5 ms block: catches quiet hesitations, rejects silence.
    const FLOOR: f64 = 0.015;
    const MIN_RMS_DB: f64 = -35.0;
    const MAX_ZCR: f64 = 1450.0; // zero crossings per second
    const MAX_HI: f64 = 0.013; // high-frequency energy ratio
    let mut out = vec![];
    // Require two word anchors. A trailing vowel can outlast its alignment.
    for pair in words.windows(2) {
        let gap = index(pair[0].end).min(audio.len())..index(pair[1].start).min(audio.len());
        if gap.len() < MIN_GAP || gap.len() > MAX_GAP {
            continue;
        }
        // Voiced runs, then merged across tiny silences.
        let mut runs: Vec<Range<usize>> = vec![];
        let mut run: Option<usize> = None;
        let mut voiced_end = gap.start;
        for (i, block) in audio[gap.clone()].chunks_exact(BLOCK).enumerate() {
            let start = gap.start + i * BLOCK;
            let end = start + BLOCK;
            let voiced =
                block.iter().map(energy).sum::<f64>() > 2. * BLOCK as f64 * FLOOR.powi(2);
            if voiced {
                run.get_or_insert(start);
                voiced_end = end;
            } else if let Some(s) = run.take() {
                runs.push(s..voiced_end);
            }
        }
        if let Some(s) = run {
            runs.push(s..voiced_end);
        }
        let mut merged: Vec<Range<usize>> = vec![];
        for r in runs {
            if let Some(last) = merged.last_mut() {
                if r.start.saturating_sub(last.end) <= MERGE {
                    last.end = r.end;
                    continue;
                }
            }
            merged.push(r);
        }
        for r in merged {
            let len = r.end - r.start;
            let touch_start = r.start < gap.start + MARGIN;
            let touch_end = r.end > gap.end.saturating_sub(MARGIN);
            if len < MIN || len > MAX {
                continue;
            }
            // Shape check on the mono mix: hesitations are low-frequency,
            // smooth and quiet; consonant remnants and clicks are not.
            let mut x2 = 0.;
            let mut d2 = 0.;
            let mut zc = 0usize;
            let mut prev = 0f32;
            for (i, s) in audio[r.clone()].iter().enumerate() {
                let m = (s[0] + s[1]) * 0.5;
                x2 += (m as f64) * (m as f64);
                if i > 0 {
                    let d = m - prev;
                    d2 += (d as f64) * (d as f64);
                    if (m < 0.) != (prev < 0.) {
                        zc += 1;
                    }
                }
                prev = m;
            }
            let n = (r.len() as f64).max(1.);
            let rms_db = 10. * (x2 / n).max(1e-20).log10();
            let zcr = zc as f64 / (n / SAMPLES_PER_MS as f64 / 1000.);
            let hi = if x2 > 0. { d2 / x2 } else { 0. };
            if rms_db >= MIN_RMS_DB && zcr <= MAX_ZCR && hi <= MAX_HI {
                let a = if touch_start { r.start + TRIM } else { r.start };
                let b = if touch_end { r.end - TRIM } else { r.end };
                out.push(a..b);
            }
        }
    }
    out
}

/// Keep the existing edit intact if `typing::cut` would discard a short
/// neighbouring piece or bridge a previous trim. Never cut the whole track.
pub fn apply(tl: &mut Timeline, duration: f64, cut: &Cut) -> bool {
    let (a, b) = (cut.start, cut.end);
    if !(0. <= a && a < b && b <= duration) {
        return false;
    }
    let (lo, hi) = if tl.slices.is_empty() {
        (0., duration)
    } else {
        let Some(sl) = tl.slices.iter().find(|s| s.start <= a && b <= s.end) else {
            return false;
        };
        (sl.start, sl.end)
    };
    if (a > 0. && a - lo < 100.) || (b < duration && hi - b < 100.) || (a == lo && b == hi) {
        return false;
    }
    if !typing::cut(tl, duration, a, b) {
        return false;
    }
    if let Some(right) = tl.slices.iter_mut().find(|s| s.start == b) {
        right.speech_join = Some([a, b]);
    }
    true
}

pub fn apply_voice(vo: &mut VoiceOver, cut: &Cut) -> bool {
    let mut local = Timeline::default();
    local.slices = vo.slices.clone();
    if !apply(&mut local, vo.duration, cut) {
        return false;
    }
    // These IDs belong to this file only.
    for (i, s) in local.slices.iter_mut().enumerate() {
        s.id = i as u64 + 1;
    }
    vo.slices = local.slices;
    true
}

#[cfg(test)]
mod tests {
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
}
