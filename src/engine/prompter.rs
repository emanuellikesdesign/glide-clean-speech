//! Pure teleprompter model: script tokenization and markup, voice-activity
//! gating, word tracking (both hands-free voice-paced and live transcript
//! alignment), smooth scroll targeting, and screen placement geometry.

/// Where the teleprompter window sits on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Placement {
    /// Centered at the top edge, hugging the MacBook notch / camera lens.
    #[default]
    Notch,
    TopLeft,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    /// User-positioned floating window anywhere on screen.
    Floating,
}

impl Placement {
    pub const GRID: [Placement; 9] = [
        Self::TopLeft, Self::Notch, Self::TopRight,
        Self::MiddleLeft, Self::Center, Self::MiddleRight,
        Self::BottomLeft, Self::BottomCenter, Self::BottomRight,
    ];
    pub const ALL: [Placement; 10] = [
        Self::Notch, Self::TopLeft, Self::TopRight, Self::MiddleRight, Self::BottomRight,
        Self::BottomCenter, Self::BottomLeft, Self::MiddleLeft, Self::Center, Self::Floating,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Placement::Notch => "Top center",
            Placement::TopLeft => "Top left",
            Placement::TopRight => "Top right",
            Self::MiddleLeft => "Middle left",
            Self::Center => "Center",
            Self::MiddleRight => "Middle right",
            Self::BottomCenter => "Bottom center",
            Placement::BottomLeft => "Bottom left",
            Placement::BottomRight => "Bottom right",
            Placement::Floating => "Floating",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Placement::Notch => "Notch",
            Placement::TopLeft => "Top-L",
            Placement::TopRight => "Top-R",
            Self::MiddleLeft => "Mid-L",
            Self::Center => "Center",
            Self::MiddleRight => "Mid-R",
            Self::BottomCenter => "Bot-C",
            Placement::BottomLeft => "Bot-L",
            Placement::BottomRight => "Bot-R",
            Placement::Floating => "Float",
        }
    }

    /// Cycle to the next placement preset.
    pub fn next(self) -> Placement {
        let index = Self::ALL.iter().position(|&p| p == self).unwrap();
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Placement::Notch => "notch",
            Placement::TopLeft => "top-left",
            Placement::TopRight => "top-right",
            Self::MiddleLeft => "middle-left",
            Self::Center => "center",
            Self::MiddleRight => "middle-right",
            Self::BottomCenter => "bottom-center",
            Placement::BottomLeft => "bottom-left",
            Placement::BottomRight => "bottom-right",
            Placement::Floating => "floating",
        }
    }

    pub fn parse(s: &str) -> Placement {
        match s {
            "top-left" => Placement::TopLeft,
            "top-right" => Placement::TopRight,
            "middle-left" => Self::MiddleLeft,
            "center" => Self::Center,
            "middle-right" => Self::MiddleRight,
            "bottom-center" => Self::BottomCenter,
            "bottom-left" => Placement::BottomLeft,
            "bottom-right" => Placement::BottomRight,
            "floating" => Placement::Floating,
            _ => Placement::Notch,
        }
    }
}

/// Simple rectangle in AppKit screen points (origin at bottom-left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl ScreenRect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
}

