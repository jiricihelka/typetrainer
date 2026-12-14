//! Practice engine: keystroke tracking and WPM/accuracy math.
//!
//! Pure logic only — see the crate docs for the purity contract.

use std::time::Instant;

/// One typing run over a fixed text: cursor, keystroke ledger and rates.
pub struct Session<'a> {
    text: &'a str,
    chars: Vec<char>,
    /// Index of the next expected character; also the cursor position.
    pos: usize,
    correct_keys: usize,
    incorrect_keys: usize,
    started_at: Option<Instant>,
    finished_at: Option<Instant>,
}

impl<'a> Session<'a> {
    /// A fresh session over `text`.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            chars: text.chars().collect(),
            pos: 0,
            correct_keys: 0,
            incorrect_keys: 0,
            started_at: None,
            finished_at: None,
        }
    }

    /// Reset the session to its initial state (same text).
    pub fn restart(&mut self) {
        *self = Self::new(self.text);
    }

    /// The text being practiced.
    #[must_use]
    pub fn text(&self) -> &str {
        self.text
    }

    /// Index of the next expected character (cursor position).
    #[must_use]
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Whether the whole text has been typed.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }

    /// Register a printed-character keystroke at the cursor: count it as
    /// correct or incorrect, advance the cursor, and finish at the end.
    /// Keys after the end of the text are ignored.
    pub fn on_char(&mut self, c: char) {
        if self.is_finished() || self.pos >= self.chars.len() {
            return;
        }
        self.started_at.get_or_insert_with(Instant::now);
        if c == self.chars[self.pos] {
            self.correct_keys += 1;
        } else {
            self.incorrect_keys += 1;
        }
        self.pos += 1;
        if self.pos == self.chars.len() {
            self.finished_at = Some(Instant::now());
        }
    }

    /// Move the cursor back for a retry. Keystroke totals are *not* rewound:
    /// the next attempt is counted again, so accuracy reflects all keys hit.
    pub fn on_backspace(&mut self) {
        if !self.is_finished() {
            self.pos = self.pos.saturating_sub(1);
        }
    }

    /// Seconds between the first keystroke and now (or finish). Zero before
    /// the session starts.
    #[must_use]
    pub fn elapsed_secs(&self) -> f64 {
        match self.started_at {
            Some(start) => {
                let end = self.finished_at.unwrap_or_else(Instant::now);
                end.duration_since(start).as_secs_f64()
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

    /// Classic net-WPM over the typed prefix: 5 correct chars = 1 word.
    #[must_use]
    pub fn wpm(&self) -> f64 {
        wpm_at(self.pos, self.elapsed_secs())
    }

    /// Final score once finished (0 while typing).
    #[must_use]
    pub fn final_wpm(&self) -> f64 {
        match self.finished_at {
            Some(end) => {
                let secs = end
                    .duration_since(self.started_at.unwrap_or(end))
                    .as_secs_f64();
                wpm_at(self.chars.len(), secs)
            }
            None => 0.0,
        }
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
