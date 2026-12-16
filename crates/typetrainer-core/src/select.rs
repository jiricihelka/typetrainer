//! Recommendation configuration: which texts are in play, and what a
//! relevant one looks like.
//!
//! Two layers, deliberately different in kind. **Set filters** (`Filter`) are
//! absolute: a category, language or id prefix either admits a text or does
//! not. **Criteria** ([`RecoConfig`]) are never absolute: each is a slider
//! (a target value) plus a [`Weight`] (`off · advice · preference ·
//! requirement`), and distance from the target only lowers a text's weight.
//! A criterion at `requirement` still cannot exclude anything — if every text
//! misses, the closest ones simply weigh most. That is what keeps a pick from
//! ever failing while some text survives the set filters.

use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::corpus::{Corpus, TextEntry};

/// Length slider axis, in words of practice text.
pub const LENGTH_MIN: f64 = 10.0;
/// Upper end of the length slider axis.
pub const LENGTH_MAX: f64 = 500.0;
/// One `←`/`→` step of the length slider.
pub const LENGTH_STEP: f64 = 10.0;
/// Difficulty slider axis, in average characters per word.
pub const DIFFICULTY_MIN: f64 = 3.0;
/// Upper end of the difficulty slider axis.
pub const DIFFICULTY_MAX: f64 = 9.0;
/// One `←`/`→` step of the difficulty slider.
pub const DIFFICULTY_STEP: f64 = 0.1;
/// Length falloff width as a fraction of the target (so a 100-word target
/// forgives roughly as much as a 20-word target is tight about).
pub const LENGTH_SPAN_RATIO: f64 = 0.5;
/// Minimum length falloff width, so a tiny target still forgives a little.
pub const LENGTH_SPAN_MIN: f64 = 10.0;
/// Difficulty falloff width, in characters per word.
pub const DIFFICULTY_SPAN: f64 = 1.0;

/// How much one criterion counts.
///
/// The stops are named after how they read in a sentence about the next pick
/// ("you might try something longer" → `Advice`), and map to the additive
/// weight in [`Weight::value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weight {
    /// The criterion is ignored.
    #[default]
    Off,
    /// A gentle lean: worth less than one whole base weight.
    Advice,
    /// A real want: one base weight.
    Preference,
    /// Near-mandatory: the largest weight, and still soft — a text that
    /// misses every requirement outranks no text that hits one, but is
    /// picked when nothing else exists.
    Requirement,
}

impl Weight {
    /// Additive weight of [`Weight::Advice`].
    pub const ADVICE: f64 = 0.5;
    /// Additive weight of [`Weight::Preference`] — one base weight.
    pub const PREFERENCE: f64 = 1.0;
    /// Additive weight of [`Weight::Requirement`].
    pub const REQUIREMENT: f64 = 2.5;

    /// The number this stop contributes to a score.
    #[must_use]
    pub const fn value(self) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Advice => Self::ADVICE,
            Self::Preference => Self::PREFERENCE,
            Self::Requirement => Self::REQUIREMENT,
        }
    }

    /// The word the screen shows for this stop.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Advice => "advice",
            Self::Preference => "preference",
            Self::Requirement => "requirement",
        }
    }

    /// Whether this stop contributes anything.
    #[must_use]
    pub const fn is_on(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Next stop up, wrapping — `↑` in the configuration screen.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Advice,
            Self::Advice => Self::Preference,
            Self::Preference => Self::Requirement,
            Self::Requirement => Self::Off,
        }
    }

    /// Next stop down, wrapping — `↓` in the configuration screen.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Off => Self::Requirement,
            Self::Advice => Self::Off,
            Self::Preference => Self::Advice,
            Self::Requirement => Self::Preference,
        }
    }

    /// `enter` shortcut: off ↔ [`Weight::Preference`].
    #[must_use]
    pub const fn toggled(self) -> Self {
        if self.is_on() {
            Self::Off
        } else {
            Self::Preference
        }
    }
}

/// Quadratic distance from a target, in `(0, 1]` — `1` exactly at `target`,
/// `1/e` at one `span` away. In `f64` it underflows to `0` past a dozen spans,
/// which is harmless: [`RecoConfig::shape_score`] adds the terms onto a base
/// of `1`, so the smallest weight a text can carry is the neutral one.
///
/// ```
/// # use typetrainer_core::select::falloff;
/// assert_eq!(falloff(60.0, 60.0, 30.0), 1.0); // on target
/// assert!((falloff(90.0, 60.0, 30.0) - (-1.0_f64).exp()).abs() < 1e-12); // one span
/// assert!(falloff(150.0, 60.0, 30.0) > 0.0); // three spans still count
/// ```
#[must_use]
pub fn falloff(value: f64, target: f64, span: f64) -> f64 {
    let d = (value - target) / span.max(f64::EPSILON);
    (-(d * d)).exp()
}

