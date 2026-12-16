//! Practice engine: keystroke tracking and WPM/accuracy math.
//!
//! Pure logic only — see the crate docs for the purity contract.

use std::time::Instant;

/// One recorded keystroke of the ledger: when in the run (`at_secs`,
/// pauses excluded), which text index it faced (`pos`, the index of the
/// *expected* char) and the outcome. `typed` is stored only on a miss —
/// a correct keystroke pressed the expected char by definition. Backspaces
/// are not logged; they carry no target situation. Positions are always
/// whole-text indices, so the log survives backspaces and (later) slices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyStamp {
    /// Seconds since the first keystroke, pauses excluded.
    pub at_secs: f64,
    /// Index of the expected char this keystroke faced.
    pub pos: usize,
    /// Whether the expected char was hit.
    pub correct: bool,
    /// What was pressed — `Some` only on a miss.
    pub typed: Option<char>,
}

impl KeyStamp {
    /// A keystroke that hit its expected char.
    #[must_use]
    pub const fn hit(at_secs: f64, pos: usize) -> Self {
        Self {
            at_secs,
            pos,
            correct: true,
            typed: None,
        }
    }

    /// A keystroke that missed; `typed` is what was actually pressed.
    #[must_use]
    pub const fn miss(at_secs: f64, pos: usize, typed: char) -> Self {
        Self {
            at_secs,
            pos,
            correct: false,
            typed: Some(typed),
        }
    }
}

/// Outcome of the keystroke registered at one character position; drives
/// the green/red per-character coloring in the practice view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// The expected character was hit.
    Correct,
    /// Some other character was hit; the cursor still advanced.
    Wrong,
}

/// One typing run over a fixed text: cursor, keystroke ledger and rates.
pub struct Session {
    text: String,
    chars: Vec<char>,
    /// Per-position outcome of the most recent keystroke there (`None` =
    /// not typed yet; backspace clears the entry for the retry).
    typed: Vec<Option<Typed>>,
    /// Exactly what the user hit, in order (backspace pops it; the retry
    /// re-appends). A gap keystroke stands for a whole whitespace run, so
    /// input and text indices line up only within the current word.
    input: String,
    /// Index of the next expected character; also the cursor position.
    pos: usize,
    correct_keys: usize,
    incorrect_keys: usize,
    started_at: Option<Instant>,
    finished_at: Option<Instant>,
    /// Word char ranges (`start..end` into `chars`), computed at load,
    /// backing the misspelled-word report.
    words: Vec<(usize, usize)>,
    /// Per-word "at least one keystroke here ever missed" flags, parallel
    /// to `words`. History, not final state: a word fixed with backspace
    /// and sealed perfectly is still on the list.
    word_missed: Vec<bool>,
    /// Keystroke timeline for the speed graph and the stats history.
    keylog: Vec<KeyStamp>,
    /// Set while the clock is paused (config screen); the instant it stopped.
    paused_at: Option<Instant>,
    /// Total paused time before the current pause (if any).
    paused: std::time::Duration,
}

