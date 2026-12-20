//! Recommendation configuration: which texts are in play, and what a
//! relevant one looks like.
//!
//! Two layers, deliberately different in kind. **Set filters** (`Filter`) are
//! absolute: a category, language or id prefix either admits a text or does
//! not. **Criteria** ([`RowSet`], one [`RecoConfig`] profile per kind) are
//! never absolute: each is a slider (a target value) plus a [`Weight`]
//! (`off · advice · preference · requirement`), and distance from the target
//! only lowers a text's weight.
//! A criterion at `requirement` still cannot exclude anything — if every text
//! misses, the closest ones simply weigh most. That is what keeps a pick from
//! ever failing while some text survives the set filters.

pub mod sets;

use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub use sets::{TextSet, TextSets};

use crate::corpus::{Corpus, Kind, TextEntry};

/// Trial-window slider axis, in words: how much text one run shows.
pub const WINDOW_MIN: usize = 20;
/// Upper end of the trial-window slider axis.
pub const WINDOW_MAX: usize = 200;
/// Length slider axis, in words of practice text. The window and the
/// length share the 20–200 axis so both sliders read and move the same way.
pub const LENGTH_MIN: f64 = 20.0;
/// Upper end of the length slider axis.
pub const LENGTH_MAX: f64 = 200.0;
/// Difficulty slider axis, in average characters per word.
pub const DIFFICULTY_MIN: f64 = 3.0;
/// Upper end of the difficulty slider axis.
pub const DIFFICULTY_MAX: f64 = 9.0;
/// Length falloff width as a fraction of the target (so a 100-word target
/// forgives roughly as much as a 20-word target is tight about).
pub const LENGTH_SPAN_RATIO: f64 = 0.5;
/// Minimum length falloff width, so a tiny target still forgives a little.
pub const LENGTH_SPAN_MIN: f64 = 10.0;
/// Difficulty falloff width, in characters per word.
pub const DIFFICULTY_SPAN: f64 = 1.0;
/// How hard a `requirement` row punishes a far miss: a text with no
/// closeness at all keeps `1 - REQUIRE_DAMP` — a twentieth — of its weight.
/// Soft, so a pool of only far texts still yields a pick, but decisive: one
/// hit outweighs twenty equally cold far misses. (Owner ruling 2026-12-17,
/// after a `requirement` length of 20 words kept offering 200+-word slices:
/// the additive term alone loses to the sheer mass of mediocre candidates
/// under proportional sampling.)
pub const REQUIRE_DAMP: f64 = 0.95;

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
    /// A strong want: clearly heavier than a preference, one step short of
    /// a requirement.
    Priority,
    /// Near-mandatory: the largest weight, and still soft — a text that
    /// misses every requirement is dampened by [`REQUIRE_DAMP`], so it
    /// outranks no text that hits one, but is picked when nothing else
    /// exists.
    Requirement,
}

impl Weight {
    /// How many stops the ladder has — the width the configuration screen
    /// draws its segmented gauge with.
    pub const STOPS: usize = 5;
    /// Segments a relevance indicator draws: one per stop that can
    /// contribute, so [`Weight::Off`] shows an empty bar and
    /// [`Weight::Requirement`] a **full** one — never an unreachable last
    /// cell (owner ruling, 2026-12-17).
    pub const SEGMENTS: usize = Self::STOPS - 1;
    /// Additive weight of [`Weight::Advice`].
    pub const ADVICE: f64 = 0.5;
    /// Additive weight of [`Weight::Preference`] — one base weight.
    pub const PREFERENCE: f64 = 1.0;
    /// Additive weight of [`Weight::Priority`].
    pub const PRIORITY: f64 = 1.75;
    /// Additive weight of [`Weight::Requirement`].
    pub const REQUIREMENT: f64 = 2.5;