/// One criterion: where it should sit and how much that matters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dial {
    /// How much this criterion counts.
    pub weight: Weight,
    /// The value the criterion pulls towards. Unused by the criteria the
    /// model measures (`weakness`, `speed`, `novelty`), where more of the
    /// measured quantity is always the direction.
    pub target: f64,
}

impl Dial {
    /// A criterion that counts for nothing, parked at `target`.
    #[must_use]
    pub const fn off(target: f64) -> Self {
        Self {
            weight: Weight::Off,
            target,
        }
    }

    /// Weighted falloff of `value`: `0.0` when off, else
    /// `weight.value() · falloff(value, target, span)`.
    #[must_use]
    pub fn contribution(&self, value: f64, span: f64) -> f64 {
        if self.weight.is_on() {
            self.weight.value() * falloff(value, self.target, span)
        } else {
            0.0
        }
    }
}

/// What a relevant text looks like: the five criteria the configuration
/// screen tunes, four of which start off (the two model-driven ones start
/// on, so a fresh user still gets a weakness-driven pick).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecoConfig {
    /// Length of the practice run, in words.
    pub length: Dial,
    /// Difficulty as average word length, in characters.
    pub difficulty: Dial,
    /// How much the model's weakness signal counts.
    pub weakness: Dial,
    /// How much the model's slowness signal counts.
    pub speed: Dial,
    /// How much unseen texts are preferred.
    pub novelty: Dial,
}

impl RecoConfig {
    /// Where the length slider starts.
    pub const LENGTH_TARGET: f64 = 60.0;
    /// Where the difficulty slider starts.
    pub const DIFFICULTY_TARGET: f64 = 5.0;

    /// Falloff width of the length criterion at `target` words.
    #[must_use]
    pub const fn length_span(target: f64) -> f64 {
        (target * LENGTH_SPAN_RATIO).max(LENGTH_SPAN_MIN)
    }

    /// Length target, clamped into the axis so a hand-edited or truncated
    /// file cannot ask for a zero-word run.
    #[must_use]
    pub fn length_target(&self) -> f64 {
        self.length.target.clamp(LENGTH_MIN, LENGTH_MAX)
    }

    /// Difficulty target, clamped into the axis (see [`Self::length_target`]).
    #[must_use]
    pub fn difficulty_target(&self) -> f64 {
        self.difficulty.target.clamp(DIFFICULTY_MIN, DIFFICULTY_MAX)
    }

    /// The part of a text's relevance its own properties decide: `1` plus the
    /// weighted falloff of the two shape criteria. `1` when both are off, so
    /// an untouched configuration weights every text alike.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RecoConfig, Weight};
    /// let cfg = RecoConfig {
    ///     length: Dial {
    ///         weight: Weight::Preference,
    ///         target: 60.0,
    ///     },
    ///     ..RecoConfig::default()
    /// };
    /// let on_target = cfg.shape_score(60, 4.0);
    /// let far = cfg.shape_score(4000, 4.0);
    /// assert!(on_target > far, "a 4000-word run misses a 60-word target");
    /// assert_eq!(far, 1.0, "out of reach = the neutral base, never below");
    /// assert_eq!(RecoConfig::default().shape_score(4000, 9.0), 1.0);
    /// ```
    #[must_use]
    pub fn shape_score(&self, words: usize, avg_word_len: f64) -> f64 {
        let (length, difficulty) = self.shape_terms(words, avg_word_len);
        1.0 + length + difficulty
    }

    /// The same score split by row: the `length` and `difficulty` terms
    /// (each `weight · falloff`, `0` while that row is off), whose sum is
    /// [`RecoConfig::shape_score`] minus its neutral base. The why-line needs
    /// them apart to name the criterion that moved a pick.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RecoConfig, Weight};
    /// let cfg = RecoConfig {
    ///     length: Dial {
    ///         weight: Weight::Advice,
    ///         target: 60.0,
    ///     },
    ///     ..RecoConfig::default()
    /// };
    /// let (length, difficulty) = cfg.shape_terms(60, 4.0);
    /// assert_eq!((length, difficulty), (Weight::ADVICE, 0.0));
    /// ```
    #[must_use]
    pub fn shape_terms(&self, words: usize, avg_word_len: f64) -> (f64, f64) {
        let length = Dial {
            target: self.length_target(),
            ..self.length
        };
        let difficulty = Dial {
            target: self.difficulty_target(),
            ..self.difficulty
        };
        (
            length.contribution(words as f64, Self::length_span(length.target)),
            difficulty.contribution(avg_word_len, DIFFICULTY_SPAN),
        )
    }