/// Compute the teleprompter panel frame in AppKit screen points (bottom-left origin).
///
/// - `full`: full display frame (`NSScreen.frame`)
/// - `visible`: usable frame minus menu bar / Dock (`NSScreen.visibleFrame`)
/// - `notch_top`: extra top inset when the display has a notch (e.g. `safeAreaInsets.top`),
///   used to position the panel cleanly right below the camera housing.
/// - `size`: desired `(width, height)` in points
/// - `custom_origin`: saved bottom-left origin when `placement == Placement::Floating`
pub fn panel_rect(
    placement: Placement,
    full: ScreenRect,
    visible: ScreenRect,
    notch_top: f64,
    size: (f64, f64),
    custom_origin: Option<[f64; 2]>,
) -> ScreenRect {
    let margin = 16.0;
    let w = size.0.min((visible.w - 2.0 * margin).max(260.0)).max(260.0);
    let h = size.1.min((visible.h - 2.0 * margin).max(120.0)).max(120.0);

    let mid_x = visible.x + (visible.w - w) / 2.;
    let mid_y = visible.y + (visible.h - h) / 2.;
    let (raw_x, raw_y) = match placement {
        Placement::Notch => {
            let x = full.x + (full.w - w) / 2.0;
            // On a notched Mac, tuck right underneath the camera housing;
            // otherwise hug the top edge below the menu bar.
            let y = if notch_top > 0.0 {
                full.y + full.h - notch_top - h - 4.0
            } else {
                visible.y + visible.h - h - 8.0
            };
            (x, y)
        }
        Placement::TopLeft => (visible.x + margin, visible.y + visible.h - h - margin),
        Placement::TopRight => (visible.x + visible.w - w - margin, visible.y + visible.h - h - margin),
        Placement::MiddleLeft => (visible.x + margin, mid_y),
        Placement::Center => (mid_x, mid_y),
        Placement::MiddleRight => (visible.x + visible.w - w - margin, mid_y),
        Placement::BottomCenter => (mid_x, visible.y + margin),
        Placement::BottomLeft => (visible.x + margin, visible.y + margin),
        Placement::BottomRight => (visible.x + visible.w - w - margin, visible.y + margin),
        Placement::Floating => match custom_origin {
            Some([cx, cy]) => (cx, cy),
            None => (
                visible.x + (visible.w - w) / 2.0,
                visible.y + visible.h - h - 40.0,
            ),
        },
    };

    // Clamp to keep the panel reachable on screen.
    let min_x = full.x + 4.0;
    let max_x = (full.x + full.w - w - 4.0).max(min_x);
    let min_y = full.y + 4.0;
    let max_y = (full.y + full.h - h - 4.0).max(min_y);

    ScreenRect::new(raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y), w, h)
}

/// Moving between positions keeps the script's line breaks and controls fixed.
pub fn default_size(_placement: Placement) -> (f64, f64) {
    (520., 248.)
}

/// How quickly a passage is read, relative to the script's reading speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    #[default]
    Normal,
    /// Between `[slow]` and `[/slow]`.
    Slow,
    /// Between `[fast]` and `[/fast]`.
    Fast,
}

impl Pace {
    pub const SLOW_RATE: f64 = 0.75;
    pub const FAST_RATE: f64 = 1.3;

    /// Words per minute in this passage, relative to the script's speed.
    pub fn rate(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Slow => Self::SLOW_RATE,
            Self::Fast => Self::FAST_RATE,
        }
    }

    /// The badge's label (`None` for ordinary text).
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Normal => None,
            Self::Slow => Some("SLOW"),
            Self::Fast => Some("FAST"),
        }
    }
}

/// What one piece of script markup does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkKind {
    /// `[pause 2]`: scrolling waits this many seconds before the next word.
    Pause(f64),
    /// `[slow]` or `[fast]`. The passage up to the matching
    /// [`MarkKind::End`] is read at that pace.
    Start(Pace),
    /// `[/slow]` or `[/fast]`.
    End(Pace),
}

impl MarkKind {
    /// Seconds a reader waits out at this markup.
    pub fn pause_secs(self) -> f64 {
        match self {
            Self::Pause(secs) => secs,
            _ => 0.0,
        }
    }
}

/// Valid script markup, shown as a badge instead of its text.
///
/// The script keeps its markup as plain text; only what the parser
/// recognizes becomes a mark. Anything else stays ordinary text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Byte range of the markup in [`Script::text`].
    pub start: usize,
    pub end: usize,
    /// Index of the first word after the markup ([`Script::len`] at the end).
    pub word: usize,
    pub kind: MarkKind,
}

impl Mark {
    /// Text inside the badge: `PAUSE 2`, `SLOW`, `FAST` or `END`.
    pub fn label(&self) -> String {
        match self.kind {
            MarkKind::Pause(secs) => format!("PAUSE {}", format_secs(secs)),
            MarkKind::Start(pace) => pace.label().unwrap_or_default().to_owned(),
            MarkKind::End(_) => "END".to_owned(),
        }
    }

    /// The passage a badge belongs to (`None` for a pause).
    pub fn pace(&self) -> Pace {
        match self.kind {
            MarkKind::Start(pace) | MarkKind::End(pace) => pace,
            MarkKind::Pause(_) => Pace::Normal,
        }
    }
}

/// `*word*`: emphasized in the teleprompter, without its asterisks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emphasis {
    /// Byte range of the emphasized text in [`Script::text`].
    pub start: usize,
    pub end: usize,
}