    /// The number this stop contributes to a score.
    #[must_use]
    pub const fn value(self) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Advice => Self::ADVICE,
            Self::Preference => Self::PREFERENCE,
            Self::Priority => Self::PRIORITY,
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
            Self::Priority => "priority",
            Self::Requirement => "requirement",
        }
    }

    /// Whether this stop contributes anything.
    #[must_use]
    pub const fn is_on(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Where this stop sits on the ladder, [`Weight::Off`] first — the number
    /// of segments a gauge fills to show it.
    ///
    /// ```
    /// # use typetrainer_core::select::Weight;
    /// assert_eq!(Weight::Off.stop(), 0);
    /// assert_eq!(Weight::Preference.stop(), 2);
    /// assert_eq!(Weight::Priority.stop(), 3);
    /// assert_eq!(
    ///     Weight::Requirement.stop(),
    ///     Weight::SEGMENTS,
    ///     "requirement fills the indicator"
    /// );
    /// ```
    #[must_use]
    pub const fn stop(self) -> usize {
        match self {
            Self::Off => 0,
            Self::Advice => 1,
            Self::Preference => 2,
            Self::Priority => 3,
            Self::Requirement => 4,
        }
    }

    /// Next stop up, wrapping — `↑` in the configuration screen.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Advice,
            Self::Advice => Self::Preference,
            Self::Preference => Self::Priority,
            Self::Priority => Self::Requirement,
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
            Self::Priority => Self::Preference,
            Self::Requirement => Self::Priority,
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
/// which is harmless: [`RowSet::shape_score`] adds the terms onto a base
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
#[derive(Debug, Clone, Copy, Default, PartialEq)]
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

    /// The multiplier a text pays on this row's account: `1.0` on a hit and
    /// for every weight below [`Weight::Requirement`] — only a requirement
    /// punishes a miss, and even a total miss keeps
    /// `1 - REQUIRE_DAMP` of its weight, graded by the same [`falloff`]
    /// shape the row adds with.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, Weight, REQUIRE_DAMP};
    /// let req = Dial {
    ///     weight: Weight::Requirement,
    ///     target: 20.0,
    /// };
    /// assert_eq!(req.damp(20.0, 10.0), 1.0, "a hit pays nothing");
    /// assert!((req.damp(4000.0, 10.0) - (1.0 - REQUIRE_DAMP)).abs() < 1e-12);
    /// let pref = Dial {
    ///     weight: Weight::Preference,
    ///     ..req
    /// };
    /// assert_eq!(pref.damp(4000.0, 10.0), 1.0, "only a requirement damps");
    /// ```
    #[must_use]
    pub fn damp(&self, value: f64, span: f64) -> f64 {
        if self.weight == Weight::Requirement {
            1.0 - REQUIRE_DAMP * (1.0 - falloff(value, self.target, span))
        } else {
            1.0
        }
    }
}

/// What a relevant text of **one kind** looks like: the five criteria the
/// configuration screen tunes, four of which start off (the two
/// model-driven ones start on, so a fresh user still gets a
/// weakness-driven pick). [`RecoConfig`] keeps one row set per kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowSet {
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

impl RowSet {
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
    /// weighted falloff of the two shape criteria, times the requirement
    /// damper [`Self::shape_damp`]. `1` when both are off, so an untouched
    /// configuration weights every text alike.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RowSet, Weight};
    /// let cfg = RowSet {
    ///     length: Dial {
    ///         weight: Weight::Preference,
    ///         target: 60.0,
    ///     },
    ///     ..RowSet::default()
    /// };
    /// let on_target = cfg.shape_score(60, 4.0);
    /// let far = cfg.shape_score(4000, 4.0);
    /// assert!(on_target > far, "a 4000-word run misses a 60-word target");
    /// assert_eq!(far, 1.0, "a *preference* miss stops at the neutral base");
    /// assert_eq!(RowSet::default().shape_score(4000, 9.0), 1.0);
    /// let req = RowSet {
    ///     length: Dial {
    ///         weight: Weight::Requirement,
    ///         target: 60.0,
    ///     },
    ///     ..RowSet::default()
    /// };
    /// assert!(
    ///     req.shape_score(4000, 4.0) < 1.0,
    ///     "a requirement miss falls below the base — dampened"
    /// );
    /// ```
    #[must_use]
    pub fn shape_score(&self, words: usize, avg_word_len: f64) -> f64 {
        let (length, difficulty) = self.shape_terms(words, avg_word_len);
        self.shape_damp(words, avg_word_len) * (1.0 + length + difficulty)
    }

