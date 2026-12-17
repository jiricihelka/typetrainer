//! Attribution: keylog → [`TrialContext`] → [`Situation`] events, the
//! first two pipeline stages (`context →identify→ situation`) fused into
//! one walk so neither intermediate outlives the pass.
//!
//! Backspace-safe by construction: attribution walks the logged `pos`
//! values, never replays input. Whitespace keystrokes and keystrokes
//! outside the practiced slice are skipped (their contexts still feed the
//! [`contexts`](crate::context::contexts) chain internally, but no
//! situation event is produced).

use crate::context::contexts;
use crate::history::Attempt;
use crate::keyboard::KeyboardProfile;
use crate::situation::{SitId, Situational, identify, importance};

/// One modeled keystroke: a situation occurrence with its outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SituationEvent {
    /// Dense situation index (φ-row / scratch coordinate).
    pub sit: SitId,
    /// Whether the keystroke hit.
    pub ok: bool,
    /// Importance weight of this outcome.
    pub imp: f64,
    /// Seconds since the previous logged keystroke (`None` at trial start).
    pub latency: Option<f64>,
    /// Absolute unix time of the keystroke.
    pub t: f64,
}

/// Rebuild the situation events of one attempt against its text.
///
/// Situations are interned into `store` as they appear. Events outside
/// the attempt's slice (`start..start+len`) or on whitespace vanish.
#[must_use]
pub fn events(
    attempt: &Attempt,
    text: &str,
    profile: &KeyboardProfile,
    store: &mut Situational,
) -> Vec<SituationEvent> {
    let end = attempt.start + attempt.len;
    contexts(text, &attempt.keys)
        .iter()
        .filter(|ctx| {
            !ctx.target.is_whitespace()
                && ctx.index >= attempt.start
                && (attempt.len == 0 || ctx.index < end)
        })
        .map(|ctx| SituationEvent {
            sit: store.intern(identify(&ctx.static_ctx(), profile)),
            ok: ctx.ok(),
            imp: importance(ctx, ctx.ok()),
            latency: ctx.latency,
            t: attempt.start_time() + ctx.at,
        })
        .collect()
}

/// The [`SitId`] sequence of a text: one slot per char, `None` on
/// whitespace. Cached per (text, cache key) by callers — the candidate
/// scorer derives per-slice count maps from it.
#[must_use]
pub fn sit_sequence(
    text: &str,
    profile: &KeyboardProfile,
    store: &mut Situational,
) -> Vec<Option<SitId>> {
    crate::context::static_contexts(text)
        .iter()
        .map(|ctx| {
            if ctx.target.is_whitespace() {
                None
            } else {
                Some(store.intern(identify(ctx, profile)))
            }
        })
        .collect()
}

/// Distinct situations occurring in a char range of a `SitId` sequence
/// (slice scoring's per-candidate count map, as a sorted `Vec` — slice
/// situation sets are small, hashing them loses to scanning).
#[must_use]
pub fn sit_counts(seq: &[Option<SitId>], start: usize, len: usize) -> Vec<(SitId, u32)> {
    let mut counts: Vec<(SitId, u32)> = Vec::new();
    for &slot in &seq[start..seq.len().min(start + len)] {
        let Some(id) = slot else { continue };
        if let Some(entry) = counts.iter_mut().find(|entry| entry.0 == id) {
            entry.1 += 1;
        } else {
            counts.push((id, 1));
        }
    }
    counts
}

/// Non-whitespace chars within a range — the `len(σ)` of fit math.
#[must_use]
pub fn typed_len(seq: &[Option<SitId>], start: usize, len: usize) -> usize {
    seq[start..seq.len().min(start + len)]
        .iter()
        .filter(|s| s.is_some())
        .count()
}

#[cfg(test)]
mod tests;
