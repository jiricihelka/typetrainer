//! Keystroke context records and the attribution walk.
//!
//! Two records describe every logged keystroke. [`TrialContext`] knows
//! everything, including run-time measurements; [`StaticContext`] is the
//! pure-text part — exactly the split that keeps contexts computable for
//! *candidate* texts that were never typed. Everything is reconstructible
//! from `(text, keys)` alone: typed chars from the failure entries,
//! `since_error` recounted from the log, `latency` as the delta of
//! consecutive timestamps (zero storage cost), word/index from the text.

use crate::history::KeyRecord;

/// Everything known about one keystroke, including run-time state.
///
/// `ok` is not stored: a keystroke missed exactly when what was pressed
/// differs from what was expected ([`TrialContext::ok`]).
#[derive(Debug, Clone, PartialEq)]
pub struct TrialContext {
    /// The char to type (expected at `index`).
    pub target: char,
    /// The char actually pressed (`== target` when hit).
    pub typed: char,
    /// The two chars before the target (`before[1]` is the immediate
    /// predecessor; `None` = outside the text).
    pub before: [Option<char>; 2],
    /// The one char after the target (`None` = end of text).
    pub after: Option<char>,
    /// Keystrokes since the last failed keystroke in this trial: 0 means
    /// the previous keystroke failed, [`u8::MAX`] means none failed yet.
    /// Saturates at 254 so 255 stays the "none" sentinel.
    pub since_error: u8,
    /// Seconds since the previous logged keystroke; `None` at trial start
    /// (so a trial's first key is never a speed event).
    pub latency: Option<f64>,
    /// Seconds into the trial (the key record's `at` — event times are
    /// derived as `attempt.start_time() + at`).
    pub at: f64,
    /// The full word in the text containing `index` (empty inside a
    /// whitespace run).
    pub word: String,
    /// 0-based position of `target` inside `word` (`None` when the
    /// position is whitespace — matching the empty `word`). With `word`
    /// this gives word-length focus: first/last letter, position from
    /// either end, and the word's char count as the horizon.
    pub index_in_word: Option<usize>,
    /// Char index in the whole text.
    pub index: usize,
}

impl TrialContext {
    /// Whether the keystroke hit its expected char.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.typed == self.target
    }

    /// The pure-text part (identify's input).
    #[must_use]
    pub fn static_ctx(&self) -> StaticContext<'_> {
        StaticContext {
            target: self.target,
            before: self.before,
            after: self.after,
            word: &self.word,
            index_in_word: self.index_in_word,
            index: self.index,
        }
    }
}

/// The pure-text part of a context: `TrialContext` minus the run-time
/// measurements (`typed`, `since_error`, `latency`) — computable for any
/// text, typed or not. Borrows its word from the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticContext<'a> {
    /// The char to type.
    pub target: char,
    /// The two preceding chars (`None` = outside the text).
    pub before: [Option<char>; 2],
    /// The following char (`None` = end of text).
    pub after: Option<char>,
    /// The full word containing `index`, borrowed from the text (empty
    /// when the position is whitespace).
    pub word: &'a str,
    /// 0-based position of `target` inside `word` (`None` when the
    /// position is whitespace — matching the empty `word`). Word-length
    /// aware reductions get first/last-letter and from-end positions as
    /// arithmetic over this and `word.chars().count()`.
    pub index_in_word: Option<usize>,
    /// Char index in the whole text.
    pub index: usize,
}

/// The static context of position `index` in `text` (`None` only when the
/// index is outside the text; a whitespace position gets an empty `word`).
///
/// Rebuilds the char view on every call — fine for one-offs and tests;
/// corpus-wide passes use [`static_contexts`].
///
/// ```
/// # use typetrainer_stats::context::static_context;
/// let ctx = static_context("qu", 1).expect("pos 1 exists");
/// assert_eq!(ctx.target, 'u');
/// assert_eq!(ctx.before, [None, Some('q')]);
/// assert_eq!(ctx.word, "qu");
/// assert_eq!(ctx.index_in_word, Some(1), "the u of qu");
/// assert!(static_context("qu", 5).is_none());
/// ```
#[must_use]
pub fn static_context(text: &str, index: usize) -> Option<StaticContext<'_>> {
    let chars: Vec<char> = text.chars().collect();
    if index >= chars.len() {
        return None;
    }
    Some(build_static(text, &chars, &byte_offsets(&chars), index))
}