    /// The same score split by row: the `length` and `difficulty` terms
    /// (each `weight · falloff`, `0` while that row is off), whose sum is
    /// [`RowSet::shape_score`] minus its neutral base. The why-line needs
    /// them apart to name the criterion that moved a pick.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RowSet, Weight};
    /// let cfg = RowSet {
    ///     length: Dial {
    ///         weight: Weight::Advice,
    ///         target: 60.0,
    ///     },
    ///     ..RowSet::default()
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

    /// The requirement damper for one text: [`Dial::damp`] over the two
    /// shape rows, so only rows set to [`Weight::Requirement`] bite and a
    /// text missing both pays both. It multiplies
    /// [`RowSet::shape_score`] here and the stats scorer's metric there
    /// (through [`crate`]'s candidate weight), which is what makes a
    /// `requirement` decisive instead of merely loud.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RowSet, Weight, REQUIRE_DAMP};
    /// let cfg = RowSet {
    ///     length: Dial {
    ///         weight: Weight::Requirement,
    ///         target: 20.0,
    ///     },
    ///     ..RowSet::default()
    /// };
    /// assert_eq!(cfg.shape_damp(20, 4.0), 1.0, "a hit on the only req row");
    /// assert!(
    ///     (cfg.shape_damp(200, 4.0) - (1.0 - REQUIRE_DAMP)).abs() < 1e-12,
    ///     "200 words against a 20-word requirement is a far miss"
    /// );
    /// ```
    #[must_use]
    pub fn shape_damp(&self, words: usize, avg_word_len: f64) -> f64 {
        let length = Dial {
            target: self.length_target(),
            ..self.length
        };
        let difficulty = Dial {
            target: self.difficulty_target(),
            ..self.difficulty
        };
        length.damp(words as f64, Self::length_span(length.target))
            * difficulty.damp(avg_word_len, DIFFICULTY_SPAN)
    }

