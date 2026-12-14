//! Practice engine: keystroke tracking and WPM/accuracy math.
//!
//! Pure logic only — no terminal I/O and no wall-clock reads inside the
//! math, so every rate calculation is unit-testable (callers supply
//! `elapsed_secs`).

use std::time::Instant;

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

    pub fn restart(&mut self) {
        *self = Self::new(self.text);
    }

    pub fn text(&self) -> &str {
        self.text
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }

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
    pub fn elapsed_secs(&self) -> f64 {
        match self.started_at {
            Some(start) => {
                let end = self.finished_at.unwrap_or_else(Instant::now);
                end.duration_since(start).as_secs_f64()
            }
            None => 0.0,
        }
    }

    pub fn accuracy(&self) -> f64 {
        let total = self.correct_keys + self.incorrect_keys;
        if total == 0 {
            1.0
        } else {
            self.correct_keys as f64 / total as f64
        }
    }

    /// Classic net-WPM over the *typed prefix*: 5 correct chars = 1 word.
    pub fn wpm(&self) -> f64 {
        wpm_at(self.pos, self.elapsed_secs())
    }

    /// Final score once finished (0 while typing).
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
pub fn wpm_at(correct_chars: usize, secs: f64) -> f64 {
    if secs <= 0.0 {
        0.0
    } else {
        (correct_chars as f64 / 5.0) / (secs / 60.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wpm_math() {
        assert!((wpm_at(50, 60.0) - 10.0).abs() < f64::EPSILON);
        assert!((wpm_at(25, 30.0) - 10.0).abs() < f64::EPSILON);
        assert!((wpm_at(0, 0.0)).abs() < f64::EPSILON);
    }

    #[test]
    fn counts_correct_and_incorrect_keystrokes() {
        let mut s = Session::new("ab");
        s.on_char('a');
        s.on_char('x'); // wrong hit, still advances
        assert!((s.accuracy() - 0.5).abs() < f64::EPSILON);
        assert_eq!(s.pos(), 2);
        assert!(s.is_finished());
    }

    #[test]
    fn no_input_means_perfect_accuracy_and_zero_wpm() {
        let s = Session::new("abc");
        assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
        assert!((s.wpm()).abs() < f64::EPSILON);
        assert!(!s.is_finished());
    }

    #[test]
    fn backspace_rewinds_cursor_without_rewinding_stats() {
        let mut s = Session::new("abc");
        s.on_char('a');
        s.on_char('z');
        s.on_backspace();
        assert_eq!(s.pos(), 1);
        assert!((s.accuracy() - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn typing_past_the_end_is_ignored() {
        let mut s = Session::new("a");
        s.on_char('a');
        s.on_char('b');
        assert_eq!(s.pos(), 1);
        assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn restart_resets_everything() {
        let mut s = Session::new("ab");
        s.on_char('x');
        s.restart();
        assert_eq!(s.pos(), 0);
        assert!((s.accuracy() - 1.0).abs() < f64::EPSILON);
        assert!(!s.is_finished());
    }
}
