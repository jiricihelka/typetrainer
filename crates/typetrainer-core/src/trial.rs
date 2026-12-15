//! Trial model: how a corpus entry becomes one practice run.

use crate::corpus::TextEntry;

/// How a trial ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialMode {
    /// Type the whole text; ends on the last character.
    Whole,
    /// Type against a clock that starts on the first keystroke.
    TimeTrial {
        /// Seconds on the clock.
        secs: u16,
    },
}

impl TrialMode {
    /// Short label for the status bar, e.g. `time 60s`.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Whole => "whole text".to_owned(),
            Self::TimeTrial { secs } => format!("time {secs}s"),
        }
    }

    /// The next mode in the picker cycle: whole → 30s → 60s → 120s → whole.
    #[must_use]
    pub fn next(&self) -> Self {
        match self {
            Self::Whole => Self::TimeTrial { secs: 30 },
            Self::TimeTrial { secs: 30 } => Self::TimeTrial { secs: 60 },
            Self::TimeTrial { secs: 60 } => Self::TimeTrial { secs: 120 },
            Self::TimeTrial { .. } => Self::Whole,
        }
    }
}

/// One prepared run: which text to type and when it ends.
#[derive(Debug, Clone)]
pub struct Trial {
    /// Id of the corpus entry this trial came from; future statistics
    /// attribute to it.
    pub text_id: String,
    /// Display title of the corpus entry.
    pub title: String,
    /// The exact text to type (already windowed when applicable).
    pub text: String,
    /// How the trial ends.
    pub mode: TrialMode,
}

/// Build the run for `entry` under `mode`.
///
/// [`TrialMode::Whole`] takes the entire text — meant for the short corpus
/// entries. [`TrialMode::TimeTrial`] windows longer texts with
/// [`paragraph_window`] so the clock, not the text length, is the limit.
#[must_use]
pub fn build(entry: &TextEntry, mode: TrialMode, window_words: usize) -> Trial {
    let text = match mode {
        TrialMode::Whole => entry.text.clone(),
        TrialMode::TimeTrial { .. } => paragraph_window(&entry.text, window_words),
    };
    Trial {
        text_id: entry.meta.id.clone(),
        title: entry.meta.title.clone(),
        text,
        mode,
    }
}

/// Cut `text` down to about `target_words`, ending only at a paragraph
/// boundary (a blank line), so a trial never stops mid-paragraph.
///
/// Texts at or under the target are returned unchanged; so is text without
/// any blank line (one big paragraph — e.g. a code file with no blank
/// lines), because cutting inside it would break the rule.
///
/// ```
/// # use typetrainer_core::trial::paragraph_window;
/// let text = "one two\n\nthree four\n\nfive six";
/// assert_eq!(paragraph_window(text, 3), "one two\n\nthree four");
/// ```
#[must_use]
pub fn paragraph_window(text: &str, target_words: usize) -> String {
    let mut out = String::new();
    let mut words = 0;
    for paragraph in text.split("\n\n") {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(paragraph);
        words += paragraph.split_whitespace().count();
        if words >= target_words {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests;