    /// How long a practice run to offer: the length slider while it is on,
    /// otherwise the trial window.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the clamped target is a word count inside 20..=200"
    )]
    pub fn slice_budget(&self, window_words: usize) -> usize {
        if self.length.weight.is_on() {
            self.length_target().round() as usize
        } else {
            window_words.max(1)
        }
    }

    /// Bring slider targets back onto their axes. A file written under an
    /// older, wider range loads sane: a target out of range clamps, nothing
    /// errors.
    pub fn clamp_axes(&mut self) {
        self.length.target = self.length.target.clamp(LENGTH_MIN, LENGTH_MAX);
        self.difficulty.target = self.difficulty.target.clamp(DIFFICULTY_MIN, DIFFICULTY_MAX);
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

impl Default for RowSet {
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

/// One saved criterion: its weight, plus the target for the rows that have
/// one. The model-measured rows are saved weight-only, so the file never
/// shows a number the trainer ignores.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedRow {
    weight: Weight,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<f64>,
}

/// One profile's five rows, as the file spells them — the object under
/// `profiles.prose` / `profiles.code`, and (flattened to the top level) the
/// whole body of a v1 file.
#[derive(Debug, Clone, Copy, Serialize)]
struct SavedSet {
    length: SavedRow,
    difficulty: SavedRow,
    weakness: SavedRow,
    speed: SavedRow,
    novelty: SavedRow,
}

impl From<&RowSet> for SavedSet {
    fn from(rows: &RowSet) -> Self {
        let shape = |dial: Dial| SavedRow {
            weight: dial.weight,
            target: Some(dial.target),
        };
        let model = |dial: Dial| SavedRow {
            weight: dial.weight,
            target: None,
        };
        Self {
            length: shape(rows.length),
            difficulty: shape(rows.difficulty),
            weakness: model(rows.weakness),
            speed: model(rows.speed),
            novelty: model(rows.novelty),
        }
    }
}

/// The two profiles side by side in the file.
#[derive(Debug, Clone, Copy, Serialize)]
struct SavedProfiles {
    prose: SavedSet,
    code: SavedSet,
}

/// The current [`Settings`] file (v3):
///
/// ```json
/// {"v":3,"profiles":{"prose":{"length":{"weight":"off","target":60}, …},
///                    "code":{ … }},
///  "sources":{"languages":["en"],"categories":["songs"]},
///  "sets":[{"name":"winter","nodes":["songs/en"]}],"active":"winter"}
/// ```
///
/// A separate type rather than the config's own derives, so the model rows
/// can omit their target, and so the two sets members (plan
/// `improved-config`) can stay out of the file while no set exists — a v2
/// reader then sees exactly the file it would have written. Reading is *not*
/// this type's job: the reader works on the raw JSON value, which is how it
/// can offer every shape — the flat v1 rows, the v2 `profiles` object, the
/// v3 sets — without `v` ever deciding. A missing row means the built-in
/// default; an unknown key, a broken row or a newer version are ignored.
#[derive(Debug, Clone, Serialize)]
struct Saved {
    v: u32,
    profiles: SavedProfiles,
    #[serde(skip_serializing_if = "Sources::is_all")]
    sources: Sources,
    /// The user's text sets; empty until one is made (and `default` is
    /// never among them), so the section vanishes from a sets-free file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sets: Vec<TextSet>,
    /// Which set gates the pool; left out while `default` gates nothing.
    #[serde(skip_serializing_if = "active_is_default")]
    active: String,
}

/// Whether an `active` name is the reserved implicit one, for the writer's
/// `skip_serializing_if`: the file only names a set when a gate is up.
fn active_is_default(name: &str) -> bool {
    name == TextSets::DEFAULT
}

impl From<RecoConfig> for Saved {
    fn from(cfg: RecoConfig) -> Self {
        Self {
            v: RecoConfig::FILE_VERSION,
            profiles: SavedProfiles {
                prose: SavedSet::from(&cfg.prose),
                code: SavedSet::from(&cfg.code),
            },
            sources: Sources::default(),
            sets: Vec::new(),
            active: TextSets::DEFAULT.to_owned(),
        }
    }
}

impl From<&Settings> for Saved {
    fn from(settings: &Settings) -> Self {
        Self {
            sources: settings.sources.clone(),
            sets: settings.sets.sets.clone(),
            active: settings.sets.active.clone(),
            ..Self::from(settings.config)
        }
    }
}

/// One saved profile, tolerantly: every row that is absent, malformed or
/// built on an unknown weight name falls back to its default, and the two
/// sliders clamp onto their axes.
fn read_set(obj: Option<&Value>) -> RowSet {
    let def = RowSet::default();
    let read = |name: &str, default: Dial, model: bool| -> Dial {
        obj.and_then(|o| o.get(name))
            .and_then(|v| serde_json::from_value::<SavedRow>(v.clone()).ok())
            .map_or(default, |row| Dial {
                weight: row.weight,
                // A model row has no target to restore: the model measures
                // it, so whatever the file says there is read past.
                target: if model {
                    default.target
                } else {
                    row.target.unwrap_or(default.target)
                },
            })
    };
    let mut set = RowSet {
        length: read("length", def.length, false),
        difficulty: read("difficulty", def.difficulty, false),
        weakness: read("weakness", def.weakness, true),
        speed: read("speed", def.speed, true),
        novelty: read("novelty", def.novelty, true),
    };
    set.clamp_axes();
    set
}

/// Read a settings document of any shape: a `profiles` object opens the
/// v2 reading, anything else is the flat v1 body — its rows are the prose
/// profile, and `code` gets the built-in defaults (the owner had no code
/// profile to have tuned). The `sources` section rides along with either,
/// and so do the v3 `sets`/`active` members (plan `improved-config`): a
/// file without them simply means "no sets, active `default`".
fn read_doc(doc: &Value) -> (RecoConfig, Sources, TextSets) {
    let config = match doc.get("profiles") {
        Some(profiles) => RecoConfig {
            prose: read_set(profiles.get("prose")),
            code: read_set(profiles.get("code")),
        },
        None => RecoConfig {
            prose: read_set(Some(doc)),
            code: RowSet::default(),
        },
    };
    let sources = doc
        .get("sources")
        .and_then(|s| serde_json::from_value::<Sources>(s.clone()).ok())
        .unwrap_or_default();
    let sets = doc
        .get("sets")
        .and_then(|s| serde_json::from_value::<Vec<TextSet>>(s.clone()).ok())
        .unwrap_or_default();
    let active = doc
        .get("active")
        .and_then(Value::as_str)
        .unwrap_or(TextSets::DEFAULT)
        .to_owned();
    (config, sources, TextSets { sets, active }.sanitized())
}

/// The criteria the configuration screen tunes, **one row set per kind**:
/// prose and code fail under the fingers differently, so each candidate is
/// scored against its kind's profile (`plans/source-selection.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RecoConfig {
    /// Rows for ordinary human-language texts.
    pub prose: RowSet,
    /// Rows for source code.
    pub code: RowSet,
}

