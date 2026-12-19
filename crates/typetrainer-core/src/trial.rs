//! Trial model: how a corpus entry becomes one practice run.

use crate::corpus::{SliceNode, TextEntry};

/// How a trial ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialMode {
    /// Type the run to its last character. The run is a slice, not the file:
    /// `build` and the candidate enumeration window it to the word budget.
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
            Self::Whole => "whole run".to_owned(),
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
    /// Name of the slice this run came from, resolved from the range
    /// against the text's slice tree ("Verse 2", "Intro – Bridge");
    /// `None` for unnamed ranges (whole-text fallbacks, legacy windows).
    pub slice_label: Option<String>,
}

/// Build the run for `entry` under `mode`.
///
/// Both modes window: a trial is never an uncut text (owner ruling, plan
/// `recommendation-config`), so [`paragraph_window`] cuts at paragraph
/// boundaries down to `window_words` — in [`TrialMode::Whole`] that is the
/// whole run the user types, in [`TrialMode::TimeTrial`] the ceiling the
/// clock is meant to reach. Texts at or under the window, and texts without
/// a blank line, stay whole: a paragraph is never split.
#[must_use]
pub fn build(entry: &TextEntry, mode: TrialMode, window_words: usize) -> Trial {
    Trial {
        text_id: entry.meta.id.clone(),
        title: entry.meta.title.clone(),
        start: 0,
        text: paragraph_window(&entry.text, window_words.max(1)),
        mode,
        slice_label: None,
    }
}

/// A candidate slice: the char range `start..start+len` inside a text.
/// Slices are the recommender's candidate unit (plan `practice-stats`,
/// round 5): nodes of the text's named slice tree and joins of contiguous
/// siblings (plan `named-slices`), paragraph edges where no tree exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice {
    /// First char of the slice.
    pub start: usize,
    /// Length in chars.
    pub len: usize,
    /// Words in the slice, counted while the runs are enumerated so the
    /// length criterion never has to rescan the text.
    pub words: usize,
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

/// Paragraph-aligned candidate slices for `mode`: every contiguous paragraph
/// run that fits the mode's limit, longest-last per start. A single
/// oversized paragraph is kept rather than cut mid-paragraph — the paragraph
/// is the atom, so a text without blank lines offers exactly one slice (its
/// whole self) and cannot be cut further. Overlapping runs are all present —
/// scoring deduplicates by metric.
///
/// The limit depends on the mode: [`TrialMode::Whole`] measures a run in
/// **words** against `budget_words` ("how long a run do I practise"), a
/// [`TrialMode::TimeTrial`] in **chars** against `band_chars` ("what the
/// clock can reach"). Every text therefore contributes slices; none is ever
/// offered uncut (plan `recommendation-config`, owner ruling).
///
/// ```
/// # use typetrainer_core::trial::{TrialMode, slice_candidates};
/// let text = "one\n\ntwo\n\nthree"; // words of 1 each, chars 0, 5, 10
/// // Whole mode: a 1-word budget offers each paragraph on its own.
/// let tight = slice_candidates(text, TrialMode::Whole, 0, 1);
/// assert_eq!(tight.len(), 3, "three single-paragraph runs");
/// // A 2-word budget adds the two-paragraph runs.
/// let two = slice_candidates(text, TrialMode::Whole, 0, 2);
/// assert!(two.iter().any(|s| s.start == 0 && s.words == 2));
/// assert!(!two.iter().any(|s| s.words == 3), "three words overshoot 2");
/// // Time mode is unchanged: the char band is the limit, words are carried.
/// let band = slice_candidates(text, TrialMode::TimeTrial { secs: 30 }, 6, 999);
/// assert!(band.iter().all(|s| s.len == 3 || s.len == 5));
/// assert_eq!(band[0].words, 1);
/// ```
#[must_use]
pub fn slice_candidates(
    text: &str,
    mode: TrialMode,
    band_chars: usize,
    budget_words: usize,
) -> Vec<Slice> {
    let chars: Vec<char> = text.chars().collect();
    let spans = paragraph_ranges(text);
    if spans.is_empty() {
        return Vec::new();
    }
    let by_words = matches!(mode, TrialMode::Whole);
    let limit = if by_words {
        budget_words.max(1)
    } else {
        band_chars
    };
    // One pass per paragraph over the char buffer: `spans` skips empty runs,
    // so word counts are taken from the spans themselves, not from a re-split.
    let mut para_words = Vec::with_capacity(spans.len());
    for &(start, len) in &spans {
        para_words.push(count_words(&chars[start..start + len]));
    }
    let mut out = Vec::new();
    for (i, &(ps, _)) in spans.iter().enumerate() {
        let mut run_words = para_words[i];
        for (rel, &(pe, pl)) in spans[i..].iter().enumerate() {
            if rel > 0 {
                let next_words = run_words + para_words[i + rel];
                let over = if by_words {
                    next_words > limit
                } else {
                    // Chars from the run's first paragraph to this one's end:
                    // blank-line gaps between paragraphs count too.
                    pe + pl - ps > limit
                };
                if over {
                    break; // longer runs only grow; a lone oversized one stays
                }
                run_words = next_words;
            }
            let run = ps..pe + pl;
            out.push(Slice {
                start: ps,
                len: run.len() - trailing_ws(&chars[run]),
                words: run_words,
            });
        }
    }
    out
}