/// Every position's static context, one pass over `text`, index-aligned.
/// The precompute path of `identify` (which may be slow, but not O(n²)).
///
/// ```
/// # use typetrainer_stats::context::static_contexts;
/// let ctxs = static_contexts("hi there");
/// assert_eq!(ctxs[2].word, "", "the space sits between words");
/// assert_eq!(ctxs[3].word, "there");
/// assert_eq!(ctxs[7].after, None);
/// assert_eq!(ctxs[7].index_in_word, Some(4), "the last e of there");
/// ```
#[must_use]
pub fn static_contexts(text: &str) -> Vec<StaticContext<'_>> {
    let chars: Vec<char> = text.chars().collect();
    let bytes = byte_offsets(&chars);
    (0..chars.len())
        .map(|i| build_static(text, &chars, &bytes, i))
        .collect()
}

/// Char-index → byte-offset prefix table (`chars.len() + 1` entries, the
/// last is the total byte length).
fn byte_offsets(chars: &[char]) -> Vec<usize> {
    let mut offs = Vec::with_capacity(chars.len() + 1);
    let mut off = 0_usize;
    for c in chars {
        offs.push(off);
        off += c.len_utf8();
    }
    offs.push(off);
    offs
}

/// `StaticContext` for `index`: neighbors from the char view, the word
/// sliced from `text` through the byte-offset table.
fn build_static<'a>(
    text: &'a str,
    chars: &[char],
    bytes: &[usize],
    index: usize,
) -> StaticContext<'a> {
    let word_range = word_at(chars, index);
    let word = word_range.map_or("", |(start, end)| &text[bytes[start]..bytes[end]]);
    StaticContext {
        target: chars[index],
        before: [
            index.checked_sub(2).and_then(|i| chars.get(i)).copied(),
            index.checked_sub(1).and_then(|i| chars.get(i)).copied(),
        ],
        after: chars.get(index + 1).copied(),
        word,
        index_in_word: word_range.map(|(start, _)| index - start),
        index,
    }
}

/// Attribution: walk a keylog against its text and rebuild one
/// [`TrialContext`] per *logged* keystroke, in log order (a position
/// revisited after backspace appears again — the model counts keystrokes,
/// not positions).
///
/// Whitespace keystrokes are kept (their `since_error` and latency feed
/// the chain); exclusion from the *model* is the caller's job
/// (`identify`/attribution skip them). Records whose `pos` falls outside
/// the text (corrupt line or edited text) are skipped, not fatal — and
/// still advance the latency clock, never the error chain (their outcome
/// is unknowable).
#[must_use]
pub fn contexts(text: &str, keys: &[KeyRecord]) -> Vec<TrialContext> {
    let chars: Vec<char> = text.chars().collect();
    let words = word_ranges(&chars);
    let mut out = Vec::with_capacity(keys.len());
    let mut since_error = u8::MAX;
    let mut prev_time = Option::<f64>::None;
    for key in keys {
        let latency = prev_time.map(|t| (key.at - t).max(0.0));
        prev_time = Some(key.at);
        let Some(&target) = chars.get(key.pos) else {
            continue;
        };
        let typed = if key.ok {
            target
        } else {
            key.typed.unwrap_or(target)
        };
        let word_hit = words
            .binary_search_by(|&(start, end)| {
                if end <= key.pos {
                    std::cmp::Ordering::Less
                } else if start > key.pos {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .ok();
        let word = word_hit.map_or_else(String::new, |i| {
            chars[words[i].0..words[i].1].iter().collect()
        });
        out.push(TrialContext {
            target,
            typed,
            before: [
                key.pos.checked_sub(2).and_then(|i| chars.get(i)).copied(),
                key.pos.checked_sub(1).and_then(|i| chars.get(i)).copied(),
            ],
            after: chars.get(key.pos + 1).copied(),
            since_error,
            latency,
            at: key.at,
            word,
            index_in_word: word_hit.map(|i| key.pos - words[i].0),
            index: key.pos,
        });
        // Update the stumbling chain *after* the record took its value:
        // a failure resets to 0, any other key steps the (capped) count.
        since_error = if key.ok {
            if since_error < u8::MAX {
                (since_error + 1).min(254)
            } else {
                u8::MAX
            }
        } else {
            0
        };
    }
    out
}

/// Char range `start..end` of the word containing `index`, `None` when
/// the index sits in whitespace.
fn word_at(chars: &[char], index: usize) -> Option<(usize, usize)> {
    if chars.get(index)?.is_whitespace() {
        return None;
    }
    let mut start = index;
    while start > 0 && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    let mut end = index + 1;
    while end < chars.len() && !chars[end].is_whitespace() {
        end += 1;
    }
    Some((start, end))
}

/// Non-whitespace runs as char-index ranges `(start, end)`, in order.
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

#[cfg(test)]
mod tests;