impl RecoConfig {
    /// Format version written into the saved settings. Readers do not branch
    /// on it — the presence of a `profiles` object decides the shape — but a
    /// human opening the file sees what was written. v2 added the `sources`
    /// section, v3 the `sets`/`active` members (plan `improved-config`).
    pub const FILE_VERSION: u32 = 3;

    /// The profile a text of this kind is scored against.
    #[must_use]
    pub const fn for_kind(self, kind: Kind) -> RowSet {
        match kind {
            Kind::Prose => self.prose,
            Kind::Code => self.code,
        }
    }

    /// The slot a profile is committed back into.
    pub fn for_kind_mut(&mut self, kind: Kind) -> &mut RowSet {
        match kind {
            Kind::Prose => &mut self.prose,
            Kind::Code => &mut self.code,
        }
    }

    /// One row set for both kinds: a configuration that does not tell
    /// prose from code — what a fresh user has, and what a v1 file leaves
    /// the untouched kind to be.
    #[must_use]
    pub const fn same(rows: RowSet) -> Self {
        Self {
            prose: rows,
            code: rows,
        }
    }

    /// Bring both profiles' slider targets back onto their axes.
    pub fn clamp_axes(&mut self) {
        self.prose.clamp_axes();
        self.code.clamp_axes();
    }

    /// One line for the config screen and the manual: the shared summary
    /// while both kinds are tuned the same, `prose … · code …` once they
    /// diverge. Empty text means history alone.
    #[must_use]
    pub fn summary(&self) -> String {
        if self.prose == self.code {
            return self.prose.summary();
        }
        let side = |label: &str, rows: &RowSet| {
            let rows = rows.summary();
            if rows.is_empty() {
                format!("{label} history")
            } else {
                format!("{label} {rows}")
            }
        };
        format!(
            "{} · {}",
            side("prose", &self.prose),
            side("code", &self.code)
        )
    }

