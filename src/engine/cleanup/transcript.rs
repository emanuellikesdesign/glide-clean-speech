//! Project the original transcript onto the current edit, including trims,
//! speed changes and voice-over offsets. Never rewrite caption words.
use super::cuts::{self, Cut};
use crate::engine::timemap::TimeMap;
use crate::project::model::{SpeechTrack, Timeline};

pub fn covers_narration(tl: &Timeline) -> bool {
    if tl.voiceovers.is_empty() {
        return tl
            .speech_tracks
            .iter()
            .any(|track| track.voice_id.is_none());
    }
    tl.voiceovers.iter().all(|vo| {
        tl.speech_tracks
            .iter()
            .any(|t| t.voice_id == Some(vo.id) && t.file == vo.file)
    })
}

pub fn reapply(tl: &mut Timeline, duration: f64) -> usize {
    let mut count = 0;
    for t in 0..tl.speech_tracks.len() {
        for i in 0..tl.speech_tracks[t].phrases.len() {
            if remove(tl, duration, t, i) {
                count += 1;
            }
        }
    }
    count
}

pub struct DisplayWord<'a> {
    pub source_start: f64,
    pub text: &'a str,
    pub start: f64,
    pub end: f64,
    pub phrase: Option<usize>,
    pub removed: Option<usize>,
}

pub fn visible<'a>(tl: &Timeline, track: &'a SpeechTrack, map: &TimeMap) -> Vec<DisplayWord<'a>> {
    let local;
    let (clock, offset) = if let Some(id) = track.voice_id {
        let Some(vo) = tl
            .voiceovers
            .iter()
            .find(|v| v.id == id && v.file == track.file)
        else {
            return vec![];
        };
        local = TimeMap::new(&vo.slices, vo.duration);
        (&local, map.to_playback_nearest(vo.start))
    } else {
        (map, 0.)
    };
    let mut ranges = vec![None; track.words.len()];
    for (index, phrase) in track.phrases.iter().enumerate() {
        if let Some(span) = ranges.get_mut(phrase.range.clone()) {
            let removed = tl.speech.iter().position(|mark| mark == &phrase.mark);
            span.fill(Some((index, removed)));
        }
    }
    let mut result = Vec::new();
    for (w, range) in track.words.iter().zip(ranges) {
        let removed = range.and_then(|(_, r)| r);
        let (start, end) = if let Some(index) = removed {
            let at = offset + clock.to_playback_nearest(tl.speech[index].start);
            (at, at)
        } else {
            let mid = (w.start + w.end) / 2.;
            let i = clock.links.partition_point(|l| l.src_end <= mid);
            let Some(link) = clock.links.get(i).filter(|l| l.src_start <= mid) else {
                continue;
            };
            let time = |ms: f64| {
                offset
                    + link.pb_start
                    + (ms.clamp(link.src_start, link.src_end) - link.src_start) / link.speed
            };
            (time(w.start), time(w.end))
        };
        if start < map.duration() || (removed.is_some() && start == map.duration()) {
            result.push(DisplayWord {
                source_start: w.start,
                text: &w.text,
                start,
                end: end.min(map.duration()),
                phrase: range.map(|p| p.0),
                removed,
            });
        }
    }
    result
}

pub fn clean_text(words: &[DisplayWord]) -> String {
    words
        .iter()
        .filter(|w| w.removed.is_none())
        .map(|w| w.text)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reuse exact source boundaries. Refuse to cut through a later manual edit.
pub fn remove(tl: &mut Timeline, duration: f64, track: usize, phrase: usize) -> bool {
    let Some(t) = tl.speech_tracks.get(track) else {
        return false;
    };
    let Some(p) = t.phrases.get(phrase) else {
        return false;
    };
    let mark = p.mark.clone();
    if t.voice_id != mark.voice_id || tl.speech.contains(&mark) {
        return false;
    }
    let cut = Cut {
        start: mark.start,
        end: mark.end,
        words: mark.words.clone(),
    };
    let applied = if let Some(id) = mark.voice_id {
        tl.voiceovers
            .iter_mut()
            .find(|v| v.id == id && v.file == t.file)
            .is_some_and(|vo| cuts::apply_voice(vo, &cut))
    } else {
        cuts::apply(tl, duration, &cut)
    };
    if applied {
        tl.speech.push(mark);
        tl.speech.sort_by(|a, b| {
            a.voice_id
                .cmp(&b.voice_id)
                .then(a.start.total_cmp(&b.start))
        });
    }
    applied
}
