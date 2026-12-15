//! Text selection: absolute set filters, then probabilistic slider weights.
//!
//! The user's rule: which text *sets* to use is absolute (categories,
//! languages, id include/exclude); continuous properties (word count, avg
//! word length) only bias the sampling probability and never exclude a
//! text on their own.

use rand::Rng;

use crate::corpus::{Corpus, TextEntry};

/// A probabilistic range for one numeric property.
///
/// Weight 1.0 inside `[low, high]`, decaying linearly to 0 at half a span
/// beyond either edge (tolerance never below one unit, so a point-like
/// slider still forgives a little).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slider {
    /// When false the slider is off and contributes weight 1.0.
    pub enabled: bool,
    /// Lower end of the preferred range (inclusive).
    pub low: f64,
    /// Upper end of the preferred range (inclusive).
    pub high: f64,
}

impl Default for Slider {
    fn default() -> Self {
        Self::off()
    }
}

impl Slider {
    /// A slider that biases nothing.
    #[must_use]
    pub const fn off() -> Self {
        Self {
            enabled: false,
            low: 0.0,
            high: 0.0,
        }
    }

    /// A slider preferring values in `low..=high`.
    #[must_use]
    pub const fn new(low: f64, high: f64) -> Self {
        Self {
            enabled: true,
            low,
            high,
        }
    }

    /// Sampling weight of `value`: 1.0 inside the range, falling linearly
    /// to 0 half a span outside, 0 beyond that; 1.0 when off.
    ///
    /// ```
    /// # use typetrainer_core::select::Slider;
    /// let s = Slider::new(40.0, 80.0); // span 40, tolerance 20
    /// assert_eq!(s.weight(60.0), 1.0); // inside: full weight
    /// assert_eq!(s.weight(90.0), 0.5); // halfway to the falloff edge
    /// assert_eq!(s.weight(100.0), 0.0); // at/beyond 100: zero
    /// assert_eq!(Slider::off().weight(9999.0), 1.0);
    /// ```
    #[must_use]
    pub fn weight(&self, value: f64) -> f64 {
        if !self.enabled {
            return 1.0;
        }
        let tol = ((self.high - self.low) / 2.0).max(1.0);
        let outside = if value < self.low {
            self.low - value
        } else if value > self.high {
            value - self.high
        } else {
            0.0
        };
        (1.0 - outside / tol).clamp(0.0, 1.0)
    }
}

/// Selection criteria: absolute predicates plus probabilistic sliders.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Allowed category names; empty = all categories.
    pub categories: Vec<String>,
    /// Allowed language codes/names; empty = all languages.
    pub languages: Vec<String>,
    /// Allowed id prefixes; empty = all texts.
    pub include: Vec<String>,
    /// Excluded id prefixes; wins over `include`.
    pub exclude: Vec<String>,
    /// Preferred word-count range (probabilistic).
    pub word_count: Slider,
    /// Preferred average word length (probabilistic).
    pub avg_word_len: Slider,
}

impl Filter {
    /// Absolute predicates only: does `entry` survive the hard filters?
    #[must_use]
    pub fn passes(&self, entry: &TextEntry) -> bool {
        let id = &entry.meta.id;
        if !self.categories.is_empty() && !self.categories.contains(&entry.meta.category) {
            return false;
        }
        if !self.languages.is_empty() && !self.languages.contains(&entry.meta.language) {
            return false;
        }
        if !self.exclude.iter().any(|p| id.starts_with(p.as_str()))
            && (self.include.is_empty() || self.include.iter().any(|p| id.starts_with(p.as_str())))
        {
            return true;
        }
        false
    }

    /// Probabilistic weight of a surviving entry (product of sliders).
    #[must_use]
    pub fn weight(&self, entry: &TextEntry) -> f64 {
        self.word_count.weight(entry.word_count as f64)
            * self.avg_word_len.weight(entry.avg_word_len)
    }
}

/// Pick one corpus entry: absolute filters, then weighted sampling of the
/// survivors with `rng` (sampling *with* replacement — a text can repeat).
///
/// If every survivor weighs 0 (all sliders on, nothing near the ranges)
/// the choice falls back to uniform, so selection never fails while some
/// text survives the absolute filters. Returns `None` only when the
/// absolute filters reject the whole corpus.
#[must_use]
pub fn select<'c>(
    corpus: &'c Corpus,
    filter: &Filter,
    rng: &mut impl Rng,
) -> Option<&'c TextEntry> {
    let survivors: Vec<&TextEntry> = corpus
        .entries()
        .iter()
        .filter(|entry| filter.passes(entry))
        .collect();
    if survivors.is_empty() {
        return None;
    }
    let total: f64 = survivors.iter().map(|entry| filter.weight(entry)).sum();
    let index = if total > 0.0 {
        // Cumulative scan: throw a dart at `[0, total)`.
        let mut dart = rng.random_range(0.0..total);
        let mut chosen = survivors.len() - 1;
        for (i, entry) in survivors.iter().enumerate() {
            let w = filter.weight(entry);
            if dart < w {
                chosen = i;
                break;
            }
            dart -= w;
        }
        chosen
    } else {
        rng.random_range(0..survivors.len())
    };
    survivors.get(index).copied()
}

#[cfg(test)]
mod tests;