    /// Read saved settings. Tolerant by design — every row and section has a
    /// default, and both file shapes load: the flat v1 body becomes the
    /// prose profile (`code` stays built-in defaults), a v2 `profiles`
    /// object fills both, and half a file applies exactly the half it holds.
    ///
    /// ```
    /// # use typetrainer_core::select::{RecoConfig, Weight};
    /// let v1 = RecoConfig::from_json(r#"{"v":1,"novelty":{"weight":"advice"}}"#)
    ///     .expect("a v1 row is a whole file");
    /// assert_eq!(v1.prose.novelty.weight, Weight::Advice);
    /// assert_eq!(v1.code, RecoConfig::default().code, "code defaulted");
    /// let v2 = RecoConfig::from_json(
    ///     r#"{"v":2,"profiles":{"code":{"length":{"weight":"requirement","target":40}}}}"#,
    /// )
    /// .expect("half a v2 file half-applies");
    /// assert_eq!(v2.code.length.weight, Weight::Requirement);
    /// assert_eq!(v2.prose, RecoConfig::default().prose);
    /// ```
    ///
    /// # Errors
    ///
    /// [`serde_json::Error`] when `src` is not JSON at all — the caller shows
    /// the note and practices on the defaults.
    pub fn from_json(src: &str) -> Result<Self, serde_json::Error> {
        let doc: Value = serde_json::from_str(src)?;
        Ok(read_doc(&doc).0)
    }

    /// Render the profiles for disk, pretty-printed: the file is meant to be
    /// read and hand-edited.
    ///
    /// ```
    /// # use typetrainer_core::select::{Dial, RecoConfig, RowSet, Weight};
    /// let cfg = RecoConfig {
    ///     code: RowSet {
    ///         novelty: Dial {
    ///             weight: Weight::Requirement,
    ///             target: 0.0,
    ///         },
    ///         ..RowSet::default()
    ///     },
    ///     ..RecoConfig::default()
    /// };
    /// let text = cfg.to_json().expect("names and numbers");
    /// assert_eq!(RecoConfig::from_json(&text).expect("round trip"), cfg);
    /// ```
    ///
    /// # Errors
    ///
    /// [`serde_json::Error`] if the configuration cannot be written as JSON;
    /// its fields are enum names and numbers, so in practice it does not fail.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&Saved::from(*self))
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
    /// The active text set's node paths (plan `improved-config`): a text
    /// survives only if one of them covers its id, exactly as
    /// [`TextSet::contains`] counts. Empty gates nothing — the implicit
    /// `default` set, and every run started without one.
    pub set_nodes: Vec<String>,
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
        if !self.set_nodes.is_empty() && !self.set_nodes.iter().any(|n| sets::covers(n, id)) {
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

/// The pool selection the sources tab tunes, in its persisted form: which
/// languages and categories may be offered. An empty list means *all* —
/// exactly the contract the `--language`/`--category` CLI flags use — so
/// `Sources::default()` never excludes a text. The id-prefix include/exclude
/// lists stay CLI-only and are deliberately absent here.
///
/// ```
/// # use typetrainer_core::select::{Filter, Sources};
/// let sel = Sources {
///     languages: vec!["en".into()],
///     categories: vec![],
/// };
/// let mut filter = Filter::default();
/// sel.apply_to(&mut filter);
/// assert!(filter.languages.contains(&"en".to_owned()));
/// assert!(filter.categories.is_empty(), "untouched dimension stays open");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sources {
    /// Allowed languages; empty = all languages.
    pub languages: Vec<String>,
    /// Allowed categories; empty = all categories.
    pub categories: Vec<String>,
}

impl Sources {
    /// Whether the selection still offers every text.
    #[must_use]
    pub fn is_all(&self) -> bool {
        self.languages.is_empty() && self.categories.is_empty()
    }

    /// The selection that lives on `filter`: its two lists, nothing else.
    #[must_use]
    pub fn from_filter(filter: &Filter) -> Self {
        Self {
            languages: filter.languages.clone(),
            categories: filter.categories.clone(),
        }
    }

    /// This selection as a full [`Filter`] over the same id-prefix rules
    /// `base` carries — so counting corpus entries through it counts exactly
    /// what the tab's read-out counts. The active set's gate rides along
    /// too: what the recommender obeys is the gated pool.
    #[must_use]
    pub fn filter_over(&self, base: &Filter) -> Filter {
        Filter {
            categories: self.categories.clone(),
            languages: self.languages.clone(),
            include: base.include.clone(),
            exclude: base.exclude.clone(),
            set_nodes: base.set_nodes.clone(),
        }
    }