impl Session {
    /// A fresh session over `text`.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let chars: Vec<char> = text.chars().collect();
        let typed = vec![None; chars.len()];
        let words = word_ranges(&chars);
        let word_missed = vec![false; words.len()];
        Self {
            typed,
            input: String::new(),
            chars,
            text,
            pos: 0,
            correct_keys: 0,
            incorrect_keys: 0,
            started_at: None,
            finished_at: None,
            words,
            word_missed,
            keylog: Vec::new(),
            paused_at: None,
            paused: std::time::Duration::ZERO,
        }
    }

    /// Reset the session to its initial state (same text).
    pub fn restart(&mut self) {
        *self = Self::new(self.text.clone());
    }

    /// The text being practiced.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Index of the next expected character (cursor position).
    #[must_use]
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The character the next keystroke should match (`None` past the end).
    #[must_use]
    pub fn current(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// Outcome of the most recent keystroke at `index` (`None` if that
    /// position has not been typed — or was backspaced over for a retry).
    #[must_use]
    pub fn typed_at(&self, index: usize) -> Option<Typed> {
        self.typed.get(index).copied().flatten()
    }

    /// Share of the text the cursor has passed (0..=1).
    #[must_use]
    pub fn progress(&self) -> f64 {
        if self.chars.is_empty() {
            0.0
        } else {
            self.pos as f64 / self.chars.len() as f64
        }
    }

    /// Whether the first keystroke has happened (clocks run from it).
    #[must_use]
    pub fn started(&self) -> bool {
        self.started_at.is_some()
    }

    /// Whether the run is over (text done or externally finished).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }

    /// Finished without typing every character — a time trial whose clock
    /// ran out (or an early `finish_now`).
    #[must_use]
    pub fn is_early_finish(&self) -> bool {
        self.is_finished() && self.pos < self.chars.len()
    }

    /// End the run now, e.g. when a time-trial clock expires. Keys are not
    /// accepted afterwards. A no-op before the first keystroke or after a
    /// finish, so an idle trial never "runs down".
    pub fn finish_now(&mut self) {
        if self.started_at.is_some() && self.finished_at.is_none() {
            let now = Instant::now();
            if let Some(at) = self.paused_at.take() {
                self.paused += now.duration_since(at);
            }
            self.finished_at = Some(now);
        }
    }

    /// Freeze the clock (leaving to the config screen). A no-op before the
    /// first keystroke, after a finish, or when already paused.
    pub fn pause(&mut self) {
        if self.started_at.is_some() && !self.is_finished() && self.paused_at.is_none() {
            self.paused_at = Some(Instant::now());
        }
    }

    /// Resume a paused clock. A no-op when not paused. The practice view
    /// triggers this implicitly on the first keystroke (`on_char`).
    pub fn resume(&mut self) {
        if let Some(at) = self.paused_at.take() {
            self.paused += at.elapsed();
        }
    }

    /// Whether the clock is currently frozen.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    /// Wall time held back by pauses, including an in-progress one.
    fn paused_secs(&self) -> f64 {
        let mut paused = self.paused;
        if let Some(at) = self.paused_at {
            paused += at.elapsed();
        }
        paused.as_secs_f64()
    }

    /// Register a printed-character keystroke at the cursor: count it as
    /// correct or incorrect, advance the cursor, and finish at the end.
    /// The first keystroke also unpauses the clock (the delayed resume
    /// after a visit to the config screen). Keys after the text end are
    /// ignored.
    ///
    /// A word only ends when it is **100% correct**: while the current
    /// word holds any wrong keystroke, *nothing* is accepted at its
    /// trailing whitespace — backspace is the way out. At the boundary a
    /// whitespace keystroke is the only key that counts at all, and one
    /// space writes the whole whitespace run (paragraph gaps included);
    /// it counts as a single correct keystroke.
    pub fn on_char(&mut self, c: char) {
        if self.is_finished() || self.pos >= self.chars.len() {
            return;
        }
        if self.chars[self.pos].is_whitespace() {
            if !c.is_whitespace() || !self.current_word_is_correct() {
                return;
            }
            self.type_whitespace(c);
            return;
        }
        self.resume();
        self.started_at.get_or_insert_with(Instant::now);
        let outcome = if c == self.chars[self.pos] {
            self.correct_keys += 1;
            Typed::Correct
        } else {
            self.incorrect_keys += 1;
            self.mark_missed(self.pos);
            Typed::Wrong
        };
        self.typed[self.pos] = Some(outcome);
        self.keylog.push(if outcome == Typed::Correct {
            KeyStamp::hit(self.elapsed_secs(), self.pos)
        } else {
            KeyStamp::miss(self.elapsed_secs(), self.pos, c)
        });
        self.input.push(c);
        self.pos += 1;
        if self.pos == self.chars.len() {
            self.finished_at = Some(Instant::now());
        }
    }

    /// Seal the current word with a whitespace keystroke and consume the
    /// whole run of whitespace chars: the keystroke itself is one correct
    /// key, the remaining gap chars are marked correct without counting
    /// as keystrokes.
    fn type_whitespace(&mut self, c: char) {
        self.resume();
        self.started_at.get_or_insert_with(Instant::now);
        self.correct_keys += 1;
        self.keylog
            .push(KeyStamp::hit(self.elapsed_secs(), self.pos));
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.typed[self.pos] = Some(Typed::Correct);
            self.pos += 1;
        }
        self.input.push(c);
        if self.pos == self.chars.len() {
            self.finished_at = Some(Instant::now());
        }
    }

    /// Whether every keystroke of the **current word** — the input after
    /// the last whitespace — hit its target. A fresh word (or a word-less
    /// spot, e.g. right after a gap) counts as correct, so consecutive
    /// gaps seal freely.
    fn current_word_is_correct(&self) -> bool {
        let input: Vec<char> = self.input.chars().collect();
        let after = input
            .iter()
            .rposition(|c| c.is_whitespace())
            .map_or(0, |i| i + 1);
        let word_len = input.len() - after;
        (self.pos - word_len..self.pos).all(|i| self.typed[i] == Some(Typed::Correct))
    }

    /// Flag the word covering `pos` as misspelled (any keystroke there
    /// that ever missed, even if later fixed with backspace).
    fn mark_missed(&mut self, pos: usize) {
        let hit = self
            .words
            .binary_search_by(|&(start, end)| {
                if end <= pos {
                    std::cmp::Ordering::Less
                } else if start > pos {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .ok();
        if let Some(i) = hit {
            self.word_missed[i] = true;
        }
    }

    /// The words (in text order) with at least one missed keystroke at any
    /// point of the run — the end-screen miss list. A word sealed after a
    /// backspace fix still appears.
    #[must_use]
    pub fn misspelled_words(&self) -> Vec<String> {
        self.words
            .iter()
            .zip(&self.word_missed)
            .filter(|&(_, &missed)| missed)
            .map(|(&(start, end), _)| self.chars[start..end].iter().copied().collect())
            .collect()
    }

    /// The full keystroke log, in order — the stats history's raw record.
    #[must_use]
    pub fn keylog(&self) -> &[KeyStamp] {
        &self.keylog
    }

    /// Sliding-average WPM samples over the run (see [`sliding_wpm`]),
    /// read at the current clock — the end-screen speed graph feeds on
    /// this with a 5 s window.
    #[must_use]
    pub fn speed_series(&self, window: f64, step: f64) -> Vec<f64> {
        sliding_wpm(&self.keylog, window, step, self.elapsed_secs())
    }

    /// Move the cursor back for a retry. Keystroke totals are *not* rewound:
    /// the next attempt is counted again, so accuracy reflects all keys hit.
    /// The retried position's per-char marker clears until it is typed
    /// again. Undo stops at the start of the **current word**: a completed
    /// word (the space or newline that sealed it) can no longer be erased.
    pub fn on_backspace(&mut self) {
        if self.is_finished() || self.pos == 0 {
            return;
        }
        if self.chars[self.pos - 1].is_whitespace() {
            return;
        }
        self.pos -= 1;
        if let Some(slot) = self.typed.get_mut(self.pos) {
            *slot = None;
        }
        self.input.pop();
    }

    /// Exactly what the user hit so far, in order (backspace pops it, the
    /// retry re-appends). One gap keystroke covers a whole whitespace run,
    /// so input and text indices align only within the current word.
    #[must_use]
    pub fn typed_text(&self) -> &str {
        &self.input
    }

    /// Seconds between the first keystroke and now (or finish). Zero before
    /// the session starts.
    #[must_use]
    pub fn elapsed_secs(&self) -> f64 {
        match self.started_at {
            Some(start) => {
                let end = self.finished_at.unwrap_or_else(Instant::now);
                let wall = end.duration_since(start).as_secs_f64();
                (wall - self.paused_secs()).max(0.0)
            }
            None => 0.0,
        }
    }

    /// Share of all keystrokes that hit the expected character (1.0 before
    /// any input).
    #[must_use]
    pub fn accuracy(&self) -> f64 {
        let total = self.correct_keys + self.incorrect_keys;
        if total == 0 {
            1.0
        } else {
            self.correct_keys as f64 / total as f64
        }
    }

    /// Net WPM: correct keystrokes only, 5 chars = 1 word.
    #[must_use]
    pub fn wpm(&self) -> f64 {
        wpm_at(self.correct_keys, self.elapsed_secs())
    }

    /// Raw WPM: every keystroke that moved the cursor, correctness ignored.
    #[must_use]
    pub fn raw_wpm(&self) -> f64 {
        wpm_at(self.pos, self.elapsed_secs())
    }

    /// Final score once finished (0 while typing). Identical to
    /// [`Session::wpm`] frozen at the finish instant.
    #[must_use]
    pub fn final_wpm(&self) -> f64 {
        if self.is_finished() { self.wpm() } else { 0.0 }
    }
}

/// Char ranges (`start..end` into a `Vec<char>` of the text) of every
/// non-whitespace run, in order.
fn word_ranges(chars: &[char]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                ranges.push((s, i));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        ranges.push((s, chars.len()));
    }
    ranges
}

/// Pure sliding-average WPM: for each bucket `t = step, 2·step, …` up to
/// `until` (or a single bucket at `until` when none fit), the WPM of the
/// correct events in the trailing window `[max(0, t - window), t]`.
///
/// ```
/// # use typetrainer_core::engine::{KeyStamp, sliding_wpm};
/// let keys = [
///     KeyStamp::hit(0.0, 0),
///     KeyStamp::hit(0.1, 1),
///     KeyStamp::hit(0.2, 2),
///     KeyStamp::hit(1.0, 3),
///     KeyStamp::hit(1.1, 4),
/// ];
/// // 3 correct keys by t=0.5, then 4 by t=1.0; `until` cuts off before 1.5.
/// let series = sliding_wpm(&keys, 1.0, 0.5, 1.2);
/// assert_eq!(series.len(), 2);
/// assert!((series[0] - 72.0).abs() < 0.01);
/// assert!((series[1] - 48.0).abs() < 0.01);
/// // A run shorter than one bucket still yields a single sample.
/// let one = sliding_wpm(&[KeyStamp::hit(0.05, 0)], 5.0, 0.2, 0.1);
/// assert_eq!(one.len(), 1);
/// assert!((one[0] - 120.0).abs() < 0.01);
/// ```
#[must_use]
pub fn sliding_wpm(keys: &[KeyStamp], window: f64, step: f64, until: f64) -> Vec<f64> {
    if until <= 0.0 || step <= 0.0 || window <= 0.0 {
        return Vec::new();
    }
    let mut times = Vec::new();
    let mut t = step;
    while t <= until {
        times.push(t);
        t += step;
    }
    if times.is_empty() {
        times.push(until);
    }
    times
        .into_iter()
        .map(|t| {
            let low = (t - window).max(0.0);
            let correct = keys
                .iter()
                .filter(|key| key.correct && key.at_secs >= low && key.at_secs <= t)
                .count();
            wpm_at(correct, t.min(window))
        })
        .collect()
}

/// Pure WPM math: `correct_chars` typed in `secs`, 5 chars per word.
///
/// ```
/// # use typetrainer_core::engine::wpm_at;
/// assert_eq!(wpm_at(50, 60.0), 10.0); // 10 words in one minute
/// assert_eq!(wpm_at(50, 0.0), 0.0); // never divide by zero time
/// ```
#[must_use]
pub fn wpm_at(correct_chars: usize, secs: f64) -> f64 {
    if secs <= 0.0 {
        0.0
    } else {
        (correct_chars as f64 / 5.0) / (secs / 60.0)
    }
}

#[cfg(test)]
mod tests;