    /// How long a practice run to offer: the length slider while it is on,
    /// otherwise the trial window.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the clamped target is a word count inside 10..=500"
    )]
    pub fn slice_budget(&self, window_words: usize) -> usize {
        if self.length.weight.is_on() {
            self.length_target().round() as usize
        } else {
            window_words.max(1)
        }
    }

    /// `  length preference · weakness preference` for the config screen —
    /// the criteria that are on, empty string when none are.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (name, dial) in self.rows() {
            if dial.weight.is_on() {
                parts.push(format!("{name} {}", dial.weight.label()));
            }
        }
        parts.join(" · ")
    }

    /// The five criteria in screen order, for rendering and key handling.
    #[must_use]
    pub fn rows(&self) -> [(&'static str, Dial); 5] {
        [
            ("length", self.length),
            ("difficulty", self.difficulty),
            ("weakness", self.weakness),
            ("speed", self.speed),
            ("novelty", self.novelty),
        ]
    }

    /// Set one row's weight (screen order, `0..5`); other rows untouched.
    pub fn set_weight(&mut self, row: usize, weight: Weight) {
        let target = |dial: Dial| Dial { weight, ..dial };
        match row {
            0 => self.length = target(self.length),
            1 => self.difficulty = target(self.difficulty),
            2 => self.weakness = target(self.weakness),
            3 => self.speed = target(self.speed),
            _ => self.novelty = target(self.novelty),
        }
    }

    /// Row `row`'s weight, or `None` for a row without one (the trial
    /// window) and for an out-of-range row.
    #[must_use]
    pub fn weight_of(&self, row: usize) -> Option<Weight> {
        self.rows().get(row).map(|(_, dial)| dial.weight)
    }

    /// Whether row `row` has a slider value to move (the two shape rows).
    #[must_use]
    pub fn has_target(&self, row: usize) -> bool {
        row < 2
    }
}

impl Default for RecoConfig {
    fn default() -> Self {
        Self {
            length: Dial::off(Self::LENGTH_TARGET),
            difficulty: Dial::off(Self::DIFFICULTY_TARGET),
            weakness: Dial {
                weight: Weight::Preference,
                target: 0.0,
            },
            speed: Dial {
                weight: Weight::Preference,
                target: 0.0,
            },
            novelty: Dial::off(0.0),
        }
    }
}

/// Absolute predicates: which texts are in play at all. Everything about
/// *how much* a text is wanted lives in [`RecoConfig`] instead.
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
}

/// Pick one corpus entry: absolute filters, then weighted sampling of the
/// survivors with `rng` (sampling *with* replacement — a text can repeat).
///
/// Weights are the config's [`RecoConfig::shape_score`]: the model-driven
/// criteria are not this function's business (they need a history, and the
/// startup pick runs before one is read). If every survivor weighs the same
/// the dart is uniform; if the weights somehow sum to nothing
/// [`weighted_sample`] falls back to uniform, so selection never fails while
/// some text survives the absolute filters. Returns `None` only when the
/// absolute filters reject the whole corpus.
#[must_use]
pub fn select<'c>(
    corpus: &'c Corpus,
    filter: &Filter,
    config: &RecoConfig,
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
    let weights: Vec<f64> = survivors
        .iter()
        .map(|entry| config.shape_score(entry.word_count, entry.avg_word_len))
        .collect();
    let index = weighted_sample(&weights, rng)?;
    survivors.get(index).copied()
}

/// Sample an index with probability ∝ `weights[i]`: a dart at the
/// cumulative sums. Empty input is `None`; a total weight of 0 (or NaN —
/// never trust broken weights to starve the pool) falls back to uniform.
///
/// ```
/// # use typetrainer_core::select::weighted_sample;
/// # use rand::{SeedableRng, rngs::SmallRng};
/// let mut rng = SmallRng::seed_from_u64(1);
/// assert_eq!(weighted_sample(&[], &mut rng), None);
/// // A lone positive weight always wins the dart.
/// assert_eq!(weighted_sample(&[0.0, 3.0], &mut rng), Some(1));
/// // Zero total falls back to uniform over the index range.
/// assert!(matches!(weighted_sample(&[0.0, 0.0], &mut rng), Some(0) | Some(1)));
/// ```
#[must_use]
pub fn weighted_sample(weights: &[f64], rng: &mut impl Rng) -> Option<usize> {
    if weights.is_empty() {
        return None;
    }
    let total: f64 = weights.iter().sum();
    if total.is_finite() && total > 0.0 {
        // Cumulative scan: throw a dart at `[0, total)`.
        let mut dart = rng.random_range(0.0..total);
        for (i, &w) in weights.iter().enumerate() {
            if dart < w {
                return Some(i);
            }
            dart -= w;
        }
        Some(weights.len() - 1)
    } else {
        Some(rng.random_range(0..weights.len()))
    }
}

#[cfg(test)]
mod tests;
