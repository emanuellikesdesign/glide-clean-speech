//! Min/max peaks of a recorded track at a few window sizes, so the timeline
//! can draw its waveform at any zoom without touching the samples again.

use std::path::Path;

#[cfg(test)]
use crate::capture::mixer::RATE;
use crate::export::audio::Stereo;
use crate::project::recording::AudioTrack;

/// Samples per window at the finest level: a third of a millisecond.
const BASE: usize = 16;
/// Each coarser level covers this many windows of the level before.
const RATIO: usize = 16;
const QUIET: [f32; 2] = [f32::INFINITY, f32::NEG_INFINITY];

fn over(windows: &[[f32; 2]]) -> [f32; 2] {
    if windows.is_empty() { [0.0; 2] } else { windows.iter().fold(QUIET, |[lo, hi], &[l, h]| [lo.min(l), hi.max(h)]) }
}

/// Samples per window at `level`.
fn window(level: usize) -> usize {
    BASE * RATIO.pow(level as u32)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Peaks {
    /// Level `i` holds the minimum and maximum over each window of
    /// `BASE * RATIO^i` samples, across both channels. 24 KB per second of
    /// recording.
    levels: Vec<Vec<[f32; 2]>>,
    /// The loudest sample in the track (0..1).
    peak: f32,
}

impl Peaks {
    pub fn build(samples: &[Stereo]) -> Self {
        let mut levels = vec![samples
            .chunks(BASE)
            .map(|c| c.iter().fold(QUIET, |[lo, hi], s| [lo.min(s[0]).min(s[1]), hi.max(s[0]).max(s[1])]))
            .collect::<Vec<_>>()];
        let peak = levels[0].iter().map(|[lo, hi]| lo.abs().max(hi.abs())).fold(0.0, f32::max);
        // `chunks` keeps a shorter last group, so every level spans the track.
        while levels.last().is_some_and(|fine| fine.len() > RATIO) {
            levels.push(levels.last().unwrap().chunks(RATIO).map(over).collect());
        }
        Self { levels, peak }
    }

    /// The peaks of a recorded track, or None when it wasn't recorded or
    /// can't be read.
    pub fn track(dir: &Path, track: &Option<AudioTrack>) -> Option<Self> {
        let t = track.as_ref()?;
        let samples = crate::media::read_audio(&dir.join(&t.file), t.track).ok()?;
        Some(Self::build(&samples))
    }

    /// Samples in the track, rounded up to the finest window.
    pub fn len(&self) -> usize {
        self.levels[0].len() * BASE
    }

    /// The loudest sample in the track (0..1).
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// The minimum and maximum over samples `from..to` of the track (0, 0
    /// where it's silent or beyond the end). Windows that straddle either
    /// end count whole, so a column may show up to one window of its
    /// neighbours: at the finest level a third of a millisecond.
    pub fn range(&self, from: usize, to: usize) -> [f32; 2] {
        let to = to.min(self.len());
        if from >= to {
            return [0.0; 2];
        }
        // The coarsest level whose windows still fit inside the range.
        let level = (0..self.levels.len()).rev().find(|&i| window(i) <= to - from).unwrap_or(0);
        let windows = &self.levels[level];
        let (first, past) = ((from / window(level)).min(windows.len()), ((to - 1) / window(level) + 1).min(windows.len()));
        over(windows.get(first..past).unwrap_or(&[]))
    }

    /// Both tracks at once: what the recording sounds like.
    pub fn union(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        let (a, b) = match (a, b) {
            (Some(both), None) | (None, Some(both)) => return Some(both),
            (Some(a), Some(b)) => (a, b),
            (None, None) => return None,
        };
        let levels = (0..a.levels.len().max(b.levels.len()))
            .map(|i| {
                let (x, y) = (a.levels.get(i).map(Vec::as_slice), b.levels.get(i).map(Vec::as_slice));
                (0..x.map_or(0, |x| x.len()).max(y.map_or(0, |y| y.len())))
                    .map(|j| {
                        let [xl, xh] = x.and_then(|x| x.get(j)).copied().unwrap_or(QUIET);
                        let [yl, yh] = y.and_then(|y| y.get(j)).copied().unwrap_or(QUIET);
                        [xl.min(yl), xh.max(yh)]
                    })
                    .collect()
            })
            .collect();
        Some(Self { levels, peak: a.peak.max(b.peak) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `level` loud in `from..to` ms, silent elsewhere (left inverted).
    fn burst(seconds: f64, from: f64, to: f64, level: f32) -> Vec<Stereo> {
        (0..(seconds * RATE) as usize)
            .map(|i| {
                let ms = i as f64 * 1000.0 / RATE;
                let v = if (from..to).contains(&ms) { level * (std::f64::consts::TAU * 440.0 * i as f64 / RATE).sin() as f32 } else { 0.0 };
                [-v, v]
            })
            .collect()
    }

    fn truth(samples: &[Stereo], from: usize, to: usize) -> [f32; 2] {
        samples[from..to].iter().fold(QUIET, |[lo, hi], s| [lo.min(s[0]).min(s[1]), hi.max(s[0]).max(s[1])])
    }

    #[test]
    fn every_level_shows_all_the_sound_and_no_other() {
        let samples = burst(2.0, 1000.0, 1500.0, 0.5);
        let p = Peaks::build(&samples);
        assert_eq!((p.len(), p.peak()), (96_000, 0.5));
        assert_eq!(p.range(48_000, 72_000), [-0.5, 0.5]);
        assert_eq!(p.range(200_000, 300_000), [0.0; 2]);
        assert_eq!(p.range(50_000, 50_000), [0.0; 2]);
        for size in [16usize, 256, 4096, 65_536] {
            for from in (0..96_000).step_by(size) {
                let to = (from + size).min(96_000);
                let [lo, hi] = p.range(from, to);
                let [tlo, thi] = truth(&samples, from, to);
                assert!(lo <= tlo && hi >= thi, "{from}..{to} hides sound: {lo}..{hi} vs {tlo}..{thi}");
                // Far from the burst, whole neighbouring windows are silent too.
                if to <= 48_000usize.saturating_sub(size) || from >= 72_000usize + size {
                    assert_eq!([lo, hi], [0.0; 2], "{from}..{to} shows sound in silence");
                }
            }
        }
    }

    #[test]
    fn union_covers_both_tracks() {
        let a = Peaks::build(&burst(1.0, 0.0, 500.0, 0.25));
        let b = Peaks::build(&burst(2.0, 1500.0, 2000.0, 0.5));
        let both = Peaks::union(Some(a.clone()), Some(b.clone())).unwrap();
        assert_eq!((both.len(), both.peak()), (96_000, 0.5));
        assert_eq!(both.range(0, 24_000), [-0.25, 0.25]);
        assert_eq!(both.range(36_864, 65_536), [0.0; 2]);
        assert_eq!(both.range(72_000, 96_000), [-0.5, 0.5]);
        for alone in [&a, &b] {
            let same = Peaks::union(Some(alone.clone()), None).unwrap();
            assert_eq!((same.len(), same.peak()), (alone.len(), alone.peak()));
            assert_eq!(same.range(0, 24_000), alone.range(0, 24_000));
            assert_eq!(Peaks::union(None, Some(alone.clone())).unwrap().peak(), alone.peak());
        }
        assert!(Peaks::union(None, None).is_none());
        let silent = Peaks::build(&vec![[0.0; 2]; 4800]);
        assert_eq!((silent.len(), silent.peak()), (4800, 0.0));
    }
}