/// Words in `chars`: runs of non-whitespace, so `split_whitespace` agrees.
fn count_words(chars: &[char]) -> usize {
    let mut words = 0;
    let mut inside = false;
    for c in chars {
        if c.is_whitespace() {
            inside = false;
        } else if !inside {
            words += 1;
            inside = true;
        }
    }
    words
}

/// Candidate runs of a named slice tree (plan `named-slices`): within
/// **every sibling list** of the tree, every contiguous run of siblings
/// that fits the mode's limit — the same rules as [`slice_candidates`]
/// (whole mode counts words against `budget_words`, time trials count
/// chars against `band_chars`; a lone oversized node is kept, longer
/// joins break). Joined spans include the gaps between the siblings they
/// join (that text is typed over), and joins never cross to cousins: a
/// joined run contains only whole siblings of its own list.
///
/// A text **without a tree** offers one implicit slice: its whole self
/// (unnamed, never weird). Duplicate ranges are emitted once, e.g. a
/// parent whose span equals the join of all its children.
///
/// ```
/// # use typetrainer_core::corpus::SliceNode;
/// # use typetrainer_core::trial::{TrialMode, named_candidates};
/// let tree: Vec<SliceNode> = serde_json::from_str(
///     r#"[{"name":"C1","start":0,"len":8,"slices":[
///            {"name":"C1P1","start":0,"len":4},{"name":"C1P2","start":6,"len":2}]},
///         {"name":"C2","start":10,"len":3}]"#,
/// )
/// .expect("a valid tree");
/// // "ab c\n\nde\n\nfgh": C1, the C1–C2 root join, C2, C1P1, C1P2.
/// // The C1P1–C1P2 join spans exactly C1, so it is emitted once.
/// let cands = named_candidates("ab c\n\nde\n\nfgh", &tree, TrialMode::Whole, usize::MAX, 99);
/// assert_eq!(cands.len(), 5);
/// assert!(cands.iter().any(|s| s.start == 0 && s.len == 13), "C1 – C2");
/// ```
#[must_use]
pub fn named_candidates(
    text: &str,
    tree: &[SliceNode],
    mode: TrialMode,
    band_chars: usize,
    budget_words: usize,
) -> Vec<Slice> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Slice> = Vec::new();
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    if tree.is_empty() {
        if !chars.is_empty() {
            push_run(
                &chars,
                0,
                chars.len(),
                count_words(&chars),
                &mut out,
                &mut seen,
            );
        }
        return out;
    }
    let by_words = matches!(mode, TrialMode::Whole);
    let limit = if by_words {
        budget_words.max(1)
    } else {
        band_chars
    };
    collect_named_runs(tree, &chars, by_words, limit, &mut out, &mut seen);
    out
}

/// Enumerate `list`'s contiguous sibling runs, then recurse into every
/// child list. Out-of-bounds nodes are skipped rather than panicking:
/// [`crate::corpus::build_entry`] rejects such trees, but the candidate
/// API is also handed unvalidated input (tests, user corpora).
fn collect_named_runs(
    list: &[SliceNode],
    chars: &[char],
    by_words: bool,
    limit: usize,
    out: &mut Vec<Slice>,
    seen: &mut std::collections::HashSet<(usize, usize)>,
) {
    // In-list members as (start, end, own words); ascending, from validation.
    let items: Vec<(usize, usize, usize)> = list
        .iter()
        .filter_map(|n| {
            let end = n.start.checked_add(n.len)?;
            (n.start <= end && end <= chars.len())
                .then(|| (n.start, end, count_words(&chars[n.start..end])))
        })
        .collect();
    // Words living in the gap between each adjacent pair (usually zero:
    // gaps are whitespace; parent lead-ins contribute their own words).
    let gap_words: Vec<usize> = items
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0].1, w[1].0);
            if b > a { count_words(&chars[a..b]) } else { 0 }
        })
        .collect();
    for i in 0..items.len() {
        let (ps, mut end, mut words) = items[i];
        push_run(chars, ps, end, words, out, seen);
        // Extend the run rightwards: each next sibling brings its own
        // words plus the words living in the gap it crosses.
        for (next, &gap) in items[i + 1..]
            .iter()
            .zip(gap_words.get(i..).unwrap_or_default())
        {
            let &(_, ne, nw) = next;
            let joined = words + gap + nw;
            let over = if by_words {
                joined > limit
            } else {
                ne - ps > limit
            };
            if over {
                break; // longer joins only grow; a lone oversized node stays
            }
            words = joined;
            end = ne;
            push_run(chars, ps, end, words, out, seen);
        }
    }
    for node in list {
        collect_named_runs(&node.subs, chars, by_words, limit, out, seen);
    }
}

