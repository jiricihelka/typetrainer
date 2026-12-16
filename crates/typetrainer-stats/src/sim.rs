//! MAIN KNOB #2 — similarity between situations: a fixed-length f32
//! feature row per situation, similarity = their dot product, evaluated
//! on the fly (plan `practice-stats` round 7: never a pairwise table).
//!
//! **v1** is three scaled one-hot blocks reproducing the intended
//! transfer exactly: same digraph **1**, same target other prev (or same
//! letter other case) **⅔**, same prev only **⅓**, nothing shared **0**.
//! Keyboard-derived dimensions (hand pair, same-finger reuse, key
//! distance) ride along in the *same* dot, scaled by
//! [`Tunables::kbd_weight`](crate::model::Tunables) — default `0` keeps
//! the letter-only values exact; a nonzero weight makes physical
//! adjacency bleed weakness with it, no new machinery.
//!
//! Every row is unit-normalized: self-similarity is 1 by construction
//! and the dot is bounded in `[0, 1]`. The dot is branch-free and
//! autovectorizable; the `sim_call` bench pins its cost.

use crate::keyboard::{Finger, KeyboardProfile};
use crate::situation::Situation;

/// Feature row length (all blocks; see the block constants below).
pub const K: usize = 122; // 27 + 53 + 27 + 9 + 2 + 4

const LOWER_TARGET: usize = 0; // 27: a..z + other
const CASE_TARGET: usize = 27; // 53: a..z, A..Z + other
const PREV: usize = 80; // 27: a..z (lowered), everything else incl. ∅
const KB_HAND_PAIR: usize = 107; // 9: prev-hand × target-hand (none = 2)
const KB_FINGER_REUSE: usize = 116; // 2: same finger or not
const KB_DIST: usize = 118; // 4: |Δcol|+|Δrow| buckets 0,1,2,≥3/unknown

/// One φ feature row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimRow([f32; K]);

impl SimRow {
    /// The features as a slice (read-only; the dot is the contract).
    #[must_use]
    pub fn as_slice(&self) -> &[f32] {
        &self.0
    }
}

/// MAIN KNOB #2 (feature half): the φ row of a situation.
///
/// `kbd_weight` ∈ `0..=0.9` moves that share of the unit norm into the
/// keyboard blocks; `0` reproduces the exact v1 letter values.
#[must_use]
pub fn sim_features(s: &Situation, profile: &KeyboardProfile, kbd_weight: f64) -> SimRow {
    let mut row = SimRow([0.0; K]);
    let kbd = kbd_weight.clamp(0.0, 0.9) as f32;
    let letter = ((1.0 - f64::from(kbd)) / 3.0).sqrt() as f32;

    row.0[LOWER_TARGET + lower_target_idx(s.target)] = letter;
    row.0[CASE_TARGET + case_target_idx(s.target)] = letter;
    row.0[PREV + prev_idx(s.prev)] = letter;

    if kbd > 0.0 {
        let w = (f64::from(kbd) / 3.0).sqrt() as f32;
        let prev_key = s.prev.map_or(Finger::Unknown, |p| profile.key(p).finger);
        let target_key = profile.key(s.target).finger;
        let ph = hand_idx(prev_key);
        let th = hand_idx(target_key);
        row.0[KB_HAND_PAIR + ph * 3 + th] = w;
        let reuse = s.prev.is_some()
            && prev_key == target_key
            && !matches!(prev_key, Finger::Unknown | Finger::Thumb);
        row.0[KB_FINGER_REUSE + usize::from(reuse)] = w;
        row.0[KB_DIST + dist_idx(*s, profile)] = w;
    }
    row
}

/// Similarity between two feature rows: the dot, on the fly.
#[must_use]
pub fn sim(a: &SimRow, b: &SimRow) -> f64 {
    a.0.iter()
        .zip(b.0)
        .map(|(x, y)| f64::from(*x) * f64::from(y))
        .sum()
}

/// `…q|u…`-style display helper: similarity of two situations by value.
#[must_use]
pub fn sim_situations(
    a: &Situation,
    b: &Situation,
    profile: &KeyboardProfile,
    kbd_weight: f64,
) -> f64 {
    sim(
        &sim_features(a, profile, kbd_weight),
        &sim_features(b, profile, kbd_weight),
    )
}

fn lower_target_idx(c: char) -> usize {
    match c.to_lowercase().next().unwrap_or(c) {
        l @ 'a'..='z' => l as usize - 'a' as usize,
        _ => 26,
    }
}

fn case_target_idx(c: char) -> usize {
    match c {
        'a'..='z' => c as usize - 'a' as usize,
        'A'..='Z' => 26 + c as usize - 'A' as usize,
        _ => 52,
    }
}

/// Letters keep their own bucket; `∅` and non-letter predecessors share
/// the word-start bucket (26) — a digit before a target behaves like a
/// context the digraph model does not model.
fn prev_idx(prev: Option<char>) -> usize {
    match prev.and_then(|c| c.to_lowercase().next()) {
        Some(l @ 'a'..='z') => l as usize - 'a' as usize,
        _ => 26,
    }
}

fn hand_idx(f: Finger) -> usize {
    match f.hand() {
        Some(crate::keyboard::Hand::Left) => 0,
        Some(crate::keyboard::Hand::Right) => 1,
        None => 2,
    }
}

fn dist_idx(s: Situation, profile: &KeyboardProfile) -> usize {
    let Some(prev) = s.prev else { return 3 };
    let a = profile.key(prev);
    let b = profile.key(s.target);
    if a.col < 0 || b.col < 0 {
        return 3;
    }
    let d =
        (i32::from(a.col) - i32::from(b.col)).abs() + (i32::from(a.row) - i32::from(b.row)).abs();
    usize::try_from(d).unwrap_or(3).min(3)
}

#[cfg(test)]
mod tests;
