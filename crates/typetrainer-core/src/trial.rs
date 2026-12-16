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
    /// Char offset of `text` inside the full corpus text. Keystroke
    /// positions are recorded against the FULL text through this offset,
    /// so one attribution walk sees every slice of a text alike.
    pub start: usize,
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
        start: 0,
        text,
        mode,
    }
}

/// A candidate slice: the char range `start..start+len` inside a text.
/// Slices are the recommender's candidate unit (plan `practice-stats`,
/// round 5) and always run paragraph-edge to paragraph-edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice {
    /// First char of the slice.
    pub start: usize,
    /// Length in chars.
    pub len: usize,
}

impl Slice {
    /// The slice's content: chars `start..start+len` of `text`.
    #[must_use]
    pub fn cut(&self, text: &str) -> String {
        text.chars().skip(self.start).take(self.len).collect()
    }
}

/// Paragraph char ranges `(start, len)` of `text`: runs separated by
/// blank lines (`\n\n`), empty runs skipped. The separators themselves
/// belong to no paragraph — a slice spanning paragraphs `i..=j` covers
/// `spans[i].0 .. spans[j].0 + spans[j].1` and thus types over them.
///
/// ```
/// # use typetrainer_core::trial::paragraph_ranges;
/// assert_eq!(paragraph_ranges("ab\n\ncd"), vec![(0, 2), (4, 2)]);
/// assert_eq!(paragraph_ranges("solo"), vec![(0, 4)]);
/// ```
#[must_use]
pub fn paragraph_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0_usize;
    for part in text.split("\n\n") {
        let len = part.chars().count();
        if len > 0 {
            spans.push((start, len));
        }
        start += len + 2; // the removed "\n\n" separator
    }
    spans
}

/// Number of trailing whitespace chars of `chars` (slice ends never stop
/// mid-blank-line-run).
fn trailing_ws(chars: &[char]) -> usize {
    chars.iter().rev().take_while(|c| c.is_whitespace()).count()
}

/// Paragraph-aligned candidate slices for `mode` (plan `practice-stats`):
/// whole mode yields the single whole-text slice; time trials yield every
/// contiguous paragraph run whose char length fits `band_chars` (a
/// single oversized paragraph is kept rather than cut mid-paragraph).
/// Overlapping runs are all present — scoring deduplicates by metric.
///
/// ```
/// # use typetrainer_core::trial::{TrialMode, slice_candidates};
/// let text = "one\n\ntwo\n\nthree";
/// let whole = slice_candidates(text, TrialMode::Whole, 0);
/// assert_eq!(whole.len(), 1);
/// // paragraphs at chars 0, 5, 10; runs of 1..=3 paragraphs:
/// let band = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 99);
/// assert!(band.iter().any(|s| s.start == 0 && s.len == 3)); // "one"
/// assert!(band.iter().any(|s| s.start == 0 && s.len == 8)); // "one\n\ntwo"
/// // the band cuts two-paragraph runs that overshoot it:
/// let tight = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 6);
/// assert!(tight.iter().all(|s| s.len == 3 || s.len == 5));
/// ```
#[must_use]
pub fn slice_candidates(text: &str, mode: TrialMode, band_chars: usize) -> Vec<Slice> {
    let chars: Vec<char> = text.chars().collect();
    let spans = paragraph_ranges(text);
    if spans.is_empty() {
        return Vec::new();
    }
    match mode {
        TrialMode::Whole => vec![Slice {
            start: spans[0].0,
            len: chars.len().saturating_sub(spans[0].0),
        }],
        TrialMode::TimeTrial { .. } => {
            let mut out = Vec::new();
            for (i, &(ps, _)) in spans.iter().enumerate() {
                for (rel, &(pe, pl)) in spans[i..].iter().enumerate() {
                    let run = ps..pe + pl;
                    if run.len() > band_chars && rel > 0 {
                        break; // longer runs only grow; single oversized stays
                    }
                    out.push(Slice {
                        start: ps,
                        len: run.len() - trailing_ws(&chars[run]),
                    });
                }
            }
            out
        }
    }
}

/// Build the run over one candidate `slice` of `entry` under `mode`.
#[must_use]
pub fn build_slice(entry: &TextEntry, mode: TrialMode, slice: Slice) -> Trial {
    Trial {
        text_id: entry.meta.id.clone(),
        title: entry.meta.title.clone(),
        text: slice.cut(&entry.text),
        start: slice.start,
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
