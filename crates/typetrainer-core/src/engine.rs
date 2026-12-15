//! Practice engine: keystroke tracking and WPM/accuracy math.
//!
//! Pure logic only — see the crate docs for the purity contract.

use std::time::Instant;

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
    /// re-appends). Position `i` belongs to text char `i`.
    input: String,
    /// Index of the next expected character; also the cursor position.
    pos: usize,
    correct_keys: usize,
    incorrect_keys: usize,
    started_at: Option<Instant>,
    finished_at: Option<Instant>,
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
    pub fn on_char(&mut self, c: char) {
        if self.is_finished() || self.pos >= self.chars.len() {
            return;
        }
        self.resume();
        self.started_at.get_or_insert_with(Instant::now);
        let outcome = if c == self.chars[self.pos] {
            self.correct_keys += 1;
            Typed::Correct
        } else {
            self.incorrect_keys += 1;
            Typed::Wrong
        };
        self.typed[self.pos] = Some(outcome);
        self.input.push(c);
        self.pos += 1;
        if self.pos == self.chars.len() {
            self.finished_at = Some(Instant::now());
        }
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

    /// Exactly what the user hit so far, in order: position `i` is the
    /// keystroke for text char `i` (backspace pops it, the retry re-appends).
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
