//! Every model dial in one place (plan `practice-stats`).
//!
//! The values are *reasoned v1 defaults*, not fitted numbers — the M4
//! tuning protocol revises them against real history. The recommendation
//! configuration (`plans/recommendation-config.md`) owns the one dial the
//! user turns, `gain`, and feeds it in through `Kernel::set_gain`; the rest
//! live here until a config format covers them too.

/// Seconds in a day (decay constants speak in days).
pub const DAY: f64 = 86_400.0;

/// All tunables of the weakness/speed pipeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tunables {
    /// Weakness-layer recency half-life scale `τ` (seconds): an event's
    /// weight decays as `e^(-age/τ)`.
    pub tau: f64,
    /// Speed-layer decay `τ_v` (seconds), separate from `tau` so each
    /// layer can forget at its own pace.
    pub tau_v: f64,
    /// Success damping `κ`: a hit subtracts `κ·imp` where a miss adds
    /// `1·imp`.
    pub kappa: f64,
    /// Weight of the speed fit inside `need = fit_w + speed_gain·fit_v`.
    pub speed_gain: f64,
    /// The user dial: how strongly `need` bends selection weights — the
    /// `weakness` criterion's weight (`0` = the model never bends the pick).
    pub gain: f64,
    /// Extra selection weight for never-tried texts.
    pub novel_boost: f64,
    /// Recency penalty scale `τ_rec` (seconds) for just-practiced texts.
    pub tau_recency: f64,
    /// Occurrence weight exponent `ω(n) = n^γ` (0 = set semantics,
    /// 1 = raw counts).
    pub gamma: f64,
    /// Share of the φ feature norm spent on keyboard dims (0 = pure
    /// letter kernel).
    pub kbd_weight: f64,
    /// Drop events whose decay weight fell below this (bounds the
    /// effective history window to ~`ln(1/cutoff)·τ`).
    pub decay_cutoff: f64,
    /// Medoid caps per side and the radius gate (plan round 6).
    pub k_max: usize,
    /// Memory-side medoid cap.
    pub m_max: usize,
    /// Slice-side medoid cap: how many situation clusters a candidate's
    /// multiset may collapse into before its fit is approximated.
    pub k_slices: usize,
    /// Cluster radius in `1 − sim` units above which a slice falls back
    /// to exact scoring.
    pub medoid_eps: f64,
    /// Situation-pair dot budget per selection: below it the exact path
    /// runs (and wins), above it medoid clustering engages (`auto`).
    pub medoid_budget: usize,
}

impl Default for Tunables {
    fn default() -> Self {
        Self {
            tau: 14.0 * DAY,
            tau_v: 14.0 * DAY,
            kappa: 0.7,
            speed_gain: 1.0,
            gain: 1.0,
            novel_boost: 1.0,
            tau_recency: 600.0,
            gamma: 0.5,
            kbd_weight: 0.0,
            decay_cutoff: 1e-3,
            k_max: 16,
            m_max: 16,
            k_slices: 12,
            medoid_eps: 0.1,
            medoid_budget: 20_000,
        }
    }
}
