//! MAIN KNOB #1 — the reduction `context → situation`.
//!
//! A *situation* is the unit of weakness: one target character in its
//! reduced left context. What `identify` collapses, the similarity kernel
//! can never separate (plan `practice-stats`), so this function is the
//! fidelity ceiling of the whole model. It MAY be slow: it runs once per
//! keystroke-context and once per corpus char, only in the precompute
//! pass; history re-scores on load when the version changes.
//!
//! **v1**: digraphs — the lowercased predecessor (or ∅) plus the
//! case-sensitive target. A few hundred distinct situations for English.

use std::collections::HashMap;
use std::fmt;

use crate::context::{StaticContext, TrialContext};
use crate::keyboard::KeyboardProfile;

/// Dense interned situation index (φ-row / scratch-array coordinate).
pub type SitId = u32;

/// One reduced typing situation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Situation {
    /// Reduced left context: v1 is the immediately preceding character,
    /// lowercased; `None` (∅) at text start or right after whitespace.
    pub prev: Option<char>,
    /// The character to type, case-sensitive.
    pub target: char,
}

impl fmt::Display for Situation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.prev {
            Some(p) => write!(f, "{p}{}", self.target),
            None => write!(f, "\u{b7}{}", self.target),
        }
    }
}

/// Reduce a keystroke context to its situation (v1: digraph).
///
/// Whitespace predecessors collapse to ∅; whitespace *targets* are
/// dropped upstream (attribution), so they never reach here. The profile
/// is accepted for interface stability — v1 uses it only downstream, in
/// `sim` feature extraction.
#[must_use]
pub fn identify(ctx: &StaticContext<'_>, _profile: &KeyboardProfile) -> Situation {
    Situation {
        prev: ctx.before[1]
            .filter(|c| !c.is_whitespace())
            .map(lower_first),
        target: ctx.target,
    }
}

/// Weight one outcome event (secondary knob).
///
/// **v1**: 1.0 everywhere, except a failure while already stumbling
/// (`since_error <= 3`, i.e. within a few keystrokes of the last miss —
/// 255, "none yet", never qualifies) weighs 2.0.
#[must_use]
pub fn importance(ctx: &TrialContext, ok: bool) -> f64 {
    if !ok && ctx.since_error <= 3 {
        2.0
    } else {
        1.0
    }
}

fn lower_first(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Dense interning: `Situation → 0..n_sit`, the compression the whole
/// pipeline is built on (linear φ rows, array-indexed scratch, `SitId`
/// sequences per text).
#[derive(Debug, Default)]
pub struct Situational {
    ids: HashMap<Situation, SitId>,
    list: Vec<Situation>,
}

impl Situational {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The id of `s`, interning it if new. Ids are stable per store.
    pub fn intern(&mut self, s: Situation) -> SitId {
        if let Some(&id) = self.ids.get(&s) {
            return id;
        }
        // 4 billion distinct situations are unreachable (v1: a few
        // hundred); saturating beats a panic in a load path.
        let id = SitId::try_from(self.list.len()).unwrap_or(SitId::MAX);
        self.list.push(s);
        self.ids.insert(s, id);
        id
    }

    /// The situation behind an id.
    #[must_use]
    pub fn get(&self, id: SitId) -> Option<Situation> {
        self.list.get(usize::try_from(id).ok()?).copied()
    }

    /// All interned situations, id-ordered.
    #[must_use]
    pub fn all(&self) -> &[Situation] {
        &self.list
    }

    /// Number of interned situations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether nothing is interned yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

#[cfg(test)]
mod tests;