    /// Write the selection over `filter`'s language and category lists;
    /// the CLI-only id-prefix lists survive untouched.
    pub fn apply_to(&self, filter: &mut Filter) {
        filter.languages.clone_from(&self.languages);
        filter.categories.clone_from(&self.categories);
    }

    /// Drop values a selection cannot mean anything by: a dimension whose
    /// chips are *all* lit allows every text already, so it is stored empty
    /// — the same state the UI spells "all". Idempotent, per dimension.
    #[must_use]
    pub fn normalized(self, languages: &[&str], categories: &[&str]) -> Self {
        let strip = |chosen: Vec<String>, every: &[&str]| -> Vec<String> {
            if !every.is_empty() && every.iter().all(|v| chosen.iter().any(|c| c == v)) {
                Vec::new()
            } else {
                chosen
            }
        };
        Self {
            languages: strip(self.languages, languages),
            categories: strip(self.categories, categories),
        }
    }
}

/// Everything the app persists in `recommendation.json`: the criteria the
/// configuration screen tunes, the pool the sources chips tune, and the
/// named text sets the sets page tunes (plan `improved-config`). One type
/// because one file holds all three — each section simply rides along.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// The two per-kind profiles.
    pub config: RecoConfig,
    /// The pool selection.
    pub sources: Sources,
    /// The user's text sets and which one gates the pool.
    pub sets: TextSets,
}

impl Settings {
    /// Read a whole saved file, as tolerantly as [`RecoConfig::from_json`]:
    /// every row and section is defaulted, so a criteria-only file carries
    /// no selection and a selection-only file carries default criteria —
    /// in either file shape, and with or without the v3 sets.
    ///
    /// ```
    /// # use typetrainer_core::select::Settings;
    /// let s = Settings::from_json(r#"{"sources":{"languages":["de"]}}"#)
    ///     .expect("one section is a whole file");
    /// assert_eq!(s.sources.languages, ["de"]);
    /// assert!(s.config.to_json().is_ok(), "the criteria rode in as defaults");
    /// assert!(s.sets.is_default(), "a v2 file has no gate");
    /// ```
    ///
    /// # Errors
    ///
    /// [`serde_json::Error`] when `src` is not JSON at all.
    pub fn from_json(src: &str) -> Result<Self, serde_json::Error> {
        let doc: Value = serde_json::from_str(src)?;
        let (config, sources, sets) = read_doc(&doc);
        Ok(Self {
            config,
            sources,
            sets,
        })
    }

    /// Render the whole file. The `sources` section is omitted while nothing
    /// is selected and the two sets members while no set exists, so a plain
    /// criteria file keeps its old, minimal shape.
    ///
    /// ```
    /// # use typetrainer_core::select::{Settings, Sources, TextSet, TextSets};
    /// let s = Settings {
    ///     sources: Sources {
    ///         languages: vec!["en".into()],
    ///         categories: vec![],
    ///     },
    ///     sets: TextSets {
    ///         sets: vec![TextSet { name: "winter".into(), nodes: vec!["songs/en".into()] }],
    ///         active: "winter".into(),
    ///     },
    ///     ..Settings::default()
    /// };
    /// let text = s.to_json().expect("plain names and numbers");
    /// assert_eq!(Settings::from_json(&text).expect("round trip"), s);
    /// ```
    ///
    /// # Errors
    ///
    /// [`serde_json::Error`] if the settings cannot be written as JSON;
    /// in practice it does not fail.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&Saved::from(self))
    }
}

/// Pick one corpus entry: absolute filters, then weighted sampling of the
/// survivors with `rng` (sampling *with* replacement — a text can repeat).
///
/// Weights are each survivor's kind profile run through
/// [`RowSet::shape_score`] ([`RecoConfig::for_kind`]): the model-driven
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
        .map(|entry| {
            config
                .for_kind(entry.meta.kind())
                .shape_score(entry.word_count, entry.avg_word_len)
        })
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