/// A single word inside a [`Script`], preserving its exact byte span in `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// UTF-8 byte range in `Script::text`.
    pub start: usize,
    pub end: usize,
    /// Normalized token (lowercase ASCII/Unicode alphanumerics) for matching.
    pub norm: String,
    /// Line index (0-based) within the original script.
    pub line: usize,
    /// How quickly the word is read.
    pub pace: Pace,
}

/// Tokenized teleprompter script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub text: String,
    pub words: Vec<Word>,
    pub line_count: usize,
    /// Recognized markup in reading order. Badge text is not script words.
    marks: Vec<Mark>,
    emphasis: Vec<Emphasis>,
}

impl Script {
    pub fn parse(text: &str) -> Self {
        let Markup { marks, emphasis, passages } = parse_markup(text);
        // Markup is replaced by badges (or nothing), so it can't be part of
        // a word. It separates words like whitespace does.
        let mut hidden = vec![false; text.len()];
        for m in &marks {
            hidden[m.start..m.end].fill(true);
        }
        for e in &emphasis {
            hidden[e.start - 1] = true;
            hidden[e.end] = true;
        }

        let mut words = Vec::new();
        let mut line = 0usize;
        let mut in_word = false;
        let mut word_start = 0usize;

        for (idx, ch) in text.char_indices() {
            if ch.is_whitespace() || hidden[idx] {
                if in_word {
                    push_word(text, word_start, idx, line, &mut words);
                    in_word = false;
                }
                if ch == '\n' {
                    line += 1;
                }
            } else if !in_word {
                in_word = true;
                word_start = idx;
            }
        }
        if in_word {
            push_word(text, word_start, text.len(), line, &mut words);
        }

        let mut marks = marks;
        let mut next = 0;
        for m in &mut marks {
            while next < words.len() && words[next].start < m.start {
                next += 1;
            }
            m.word = next;
        }
        for &(from, until, pace) in &passages {
            // A passage's own tags are outside it. An inner passage is
            // visited later and takes precedence over the outer one.
            for w in words.iter_mut().filter(|w| w.start >= from && w.start < until) {
                w.pace = pace;
            }
        }

        let line_count = if text.is_empty() { 0 } else { line + 1 };
        Script {
            text: text.to_owned(),
            words,
            line_count,
            marks,
            emphasis,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// Recognized markup, in reading order.
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Emphasized text, in reading order.
    pub fn emphasis(&self) -> &[Emphasis] {
        &self.emphasis
    }

    /// Seconds the reader spends on words `from_word..` at `wpm`.
    pub fn reading_secs(&self, from_word: usize, wpm: f64) -> f64 {
        let wpm = wpm.max(30.0);
        self.words[from_word..]
            .iter()
            .map(|w| 60.0 / (wpm * w.pace.rate()))
            .sum()
    }

    /// Seconds waited out at the pauses at or after `from_mark` (an index
    /// into [`Script::marks`]).
    pub fn pause_secs(&self, from_mark: usize) -> f64 {
        self.marks[from_mark..].iter().map(|m| m.kind.pause_secs()).sum()
    }

    /// How long the whole script takes to read: its words at `wpm` (slower
    /// passages take longer) plus its pauses.
    pub fn estimated_duration_secs(&self, wpm: f64) -> f64 {
        self.reading_secs(0, wpm) + self.pause_secs(0)
    }

    pub fn remaining_secs(&self, word_index: usize, wpm: f64) -> f64 {
        self.reading_secs(word_index, wpm) + self.pause_secs(0)
    }
}

/// `2` or `2.5`: no trailing zeros.
fn format_secs(secs: f64) -> String {
    let s = format!("{secs:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn push_word(text: &str, start: usize, end: usize, line: usize, out: &mut Vec<Word>) {
    let raw = &text[start..end];
    let norm = normalize_token(raw);
    if !norm.is_empty() {
        out.push(Word {
            start,
            end,
            norm,
            line,
            pace: Pace::Normal,
        });
    }
}

/// The tag that starts at `s` (`[` is its first byte): its length in bytes
/// and what it does. `None` for anything that isn't recognized markup.
fn tag(s: &str) -> Option<(usize, MarkKind)> {
    let body = s.strip_prefix('[')?;
    let close = body.find(']')?;
    let inner = body[..close].trim();
    if inner.contains(['[', '\n']) {
        return None;
    }
    let kind = match inner.to_ascii_lowercase().as_str() {
        "slow" => MarkKind::Start(Pace::Slow),
        "fast" => MarkKind::Start(Pace::Fast),
        "/slow" => MarkKind::End(Pace::Slow),
        "/fast" => MarkKind::End(Pace::Fast),
        "pause" => MarkKind::Pause(1.0),
        other => MarkKind::Pause(pause_length(other.strip_prefix("pause")?)?),
    };
    Some((1 + close + 1, kind))
}

/// The seconds in `2`, `2.5s` or `2 seconds`, after the word `pause`.
fn pause_length(rest: &str) -> Option<f64> {
    let mut words = rest.split_whitespace();
    let first = words.next()?;
    let digits: String = first.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut unit = first[digits.len()..].to_ascii_lowercase();
    unit.push_str(&words.next().unwrap_or_default().to_ascii_lowercase());
    if words.next().is_some() || digits.is_empty() || digits.matches('.').count() > 1 {
        return None;
    }
    if !matches!(unit.trim(), "" | "s" | "sec" | "secs" | "second" | "seconds") {
        return None;
    }
    let secs = digits.parse::<f64>().ok()?;
    (secs.is_finite() && secs <= 3600.0).then_some(secs)
}

/// What [`parse_markup`] found in a script.
struct Markup {
    marks: Vec<Mark>,
    emphasis: Vec<Emphasis>,
    /// Where each passage's text is: after its opening tag and before its
    /// closing tag.
    passages: Vec<(usize, usize, Pace)>,
}

/// Recognized markup and emphasized text in `text`.
fn parse_markup(text: &str) -> Markup {
    let mut marks: Vec<Mark> = Vec::new();
    let mut emphasis = Vec::new();
    let mut passages = Vec::new();
    // Opening tags waiting for their closing tag: where each passage's
    // text starts, and its pace.
    let mut open: Vec<(usize, Pace)> = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let tail = &text[i..];
        if tail.starts_with('[')
            && let Some((len, kind)) = tag(tail)
        {
            match kind {
                MarkKind::End(pace) => {
                    // A closing tag ends the passage that opened last.
                    // Any other closing tag is ordinary text.
                    if let Some((from, _)) = open.pop_if(|(_, p)| *p == pace) {
                        passages.push((from, i, pace));
                        marks.push(Mark { start: i, end: i + len, word: 0, kind });
                    } else {
                        i += 1;
                        continue;
                    }
                }
                MarkKind::Start(pace) => {
                    open.push((i + len, pace));
                    marks.push(Mark { start: i, end: i + len, word: 0, kind });
                }
                MarkKind::Pause(_) => marks.push(Mark { start: i, end: i + len, word: 0, kind }),
            }
            i += len;
            continue;
        }
        if tail.starts_with('*')
            // `a*b*c` keeps its asterisks.
            && text[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric())
            && let Some(end) = emphasis_end(text, i)
        {
            emphasis.push(Emphasis { start: i + 1, end });
            i = end + 1;
            continue;
        }
        i += text[i..].chars().next().map_or(1, |c| c.len_utf8());
    }
    // A passage left open is ordinary text, like unknown markup.
    let unclosed: Vec<usize> = open.into_iter().map(|(from, _)| from).collect();
    marks.retain(|m| !(matches!(m.kind, MarkKind::Start(_)) && unclosed.contains(&m.end)));
    // The outermost passage comes first, so an inner one is applied over it.
    passages.sort_by_key(|(from, _, _)| *from);
    Markup { marks, emphasis, passages }
}

/// The asterisk that closes an emphasis opened at `start`, if this is one.
/// An emphasis stays on its line and holds at least one character.
fn emphasis_end(text: &str, start: usize) -> Option<usize> {
    let base = start + 1;
    let first = text[base..].chars().next()?;
    if first.is_whitespace() || first == '*' {
        return None;
    }
    let mut prev = first;
    for (at, c) in text[base..].char_indices() {
        if c == '*' {
            // `* word *` is not emphasis, and `*word*x` keeps its asterisks.
            if prev.is_whitespace() || text[base + at + 1..].chars().next().is_some_and(|n| n.is_alphanumeric()) {
                return None;
            }
            return Some(base + at);
        }
        if c == '\n' {
            return None;
        }
        prev = c;
    }
    None
}

/// Lowercase and strip leading/trailing punctuation, keeping letters/digits/apostrophes.
pub fn normalize_token(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

/// Adaptive voice-activity gate for hands-free scrolling.
///
/// Tracks a slow-moving ambient noise floor and uses hysteresis plus a short
/// hang time so natural pauses between words don't cause jerky stop/start
/// scrolling, while stopping to think or take a breath cleanly pauses.
#[derive(Clone, Debug)]
pub struct VoiceGate {
    /// Current adaptive noise floor (RMS 0..1).
    noise_floor: f32,
    /// Smoothed RMS level for display (0..1).
    smoothed_level: f32,
    /// Whether the speaker is currently considered active.
    speaking: bool,
    /// Seconds remaining before silence flips `speaking` to false.
    hang_remaining: f64,
    /// Minimum RMS threshold even in a dead-quiet room.
    min_threshold: f32,
    /// Hang time in seconds after speech drops below the release threshold.
    hang_secs: f64,
}

impl Default for VoiceGate {
    fn default() -> Self {
        Self {
            noise_floor: 0.006,
            smoothed_level: 0.0,
            speaking: false,
            hang_remaining: 0.0,
            min_threshold: 0.018,
            hang_secs: 0.42,
        }
    }
}

impl VoiceGate {
    /// Feed a new RMS microphone sample (`0.0..=1.0`) and elapsed `dt` seconds.
    /// Returns `true` when the speaker is active.
    pub fn update(&mut self, rms: f32, dt: f64) -> bool {
        let rms = rms.clamp(0.0, 1.0);
        let dt = dt.clamp(0.0, 0.25);

        // Smooth display level: fast attack, gentle release.
        let alpha = if rms > self.smoothed_level { 0.45 } else { 0.14 };
        self.smoothed_level += (rms - self.smoothed_level) * alpha;

        // Hysteresis thresholds relative to the ambient noise floor.
        let attack = (self.noise_floor * 3.0).max(self.min_threshold);
        let release = (self.noise_floor * 2.1).max(self.min_threshold * 0.7);

        if rms >= attack {
            self.speaking = true;
            self.hang_remaining = self.hang_secs;
        } else if self.speaking {
            if rms >= release {
                // Still sustaining speech.
                self.hang_remaining = self.hang_secs;
            } else {
                self.hang_remaining -= dt;
                if self.hang_remaining <= 0.0 {
                    self.speaking = false;
                    self.hang_remaining = 0.0;
                }
            }
        }

        // Adapt noise floor slowly when not speaking (or when quieter than current floor).
        if !self.speaking || rms < self.noise_floor {
            let rate = if rms < self.noise_floor { 0.08 } else { 0.015 };
            self.noise_floor = (self.noise_floor + (rms - self.noise_floor) * rate).clamp(0.002, 0.08);
        }

        self.speaking
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub fn level(&self) -> f32 {
        self.smoothed_level
    }

    pub fn reset(&mut self) {
        self.speaking = false;
        self.hang_remaining = 0.0;
        self.smoothed_level = 0.0;
    }
}

/// Snapshot of tracker state for rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackerSnapshot {
    pub word_index: usize,
    pub total_words: usize,
    pub speaking: bool,
    pub auto_scroll: bool,
    pub level: f32,
    pub progress: f64,
    pub remaining_secs: f64,
    /// Seconds left in the script's pause the reader is waiting out (0 when
    /// none).
    pub pause_remaining: f64,
}

/// Tracks the user's current position in the script.
///
/// Combines hands-free voice-paced advancement (starts immediately when you
/// speak, pauses the moment you stop) with optional live transcript alignment
/// via [`Tracker::apply_spoken_words`] to lock directly onto spoken words.
///
/// The script's markup is followed too. At a `[pause]`, scrolling waits out
/// the pause even if the reader keeps talking; speech that starts again
/// after a silence ends the wait sooner. Between `[slow]` and `[fast]`
/// passages, words take more or less time.
#[derive(Clone, Debug)]
pub struct Tracker {
    script: Script,
    word_index: usize,
    /// Fractional progress within the current word (`0.0..1.0`).
    frac: f64,
    pub wpm: f64,
    pub auto_scroll: bool,
    gate: VoiceGate,
    /// First piece of markup whose pause may still be waiting: an index
    /// into [`Script::marks`].
    pause_cursor: usize,
    /// Seconds left in the pause being waited out.
    pause_remaining: f64,
    /// Whether the microphone was live on the previous [`Tracker::update`].
    was_speaking: bool,
}

impl Tracker {
    pub fn new(text: &str, wpm: f64, auto_scroll: bool) -> Self {
        let mut t = Self {
            script: Script::parse(text),
            word_index: 0,
            frac: 0.0,
            wpm: wpm.clamp(60.0, 320.0),
            auto_scroll,
            gate: VoiceGate::default(),
            pause_cursor: 0,
            pause_remaining: 0.0,
            was_speaking: false,
        };
        t.enter_pauses();
        t
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    pub fn set_script(&mut self, text: &str) {
        if self.script.text == text {
            return;
        }
        self.script = Script::parse(text);
        self.word_index = self.word_index.min(self.script.len().saturating_sub(1));
        self.frac = 0.0;
        self.pause_cursor = 0;
        // Editing the script never makes the reader wait.
        self.skip_pauses();
    }

    pub fn set_wpm(&mut self, wpm: f64) {
        self.wpm = wpm.clamp(60.0, 320.0);
    }

    pub fn set_auto_scroll(&mut self, on: bool) {
        self.auto_scroll = on;
    }

    pub fn word_index(&self) -> usize {
        self.word_index
    }

    pub fn is_speaking(&self) -> bool {
        self.gate.is_speaking()
    }

    /// Seconds left in the pause being waited out.
    pub fn pause_remaining(&self) -> f64 {
        self.pause_remaining
    }

    /// Reset to the beginning of the script (e.g., on recording Restart).
    pub fn reset(&mut self) {
        self.word_index = 0;
        self.frac = 0.0;
        self.gate.reset();
        self.was_speaking = false;
        self.pause_cursor = 0;
        self.pause_remaining = 0.0;
        self.enter_pauses();
    }

    /// Manually move the reading indicator backward or forward by `delta` words.
    pub fn step_word(&mut self, delta: isize) {
        if self.script.is_empty() {
            return;
        }
        let max = self.script.len() - 1;
        let next = (self.word_index as isize + delta).clamp(0, max as isize) as usize;
        self.jump_to_word(next);
    }

    /// Jump directly to a word index.
    pub fn jump_to_word(&mut self, idx: usize) {
        if self.script.is_empty() {
            return;
        }
        self.word_index = idx.min(self.script.len() - 1);
        self.frac = 0.0;
        self.skip_pauses();
    }

    /// Pass the markup at or before the current word. Returns the seconds
    /// its pauses would hold the reader.
    fn pass_marks(&mut self) -> f64 {
        let marks = self.script.marks();
        let mut cursor = self.pause_cursor;
        let mut secs = 0.0;
        while let Some(m) = marks.get(cursor) {
            if m.word > self.word_index {
                break;
            }
            secs += m.kind.pause_secs();
            cursor += 1;
        }
        self.pause_cursor = cursor;
        secs
    }

    /// Pass the pauses at or before the current word without waiting.
    fn skip_pauses(&mut self) {
        self.pass_marks();
        self.pause_remaining = 0.0;
    }

    /// Wait out the pauses that lead up to the current word.
    fn enter_pauses(&mut self) {
        self.pause_remaining = self.pass_marks();
    }

    /// Advance the tracker based on elapsed time `dt` and live microphone `rms`.
    /// When `recording_paused` is true, reading stays paused.
    /// Returns `true` if the active word index changed.
    pub fn update(&mut self, dt: f64, rms: f32, recording_paused: bool) -> bool {
        let dt = dt.clamp(0.0, 0.25);
        let speaking = self.gate.update(rms, dt);
        let starts_again = speaking && !self.was_speaking;
        self.was_speaking = speaking;
        if recording_paused || !self.auto_scroll || self.script.is_empty() {
            return false;
        }
        if self.pause_remaining > 0.0 {
            // The pause runs out with time, or ends as soon as the reader
            // speaks again after a silence.
            self.pause_remaining = if starts_again { 0.0 } else { (self.pause_remaining - dt).max(0.0) };
            return false;
        }
        if !speaking {
            return false;
        }
        let max = self.script.len() - 1;
        if self.word_index >= max {
            return false;
        }

        // Slightly weight longer words so the indicator lingers naturally on them.
        let word_len = self.script.words[self.word_index].norm.chars().count() as f64;
        let weight = (word_len / 5.0).clamp(0.65, 1.85);
        let words_per_sec = self.wpm / 60.0 * self.script.words[self.word_index].pace.rate();
        self.frac += (words_per_sec / weight) * dt;

        let before = self.word_index;
        while self.frac >= 1.0 && self.word_index < max {
            self.frac -= 1.0;
            self.word_index += 1;
        }
        if self.word_index != before {
            self.enter_pauses();
            return true;
        }
        false
    }

    /// Align the reading indicator against freshly recognized spoken words.
    ///
    /// Searches a bounded lookahead window around `word_index` (and a tiny
    /// lookback in case the speaker repeated a phrase) so a noisy recognition
    /// chunk never jumps to the end of the script.
    /// Returns `true` if the indicator moved.
    pub fn apply_spoken_words(&mut self, spoken: &str) -> bool {
        if self.script.is_empty() {
            return false;
        }
        let tokens: Vec<String> = spoken
            .split_whitespace()
            .map(normalize_token)
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.is_empty() {
            return false;
        }

        let start = self.word_index.saturating_sub(2);
        let end = (self.word_index + 16).min(self.script.len());
        let mut cursor = self.word_index;
        let mut matched_any = false;

        for tok in &tokens {
            let mut best: Option<(usize, f32)> = None;
            for i in start..end {
                let candidate = &self.script.words[i].norm;
                let sim = token_similarity(tok, candidate);
                if sim < 0.72 {
                    continue;
                }
                // Favor candidates right at or just ahead of the current cursor.
                let dist = if i >= cursor {
                    (i - cursor) as f32
                } else {
                    (cursor - i) as f32 * 1.5
                };
                let score = sim - dist * 0.04;
                if best.is_none_or(|(_, bs)| score > bs) {
                    best = Some((i, score));
                }
            }
            if let Some((idx, _)) = best {
                cursor = idx;
                matched_any = true;
            }
        }

        if matched_any && cursor != self.word_index {
            self.word_index = cursor;
            self.frac = 0.0;
            return true;
        }
        false
    }

    /// How much of the script is left: its remaining words, the pauses not
    /// yet passed and the pause being waited out.
    pub fn remaining_secs(&self) -> f64 {
        self.script.reading_secs(self.word_index, self.wpm)
            + self.script.pause_secs(self.pause_cursor)
            + self.pause_remaining
    }

    pub fn snapshot(&self) -> TrackerSnapshot {
        let total = self.script.len();
        let progress = if total <= 1 {
            if total == 0 { 0.0 } else { 1.0 }
        } else {
            self.word_index as f64 / (total - 1) as f64
        };
        TrackerSnapshot {
            word_index: self.word_index,
            total_words: total,
            speaking: self.gate.is_speaking(),
            auto_scroll: self.auto_scroll,
            level: self.gate.level(),
            progress,
            remaining_secs: self.remaining_secs(),
            pause_remaining: self.pause_remaining,
        }
    }
}

/// Normalized similarity in `0.0..=1.0` between two lowercase alphanumeric tokens.
fn token_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    // Common prefix boost for mild inflection/STT truncation.
    let (shorter, longer) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if shorter.len() >= 4 && longer.starts_with(shorter) {
        return (shorter.len() as f32 / longer.len() as f32).max(0.8);
    }
    let d = edit_distance(a, b);
    let max_len = a.chars().count().max(b.chars().count());
    1.0 - (d as f32 / max_len as f32)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// Compute target vertical scroll offset so the active line sits roughly
/// `focus_ratio` (e.g. `0.35`, near the webcam eye-line) down the viewport.
pub fn target_scroll_y(
    active_line_y: f64,
    line_height: f64,
    viewport_height: f64,
    content_height: f64,
    focus_ratio: f64,
) -> f64 {
    let max_scroll = (content_height - viewport_height).max(0.0);
    let desired = active_line_y - (viewport_height * focus_ratio - line_height * 0.5);
    desired.clamp(0.0, max_scroll)
}

/// Format seconds as `M:SS` for the teleprompter read-time estimate.
pub fn format_duration(secs: f64) -> String {
    let s = secs.round().max(0.0) as u64;
    let m = s / 60;
    let r = s % 60;
    if m > 0 {
        format!("{m}m {r:02}s")
    } else {
        format!("{r}s")
    }
}

#[cfg(test)]
mod tests;
