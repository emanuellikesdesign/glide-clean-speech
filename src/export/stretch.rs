//! Pitch-preserving time stretch for slices played at another speed.
//!
//! Resampling a slice at 2x plays it twice as fast and also raises the voice
//! by an octave. This keeps the pitch: the playback is rebuilt from
//! overlapping 20 ms frames of the recording, one every 10 ms. A frame starts
//! where the speed puts it, give or take 10 ms, and is moved to the spot in
//! that range whose waveform matches the frame before it best, so the two fade
//! into each other without a jump in the waveform (WSOLA, waveform-similarity
//! overlap-add). The fades are complementary sine-squared windows: where the
//! frames line up they add back to the original sample, and noise, which
//! never lines up, keeps its level.

use super::audio::{Stereo, sample};

/// Frame length, and the playback step from one frame to the next: 20 ms and
/// 10 ms at 48 kHz.
const WINDOW: usize = 960;
const HOP: usize = WINDOW / 2;
/// How far a frame may move from where the speed puts it. 10 ms lines up
/// with any voice pitch down to 50 Hz and is the most the sound can lead or
/// lag the picture.
const SEARCH: usize = HOP;
/// The first match search compares 12-sample averages (4 kHz), then refines
/// around its pick at full rate.
const COARSE: usize = 12;

/// `src` in `out_len` frames: the same sound at `src.len() / out_len` times
/// the speed, at the original pitch. The result starts with the source's own
/// first 10 ms, so it joins what was played before it.
pub fn stretch(src: &[Stereo], out_len: usize) -> Vec<Stereo> {
    let n = src.len();
    let mut out = vec![[0.0f32; 2]; out_len];
    if n == 0 || out_len == 0 {
        return out;
    }
    if n < WINDOW {
        // Under 20 ms there is nothing to overlap. Such a fragment is a tick,
        // and its pitch isn't heard.
        return (0..out_len).map(|k| sample(src, k as f64 * n as f64 / out_len as f64)).collect();
    }
    let up: Vec<f32> = (0..HOP)
        .map(|i| {
            let s = ((i as f32 + 0.5) / HOP as f32 * std::f32::consts::FRAC_PI_2).sin();
            s * s
        })
        .collect();
    let down: Vec<f32> = up.iter().rev().copied().collect();
    let mono: Vec<f32> = src.iter().map(|s| (s[0] + s[1]) * 0.5).collect();
    let coarse: Vec<f32> = mono.chunks_exact(COARSE).map(|c| c.iter().sum::<f32>() / COARSE as f32).collect();
    let speed = n as f64 / out_len as f64;
    let mut previous: Option<usize> = None;
    for k in 0..out_len.div_ceil(HOP) {
        let used = (out_len - k * HOP).min(WINDOW);
        // A frame ends inside the source, so nothing past a cut is ever read.
        let last = n - used;
        let nominal = k as f64 * HOP as f64 * speed;
        // Below half speed the last full-size frames would start where a
        // whole frame no longer fits: they then start as late as they can.
        let hi = (nominal + SEARCH as f64).min(last as f64) as usize;
        let lo = ((nominal - SEARCH as f64).max(0.0) as usize).min(hi);
        let at = match previous {
            None => 0,
            Some(before) => {
                // The frame before fades out over this one's first half.
                let overlap = used.min(HOP);
                let y = &mono[before + HOP..before + HOP + overlap];
                let wanted = (nominal as usize).clamp(lo, hi);
                let near = if overlap < COARSE {
                    wanted
                } else {
                    // 12-sample averages first, then full rate around that pick.
                    let averages: Vec<f32> = y.chunks_exact(COARSE).map(|c| c.iter().sum::<f32>() / COARSE as f32).collect();
                    let e = energy(&averages);
                    let (first, last_on_grid) = ((lo + COARSE - 1) / COARSE, hi / COARSE);
                    // Near the end of a slice a single position may be left,
                    // and it needn't be on the grid.
                    if first <= last_on_grid {
                        closest(first, last_on_grid, wanted / COARSE, |j| similarity(&coarse, j, &averages, e)) * COARSE
                    } else {
                        wanted
                    }
                };
                let e = energy(y);
                closest(near.saturating_sub(COARSE - 1).max(lo), (near + COARSE - 1).min(hi), wanted, |c| similarity(&mono, c, y, e))
            }
        };
        for (u, (o, s)) in out[k * HOP..k * HOP + used].iter_mut().zip(&src[at..at + used]).enumerate() {
            let w = match u {
                u if u >= HOP => down[u - HOP],
                // Nothing fades out over the first frame: it is the source.
                0.. if k == 0 => 1.0,
                u => up[u],
            };
            o[0] += s[0] * w;
            o[1] += s[1] * w;
        }
        previous = Some(at);
    }
    out
}

fn energy(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum()
}

/// Cosine similarity of `x[at..][..y.len()]` with `y`, whose energy is known.
fn similarity(x: &[f32], at: usize, y: &[f32], y_energy: f32) -> f32 {
    let (mut dot, mut ex) = (0.0f32, 0.0f32);
    for (v, w) in x[at..at + y.len()].iter().zip(y) {
        dot += v * w;
        ex += v * v;
    }
    dot / (ex * y_energy + 1e-9).sqrt()
}

/// The index in `lo..=hi` with the highest score. `score` runs nearest
/// `center` first and only a strictly better score replaces the pick, so
/// equal matches stay as close as possible to `center`.
fn closest(lo: usize, hi: usize, center: usize, mut score: impl FnMut(usize) -> f32) -> usize {
    let center = center.clamp(lo, hi) as isize;
    let mut best: Option<(usize, f32)> = None;
    for step in 0..=(hi - lo) as isize {
        for c in [center + step, center - step] {
            if (lo as isize..=hi as isize).contains(&c) {
                let s = score(c as usize);
                if best.as_ref().is_none_or(|&(_, b)| s > b) {
                    best = Some((c as usize, s));
                }
            }
        }
    }
    best.map_or(center as usize, |(c, _)| c)
}

#[cfg(test)]
mod tests;