/// Record candidate `start..end` (trailing whitespace trimmed — slice
/// ends never stop mid-blank-line-run), once per range.
fn push_run(
    chars: &[char],
    start: usize,
    end: usize,
    words: usize,
    out: &mut Vec<Slice>,
    seen: &mut std::collections::HashSet<(usize, usize)>,
) {
    let len = end - start - trailing_ws(&chars[start..end]);
    if len == 0 {
        return; // a whitespace-only node offers nothing to type
    }
    if seen.insert((start, len)) {
        out.push(Slice { start, len, words });
    }
}

/// Display label of a practiced range, resolved against the text's slice
/// tree (plan `named-slices`): an exact node range gives its name; an
/// exact join of two or more contiguous siblings gives `"first – last"`;
/// anything else (whole-text fallback, legacy run, hand-made range) is
/// unnamed. Ranges are the identity — this is how history and the runs
/// table name old slices without a schema change.
///
/// ```
/// # use typetrainer_core::corpus::SliceNode;
/// # use typetrainer_core::trial::resolve_slice_label;
/// let tree: Vec<SliceNode> = serde_json::from_str(
///     r#"[{"name":"C1","start":0,"len":4},{"name":"C2","start":4,"len":4}]"#,
/// )
/// .expect("a valid tree");
/// assert_eq!(resolve_slice_label(&tree, 0, 4).as_deref(), Some("C1"));
/// assert_eq!(
///     resolve_slice_label(&tree, 0, 8).as_deref(),
///     Some("C1 – C2"),
///     "a join of contiguous siblings"
/// );
/// assert_eq!(resolve_slice_label(&tree, 2, 2), None, "a hand-made range");
/// ```
#[must_use]
pub fn resolve_slice_label(tree: &[SliceNode], start: usize, len: usize) -> Option<String> {
    find_name(tree, start, len, |n| &n.name)
        .map(str::to_owned)
        .or_else(|| find_join(tree, start, len, |n| &n.name))
}

/// The short label a practiced range earns (plan `named-slices` M6):
/// like [`resolve_slice_label`] but nodes answer with their `short`
/// label, falling back to the full name where none is set — the runs
/// table's narrow slice column reads `V1 – C` where the location bar
/// spells out `Verse 1 – Chorus`.
///
/// ```
/// # use typetrainer_core::corpus::SliceNode;
/// # use typetrainer_core::trial::resolve_slice_short;
/// let tree: Vec<SliceNode> = serde_json::from_str(
///     r#"[{"name":"Verse 1","short":"V1","start":0,"len":4},
///         {"name":"Chorus","short":"C","start":4,"len":4}]"#,
/// )
/// .expect("a valid tree");
/// assert_eq!(resolve_slice_short(&tree, 4, 4).as_deref(), Some("C"));
/// assert_eq!(
///     resolve_slice_short(&tree, 0, 8).as_deref(),
///     Some("V1 – C"),
///     "a join of contiguous siblings"
/// );
/// assert_eq!(resolve_slice_short(&tree, 2, 2), None, "a hand-made range");
/// ```
#[must_use]
pub fn resolve_slice_short(tree: &[SliceNode], start: usize, len: usize) -> Option<String> {
    find_name(tree, start, len, |n| n.short.as_deref().unwrap_or(&n.name))
        .map(str::to_owned)
        .or_else(|| find_join(tree, start, len, |n| n.short.as_deref().unwrap_or(&n.name)))
}

fn find_name<'a>(
    list: &'a [SliceNode],
    start: usize,
    len: usize,
    label: fn(&'a SliceNode) -> &'a str,
) -> Option<&'a str> {
    for node in list {
        if node.start == start && node.len == len {
            return Some(label(node));
        }
        if let Some(name) = find_name(&node.subs, start, len, label) {
            return Some(name);
        }
    }
    None
}

fn find_join(
    list: &[SliceNode],
    start: usize,
    len: usize,
    label: fn(&SliceNode) -> &str,
) -> Option<String> {
    let end = start.saturating_add(len);
    for i in 0..list.len() {
        if list[i].start != start {
            continue;
        }
        for j in i + 1..list.len() {
            if list[j].start.saturating_add(list[j].len) == end {
                return Some(format!("{} – {}", label(&list[i]), label(&list[j])));
            }
        }
    }
    list.iter()
        .find_map(|node| find_join(&node.subs, start, len, label))
}

/// Build the run over one candidate `slice` of `entry` under `mode`,
/// labelled from the text's slice tree when the range names a node or a
/// sibling join.
#[must_use]
pub fn build_slice(entry: &TextEntry, mode: TrialMode, slice: Slice) -> Trial {
    Trial {
        text_id: entry.meta.id.clone(),
        title: entry.meta.title.clone(),
        text: slice.cut(&entry.text),
        start: slice.start,
        mode,
        slice_label: resolve_slice_label(&entry.meta.slices, slice.start, slice.len),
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
