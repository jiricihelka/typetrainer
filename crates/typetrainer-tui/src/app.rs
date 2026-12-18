//! Application state: owns the corpus, filters, current trial and session,
//! and routes keys/ticks into them. Rendering never mutates state (`ui.rs`).

use rand::SeedableRng;
use rand::rngs::SmallRng;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::corpus::{Corpus, Kind};
use typetrainer_core::engine::Session;
use typetrainer_core::select::{
    DIFFICULTY_MAX, DIFFICULTY_MIN, Filter, LENGTH_MAX, LENGTH_MIN, RecoConfig, RowSet, Settings,
    Sources, WINDOW_MAX, WINDOW_MIN, Weight, select, weighted_sample,
};
use typetrainer_core::trial::{self, Slice, Trial, TrialMode};
use typetrainer_stats::history::{Attempt, KeyRecord};
use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::model::Model;
use typetrainer_stats::score::{
    self, Candidate, Prefs, TextHistory, TextSituations, band_chars, dominant_factor,
    selection_weights,
};
use typetrainer_stats::series::{self, DEFAULT_SPAN};
use typetrainer_stats::tunables::Tunables;

use crate::persist;
use crate::ui::theme::Theme;

/// Which modal panel (if any) is on top of the current screen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// No panel open.
    #[default]
    None,
    /// The recommendation configuration screen (`f` from the config screen).
    Reco,
}

/// The tab shell: what the tab bar shows and what the keyboard means while it
/// is up. `Esc` returns to `Practice` from any of them, and the session clock
/// is paused on every tab but `Practice`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Practice: only typing, backspace, and `Esc` (to config) do anything.
    #[default]
    Practice,
    /// Config: hotkeys for text/mode/restart/configuration, the run's identity.
    Config,
    /// Stats: the headline EWPM, the language it was typed in, the year of
    /// runs and a replay of any one of them. `s` from anywhere lands here.
    Stats,
    /// Help: how to read the screens — colours, free editing, the finish gate,
    /// the whole key map (the app's only user manual, per root `AGENTS.md`).
    Help,
}

impl Screen {
    /// The tabs, left to right in the tab bar.
    pub const TABS: [Self; 4] = [Self::Practice, Self::Config, Self::Stats, Self::Help];

    /// The tab's word in the tab bar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Practice => "practice",
            Self::Config => "config",
            Self::Stats => "stats",
            Self::Help => "help",
        }
    }

    /// Where this tab sits in [`Screen::TABS`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Practice => 0,
            Self::Config => 1,
            Self::Stats => 2,
            Self::Help => 3,
        }
    }

    /// `Tab` / `Shift-Tab`: the next or previous tab, wrapping at both ends.
    #[must_use]
    pub const fn shifted(self, forward: bool) -> Self {
        let len = Self::TABS.len();
        Self::TABS[(self.index() + if forward { 1 } else { len - 1 }) % len]
    }
}

/// The Stats selector's first row: every language at once. Not a language
/// segment, so it can never collide with a real one (`series::languages`
/// buckets nameless ids under [`typetrainer_stats::series::NO_LANGUAGE`]).
pub const ALL_LANG: &str = "all";

/// One day / one year, in the seconds the attempt log stores.
pub(crate) const DAY_SECS: i64 = 86_400;
pub(crate) const YEAR_SECS: i64 = 365 * DAY_SECS;

/// Round window sizes (days) the chart axis snaps up to — `1` so a fresh
/// log stretches to a day, `365` capping it at a year.
const WINDOW_DAYS: [i64; 10] = [1, 2, 3, 7, 14, 30, 60, 90, 182, 365];

/// The chart's window `(from, until)` for a log spanning `oldest..=until`:
/// **up to a year**, but stretched down to the data's own span when the
/// data is younger (owner: "if not enough data is available, stretch the
/// time axis") — one hour-old runs fill the screen with hours instead of
/// 364 empty days. The span is padded up to the next round step
/// ([`WINDOW_DAYS`]) so the axis ends on a tick worth naming.
fn chart_window(oldest: i64, until: i64) -> (i64, i64) {
    let span = (until - oldest).clamp(DAY_SECS, YEAR_SECS);
    let padded = WINDOW_DAYS
        .iter()
        .map(|days| days * DAY_SECS)
        .find(|&unit| unit >= span)
        .unwrap_or(YEAR_SECS);
    (until - padded, until)
}

/// What a mouse press on the Stats tab was aimed at, already resolved to a
/// row of the app's own lists by [`crate::ui::stats_hit`]: the geometry
/// lives with the renderer, the meaning lives here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The selector column's row `n` — at the root the language list
    /// (`0` is [`ALL_LANG`], the last row is `texts`); in the drill-down,
    /// that level's list.
    Language(usize),
    /// The run list's row `n` of the window it is showing.
    Run(usize),
    /// The escape strip's crumb `n` (`0` is `All runs`).
    Crumb(usize),
    /// The run menu's item `n` while the menu is up.
    MenuItem(usize),
    /// A press anywhere else while the run menu floats — it pops the menu.
    MenuOutside,
    /// Border, chart: nothing to act on.
    Nothing,
}

/// One level of the Stats drill-down (plan `improved-statistics` round 2,
/// owner: "a similar screen to the language one" at every depth). The
/// level *scopes* the chart and the run list to its runs; its selector
/// column shows the level below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeLevel {
    /// The categories of the whole log (`books`, `songs`, …) — entered
    /// from the root's `texts` row.
    Categories,
    /// The languages typed in category `c`.
    Category {
        /// The category name (first `id` segment).
        c: String,
    },
    /// The texts typed in language `l` of category `c`.
    CategoryLanguage {
        /// The category name.
        c: String,
        /// The language name (second `id` segment).
        l: String,
    },
    /// All runs of one text — the run menu's "text info", and the page
    /// "slice info" focuses by selecting one of the text's slice rows.
    /// The layer's `selected` picks the row: row 0 is the text itself
    /// (every run of it), row `k > 0` the `k`th practiced slice (runs
    /// overlapping it). Switching rows switches the view.
    Text {
        /// The corpus id.
        id: String,
    },
}

/// One layer of the Stats navigation stack (`App::nav`). The top layer is
/// what the screen shows; `Esc` pops **exactly one** layer and returns to
/// the option below (owner: "all the menu navigation should be stack
/// based and esc should pop one layer").
#[derive(Debug, Clone)]
pub enum Layer {
    /// A drill-down level; `selected` is its selector column's highlight.
    Tree {
        /// The level, which also scopes the chart and the runs.
        level: TreeLevel,
        /// The highlighted selector row within this level.
        selected: usize,
    },
    /// The run menu: an actions popup floating above one run. The run is
    /// matched by id and timestamp, because the scoped list can re-sort
    /// underneath the menu — a run that scrolled out retires the menu.
    Menu {
        /// The run's corpus id.
        text_id: String,
        /// The run's finish time — together with `text_id`, its identity.
        finished_at: i64,
        /// The highlighted item into [`MENU_ITEMS`].
        item: usize,
    },
    /// The keystroke replay (a leaf view; the stack keeps what opened it).
    Replay(Replay),
    /// The text shown plainly — all of it, or with the run's slice
    /// highlighted (the run menu's "show text" / "show slice").
    Viewer {
        /// The corpus id whose text is displayed.
        text_id: String,
        /// The text, resolved when the layer was pushed. `None` = the
        /// text is no longer installed, which the viewer says out loud.
        text: Option<String>,
        /// The text's metadata, resolved with it — author, year, licence,
        /// kind, tags — shown as the viewer's header line.
        meta: Option<typetrainer_core::corpus::Metadata>,
        /// The highlighted `(start, len)`; `None` = the whole text.
        slice: Option<(usize, usize)>,
        /// The first visible line of the wrapped text.
        scroll: u16,
    },
}

/// The run menu's actions, in order (owner round 2: replay is *one* of
/// them, next to the two info screens and the two plain views).
pub const MENU_ITEMS: [&str; 5] = [
    "replay",
    "text info",
    "slice info",
    "show text",
    "show slice",
];

/// One row of the Stats selector column — its shape follows the active
/// layer: the root offers languages and the way into the tree, each tree
/// level offers the level below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectorRow {
    /// The root's `all` pseudo-row.
    All,
    /// The root's language row (only at the root).
    Lang(String),
    /// The root's `texts` row: enters the drill-down.
    Texts,
    /// A category row (under `Categories`).
    Category(String),
    /// A language-within-a-category row.
    Language(String),
    /// A text row, by whole id.
    Text(String),
    /// A slice row `(start, len)` of the current text.
    Slice(usize, usize),
}

/// One character of a replayed slice at the playback time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Played {
    /// The hands had not reached it yet (or never touched it).
    Pending,
    /// The expected character was hit there.
    Right,
    /// The last keystroke there was a miss: shows what was pressed.
    Wrong(char),
}

/// The rates `+`/`-` walk: half speed to eight times. A ten-minute run at
/// 1× is why the fast end exists; learning the rhythm wants the slow end.
pub const SPEEDS: [f64; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];

/// A finished run, played back. The recorded keystrokes unroll against a
/// clock the event loop feeds — `Session` is not involved, nothing is
/// typed, and a replay is never recorded (owner: re-typing is a later,
/// separate feature).
#[derive(Debug, Clone)]
pub struct Replay {
    /// The corpus id it was typed in, named on the panel even when the
    /// text itself is gone.
    pub text_id: String,
    /// The practiced slice, resolved from the corpus. `None` = that text is
    /// no longer installed, which the viewer says instead of crashing.
    pub text: Option<String>,
    /// Playback rate: 1.0 is the speed the run was typed at.
    pub speed: f64,
    /// Whether the clock advances on each frame.
    pub playing: bool,
    /// Whole-text index the slice starts at; keylog positions map onto it
    /// by subtracting this.
    start: usize,
    /// The recording, oldest keystroke first.
    keys: Vec<KeyRecord>,
    /// Seconds of the recording played so far.
    t: f64,
}

impl Replay {
    /// A replay of a stored attempt; `text` is the slice it practiced
    /// (`None` when the corpus no longer carries the text).
    #[must_use]
    pub fn new(attempt: &Attempt, text: Option<String>) -> Self {
        Self {
            text_id: attempt.text_id.clone(),
            text,
            speed: 1.0,
            playing: true,
            start: attempt.start,
            keys: attempt.keys.clone(),
            t: 0.0,
        }
    }

    /// The recording's length: its last keystroke.
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.keys.iter().map(|key| key.at).fold(0.0, f64::max)
    }

    /// Seconds played so far.
    #[must_use]
    pub fn at(&self) -> f64 {
        self.t
    }

    /// Advance the recording by `dt` real seconds at the current rate, and
    /// stop at the end so the last frame is the finished run.
    pub fn tick(&mut self, dt: f64) {
        if !self.playing {
            return;
        }
        let end = self.duration();
        self.t = (self.t + dt * self.speed).min(end);
        self.playing = self.t < end;
    }

    /// `Space`: play or pause. At the end it restarts — the run is over, so
    /// the only thing left to do is watch it again.
    pub fn toggle(&mut self) {
        if !self.playing && self.t >= self.duration() {
            self.t = 0.0;
        }
        self.playing = !self.playing;
    }

    /// `+` / `-`: one step along [`SPEEDS`], clamped at both ends.
    pub fn change_speed(&mut self, faster: bool) {
        let here = SPEEDS
            .iter()
            .position(|rate| (rate - self.speed).abs() < f64::EPSILON)
            .unwrap_or(1);
        let next = if faster {
            here + 1
        } else {
            here.saturating_sub(1)
        };
        self.speed = SPEEDS[next.min(SPEEDS.len() - 1)];
    }

    /// `End`: the finished run, paused.
    pub fn jump_end(&mut self) {
        self.t = self.duration();
        self.playing = false;
    }

    /// The slice as it stood at `t`. A later keystroke at the same position
    /// overwrites an earlier one, so a corrected miss shows its fix — the
    /// rule the practice screen follows, read off the log instead of a live
    /// engine.
    #[must_use]
    pub fn played(&self) -> Vec<Played> {
        let Some(text) = &self.text else {
            return Vec::new();
        };
        let mut cells = vec![Played::Pending; text.chars().count()];
        for key in self.keys.iter().take_while(|key| key.at <= self.t) {
            let Some(relative) = key.pos.checked_sub(self.start) else {
                continue;
            };
            if let Some(cell) = cells.get_mut(relative) {
                *cell = match key.typed {
                    Some(typed) if !key.ok => Played::Wrong(typed),
                    _ => Played::Right,
                };
            }
        }
        cells
    }

    /// Where the hands go next: the expected position of the first
    /// keystroke after `t` in slice coordinates (`None` once the recording
    /// has run out).
    #[must_use]
    pub fn cursor(&self) -> Option<usize> {
        self.keys
            .iter()
            .find(|key| key.at > self.t)
            .and_then(|key| key.pos.checked_sub(self.start))
    }
}

/// Which half of the configuration overlay the keyboard is on: the gauge
/// rows or the source chips. `Tab` walks between the two, mirroring the
/// tab bar above.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DraftPanel {
    /// The window row and the five criteria gauges.
    #[default]
    Criteria,
    /// The language and category chips selecting the pool.
    Sources,
}

impl DraftPanel {
    /// The panels, left to right in the overlay's mini tab row.
    pub const PANELS: [Self; 2] = [Self::Criteria, Self::Sources];

    /// The panel's word in the mini tab row.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Criteria => "criteria",
            Self::Sources => "sources",
        }
    }

    /// `Tab` / `Shift-Tab` inside the overlay: the next or previous panel.
    #[must_use]
    pub const fn shifted(self, forward: bool) -> Self {
        let i = match self {
            Self::Criteria => 0,
            Self::Sources => 1,
        };
        Self::PANELS[(i + if forward { 1 } else { 0 }) % Self::PANELS.len()]
    }
}

/// The chip universe of the sources panel, as [`App::source_chips`] builds
/// it: tallied `(value, entry count)` with zero-count entries for selected
/// values the corpus no longer holds. Owned so a panel draw or a key
/// handler can hold it while it edits the draft.
#[derive(Debug, Default)]
pub struct SourceChips {
    /// Language chips, busiest first.
    pub languages: Vec<(String, usize)>,
    /// Category chips, busiest first.
    pub categories: Vec<(String, usize)>,
}

/// Editing state behind the configuration screen; committed on `Esc`.
/// The screen tunes **one kind's profile** at a time — [`Draft::kind`]
/// says which — and `k` flips to the other, both drafts riding along; a
/// commit writes [`Draft::rows`] and [`Draft::other`] back into their
/// slots of [`App::config`].
#[derive(Debug, Clone)]
pub struct Draft {
    /// Draft window size in words — row 0, a trial parameter with no weight.
    pub window_words: usize,
    /// The five criteria of the kind being tuned, as drafted.
    pub rows: RowSet,
    /// Which kind's profile the rows belong to.
    pub kind: Kind,
    /// The *other* kind's rows, held live so `k` can flip back and forth
    /// without losing edits; `Esc` commits both slots.
    pub other: RowSet,
    /// The language/category chips being toggled on the sources panel.
    pub sources: Sources,
    /// Which half of the overlay the keys belong to.
    pub panel: DraftPanel,
    /// The cursor on the sources panel: an index into [`App::source_chips`]
    /// flattened languages-first.
    pub chip: usize,
    /// Which row the cursor is on: 0 is the window, 1..=5 the criteria in
    /// [`RowSet::rows`] order.
    pub row: usize,
    /// Whether the row under the cursor is *selected* — `enter` toggles it,
    /// and only a selected row answers the arrows: `↑`/`↓` move its
    /// relevance, `←`/`→` its slider. Unselected, the arrows walk the cursor.
    pub edit: bool,
}

/// Consecutive shifted-letter misses that suggest the user has Caps Lock
/// on (raw-mode terminals expose no real caps state, hence the heuristic).
const CAPS_STREAK: u32 = 3;

/// One plain `←`/`→` on the window and length sliders, in words: one
/// character of the bar — the 20–200 axis over a bar of about that width —
/// rounded to a nice number; `shift` a fifth of one, `ctrl` three.
fn words_step(mods: KeyModifiers) -> u32 {
    if mods.intersects(KeyModifiers::SHIFT) {
        2
    } else if mods.intersects(KeyModifiers::CONTROL) {
        30
    } else {
        10
    }
}

/// The same bar arithmetic on the difficulty axis (3–9 characters per
/// word): one plain step is half a character, `shift` a fifth of that and
/// `ctrl` three steps.
fn difficulty_step(mods: KeyModifiers) -> f64 {
    if mods.intersects(KeyModifiers::SHIFT) {
        0.1
    } else if mods.intersects(KeyModifiers::CONTROL) {
        1.5
    } else {
        0.5
    }
}

/// One-line explanation of why the recommender chose the current trial
/// (shown on the results screen when selection ran through the model).
#[derive(Debug, Clone)]
pub struct WhyLine {
    /// Criterion that carried the winning slice (`length`, `difficulty`,
    /// `weakness`, `speed`, `novelty`, `settling`, `even`).
    pub factor: &'static str,
    /// The kind the winning slice belongs to — named in the line when the
    /// pool mixed prose and code, so `code · weakness` reads unambiguously.
    pub kind: Kind,
    /// Rank of the chosen slice by metric **within its kind**
    /// (1 = strongest): the slice was scored against that kind's profile,
    /// so only its kind-mates are the competition worth naming.
    pub rank: usize,
    /// Candidates scored within the winner's kind.
    pub of: usize,
    /// Char offset of the chosen slice in the full text.
    pub start: usize,
    /// Char length of the chosen slice.
    pub len: usize,
}

pub struct App {
    pub corpus: Corpus,
    pub filter: Filter,
    /// The chosen pool (the committed half of what the sources panel
    /// toggles): `filter`'s language and category lists always mirror it,
    /// while the CLI's id-prefix lists stay untouched by the tab.
    pub sources: Sources,
    /// What the user wants the next pick to look like (the committed half
    /// of [`App::draft`]); `f` edits a draft of it.
    pub config: RecoConfig,
    pub window_words: usize,
    pub mode: TrialMode,
    pub trial: Trial,
    pub session: Session,
    pub overlay: Overlay,
    pub screen: Screen,
    pub draft: Draft,
    /// Ids of previous texts, newest last (`F3` walks back).
    pub history: Vec<String>,
    /// The persisted attempt log loaded at startup (empty for a fresh
    /// user); the stats views and recommender consume it.
    pub attempts: Vec<Attempt>,
    /// The active profile name (plan `profiles`) — `default` unless `-p`
    /// said otherwise. Set once in `main`; the help panel names it when
    /// it is not the default.
    pub profile: String,
    /// One-line store warning (unreadable log, failed append, …) shown in
    /// the footer; set once at startup and on write failures.
    pub warning: Option<String>,
    /// Which row of the root selector the Stats tab reports: an index into
    /// [`App::selector_rows`], so `0` is the `all` pseudo-row and the last
    /// is `texts`. Ignored while the drill-down has its own selection.
    pub stats_lang: usize,
    /// The highlighted row of the Stats tab's run list, within the current
    /// scope (accessors clamp it to the list length).
    pub stats_selected: usize,
    /// The Stats drill-down stack (plan `improved-statistics` round 2):
    /// breadcrumb layers pushed by selecting, empty at the root. The top
    /// layer is what the screen shows; `Esc` pops exactly one.
    pub nav: Vec<Layer>,
    /// Wall clock at the last tick — the app never reads the clock
    /// itself; the event loop feeds it (`on_tick`, `take_finished_attempt`).
    pub now: i64,
    /// Live weakness model: trained from the loaded log at startup
    /// (`set_keyboard`), then grown in memory by every finished trial.
    /// Disk stays the source of truth; this is its working copy.
    pub model: Model,
    /// The cached `SitId` sequence per corpus text (the recommender's
    /// precompute), built with the model by `set_keyboard`.
    pub seqs: TextSituations,
    /// Why the recommender picked the current trial (`None` for an
    /// explicit `--id`/`p` selection or a cold pick without the model).
    pub why: Option<WhyLine>,
    /// Caps-Lock heuristic state: active warning and current streak.
    pub caps_hint: bool,
    caps_streak: u32,
    /// The palette, resolved once from the terminal at startup
    /// (`ui/theme.rs`). Rendering reads roles from it and never names a colour.
    pub theme: Theme,
    /// Whether the *current* session's attempt was already handed to the
    /// persistence hook (reset with every new session).
    history_recorded: bool,
    pub should_quit: bool,
    rng: SmallRng,
}

impl App {
    /// Fresh app over `corpus`, starting on `preferred_id` (exact/prefix)
    /// or a filtered random pick. `None` when nothing can be played.
    #[must_use]
    pub fn new(
        corpus: Corpus,
        filter: Filter,
        config: RecoConfig,
        mode: TrialMode,
        window_words: usize,
        preferred_id: Option<&str>,
    ) -> Option<Self> {
        Self::with_rng(
            corpus,
            filter,
            config,
            mode,
            window_words,
            preferred_id,
            SmallRng::seed_from_u64(rand::random()),
        )
    }

    /// [`App::new`] with an explicit RNG (deterministic tests).
    #[must_use]
    pub fn with_rng(
        corpus: Corpus,
        filter: Filter,
        config: RecoConfig,
        mode: TrialMode,
        window_words: usize,
        preferred_id: Option<&str>,
        mut rng: SmallRng,
    ) -> Option<Self> {
        let entry = preferred_id
            .and_then(|id| corpus.find(id))
            .or_else(|| select(&corpus, &filter, &config, &mut rng))?;
        let trial = trial::build(entry, mode, window_words);
        let session = Session::new(trial.text.clone());
        // The pool the tab will show is the one the (already merged — CLI
        // flags plus saved file, see `main.rs`) filter carries.
        let sources = Sources::from_filter(&filter);
        let kind = entry.meta.kind();
        Some(Self {
            corpus,
            filter,
            sources: sources.clone(),
            config,
            window_words,
            mode,
            trial,
            session,
            overlay: Overlay::default(),
            screen: Screen::default(),
            draft: Draft {
                window_words,
                rows: config.for_kind(kind),
                kind,
                other: config.for_kind(kind.other()),
                sources,
                panel: DraftPanel::default(),
                chip: 0,
                row: 0,
                edit: false,
            },
            history: Vec::new(),
            attempts: Vec::new(),
            warning: None,
            profile: crate::persist::DEFAULT_PROFILE.to_owned(),
            stats_lang: 0,
            stats_selected: 0,
            nav: Vec::new(),
            now: 0,
            model: Model::new(KeyboardProfile::default_us(), Tunables::default()),
            seqs: TextSituations::default(),
            why: None,
            caps_hint: false,
            caps_streak: 0,
            theme: Theme::detect(),
            history_recorded: false,
            should_quit: false,
            rng,
        })
    }

    /// One event-loop tick: remember the wall clock (stats and the
    /// recommender need a `now`, the app must not read it itself) and
    /// expire a started time trial whose clock ran out. A paused trial
    /// (config screen) never expires.
    pub fn on_tick(&mut self, now_unix: i64) {
        self.now = self.now.max(now_unix);
        if let TrialMode::TimeTrial { secs } = self.mode
            && self.session.started()
            && !self.session.is_finished()
            && !self.session.is_paused()
            && self.session.elapsed_secs() >= f64::from(secs)
        {
            self.session.finish_now();
        }
    }

    /// (Re)build the recommender state from a keyboard profile: retrain
    /// the model on the loaded log and index every corpus text's
    /// situation sequence. Called once at startup after the attempt log
    /// is loaded; finished trials keep the model alive afterwards
    /// (`take_finished_attempt` absorbs them).
    pub fn set_keyboard(&mut self, profile: KeyboardProfile) {
        self.model = Model::train(
            &self.attempts,
            |id| self.corpus.find(id).map(|e| e.text.as_str()),
            profile,
            Tunables::default(),
        );
        self.seqs = TextSituations::build(
            self.corpus
                .entries()
                .iter()
                .map(|e| (e.meta.id.as_str(), e.text.as_str())),
            &mut self.model,
        );
    }

    /// Route a key press: an open overlay owns the keyboard, otherwise the tab
    /// under the tab bar does.
    pub fn on_key(&mut self, key: KeyEvent) {
        match self.overlay {
            Overlay::Reco => self.on_reco_key(key),
            Overlay::None => match self.screen {
                Screen::Practice => self.on_practice_key(key),
                Screen::Config => self.on_config_key(key.code),
                Screen::Stats => self.on_stats_key(key.code),
                Screen::Help => self.on_help_key(key.code),
            },
        }
    }

    /// Leave typing for the config tab, pausing the session clock.
    fn goto_config(&mut self) {
        self.session.pause();
        self.screen = Screen::Config;
    }

    /// Return to typing. The clock stays paused until the **first
    /// keystroke** (`Session::on_char` unpauses), mirroring how a fresh
    /// run only starts its clock on first type.
    fn goto_practice(&mut self) {
        self.nav.clear();
        self.screen = Screen::Practice;
    }

    /// Move to another tab. Anything but practice is "away from typing", so it
    /// pauses the clock exactly the way `Esc` to config always did. The Stats
    /// drill-down is the Stats tab's own stack, so it does not travel: the
    /// tab bar can leave it behind, never carry it along.
    fn goto(&mut self, screen: Screen) {
        self.nav.clear();
        if screen == Screen::Practice {
            self.goto_practice();
        } else {
            self.session.pause();
            self.screen = screen;
        }
    }

    /// `Tab` / `Shift-Tab`: walk the tab bar.
    fn cycle_tab(&mut self, forward: bool) {
        let next = self.screen.shifted(forward);
        self.goto(next);
    }

    /// Practice keys: deliberately minimal — typing, backspace, and `Esc`.
    /// On the end screen `Enter` jumps straight to the next text.
    ///
    /// No keystroke is silently refused while a run is live: `Enter` is the
    /// whitespace keystroke it looks like (it seals a line break the way a
    /// space seals a word, and counts as a mistake where a letter belongs),
    /// and `Ctrl-D` ends a *timed* run — but only a clean one, so a run can
    /// never end with a mistake in it (`Session::try_finish`).
    fn on_practice_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.goto_config(),
            // The tab bar is reachable from typing: `Tab` is not a keystroke
            // here (a tab character is typed as `Ctrl-I` on most terminals, and
            // the corpus has none), so it navigates instead of doing nothing.
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Backspace => self.session.on_backspace(),
            KeyCode::Enter if self.session.is_finished() => self.next_text(),
            KeyCode::Char('s') if self.session.is_finished() => self.goto(Screen::Stats),
            KeyCode::Enter => self.on_type('\n'),
            KeyCode::Char('d')
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(self.mode, TrialMode::TimeTrial { .. }) =>
            {
                // A refused finish needs no message: the footer is already
                // counting the mistakes that are holding the run open.
                self.session.try_finish();
            }
            // Any other control/combo key is not a keystroke — never type the
            // bare letter it carries.
            KeyCode::Char(_)
                if key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {}
            KeyCode::Char(c) => self.on_type(c),
            _ => {}
        }
    }

    /// Config-tab hotkeys: text/mode/restart/configuration, resume, quit. The
    /// shell keys (`Tab`, `?`) work here as everywhere outside the overlays.
    fn on_config_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Enter => self.goto_practice(),
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('?') => self.goto(Screen::Help),
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('n') => self.next_text(),
            KeyCode::Char('p') => self.prev_text(),
            KeyCode::Char('m') => self.cycle_mode(),
            KeyCode::Char('r') => self.restart_trial(),
            KeyCode::Char('f') => {
                let kind = self.trial_kind();
                self.draft = Draft {
                    window_words: self.window_words.clamp(WINDOW_MIN, WINDOW_MAX),
                    rows: self.config.for_kind(kind),
                    kind,
                    other: self.config.for_kind(kind.other()),
                    sources: self.sources.clone(),
                    panel: DraftPanel::default(),
                    chip: 0,
                    row: 0,
                    edit: false,
                };
                self.overlay = Overlay::Reco;
            }
            KeyCode::Char('s') => self.goto(Screen::Stats),
            _ => {}
        }
    }

    /// Help-tab keys: reading, not editing — the same ways out as every other
    /// tab, plus the two overlays that are reachable from anywhere.
    fn on_help_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Enter => self.goto_practice(),
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('s') => self.goto(Screen::Stats),
            _ => {}
        }
    }

    fn on_type(&mut self, c: char) {
        if let Some(expected) = self.session.current() {
            if expected.is_ascii_lowercase() && c.is_ascii_uppercase() {
                if c.to_ascii_lowercase() == expected {
                    self.caps_streak += 1;
                    if self.caps_streak >= CAPS_STREAK {
                        self.caps_hint = true;
                    }
                } else {
                    self.caps_streak = 0;
                }
            } else {
                self.caps_streak = 0;
                if c == expected && expected.is_ascii_lowercase() {
                    self.caps_hint = false;
                }
            }
        }
        self.session.on_char(c);
    }

    /// The finished trial as a persisted record — **exactly once per
    /// session**. The event loop calls this after every event and appends
    /// the returned attempt to the log; `now_unix` comes from the caller
    /// because the app itself never reads the wall clock. The record is
    /// also pushed into the in-memory log, so the end screen's personal
    /// best and the stats overlay already see this run.
    pub fn take_finished_attempt(&mut self, now_unix: i64) -> Option<Attempt> {
        self.now = self.now.max(now_unix);
        if self.session.is_finished() && !self.history_recorded {
            self.history_recorded = true;
            let attempt = persist::record(&self.trial, &self.session, now_unix);
            self.attempts.push(attempt.clone());
            if let Some(entry) = self.corpus.find(&attempt.text_id) {
                self.model.absorb(&attempt, &entry.text);
            }
            Some(attempt)
        } else {
            None
        }
    }

    /// Best net WPM ever recorded on `text_id` in the attempt log
    /// (`None` when the text was never finished).
    #[must_use]
    pub fn best_wpm(&self, text_id: &str) -> Option<f64> {
        self.attempts
            .iter()
            .filter(|a| a.text_id == text_id)
            .map(|a| a.wpm)
            .fold(None, |best: Option<f64>, w| {
                Some(best.map_or(w, |b| b.max(w)))
            })
    }

    /// The selector column's rows for the active layer, each with its run
    /// count: at the root `all` + the languages + the `texts` row; inside
    /// the drill-down, the level below (categories, languages, texts).
    /// The Text page lists the text itself first (all of its runs), then
    /// one row per practiced slice — its `selected` scopes the view.
    #[must_use]
    pub fn selector_rows(&self) -> Vec<(SelectorRow, usize)> {
        match self.stats_tree() {
            None => {
                let mut rows: Vec<(SelectorRow, usize)> =
                    vec![(SelectorRow::All, self.attempts.len())];
                rows.extend(
                    series::languages(&self.attempts)
                        .into_iter()
                        .map(|(lang, runs)| (SelectorRow::Lang(lang), runs)),
                );
                rows.push((SelectorRow::Texts, self.attempts.len()));
                rows
            }
            Some(TreeLevel::Categories) => series::categories(&self.attempts)
                .into_iter()
                .map(|(c, runs)| (SelectorRow::Category(c), runs))
                .collect(),
            Some(TreeLevel::Category { c }) => series::languages_in(&self.attempts, c)
                .into_iter()
                .map(|(l, runs)| (SelectorRow::Language(l), runs))
                .collect(),
            Some(TreeLevel::CategoryLanguage { c, l }) => series::texts_in(&self.attempts, c, l)
                .into_iter()
                .map(|(id, runs)| (SelectorRow::Text(id), runs))
                .collect(),
            Some(TreeLevel::Text { id }) => {
                let mut rows = vec![(
                    SelectorRow::Text(id.clone()),
                    self.attempts.iter().filter(|a| a.text_id == *id).count(),
                )];
                rows.extend(self.slices_of(id));
                rows
            }
        }
    }

    /// The distinct practiced slices of one text, oldest start first, with
    /// run counts — the selector under a text.
    fn slices_of(&self, id: &str) -> Vec<(SelectorRow, usize)> {
        let mut counts: std::collections::BTreeMap<(usize, usize), usize> =
            std::collections::BTreeMap::new();
        for attempt in self.attempts.iter().filter(|a| a.text_id == id) {
            *counts.entry((attempt.start, attempt.len)).or_default() += 1;
        }
        counts
            .into_iter()
            .map(|((start, len), runs)| (SelectorRow::Slice(start, len), runs))
            .collect()
    }

    /// The deepest tree layer of the stack *with its selection* — the one
    /// that scopes the chart and the run list (a menu or view may float
    /// above it). At the Text level the selection picks which slice the
    /// view follows.
    pub(crate) fn stats_scope(&self) -> Option<(&TreeLevel, usize)> {
        self.nav.iter().rev().find_map(|layer| match layer {
            Layer::Tree { level, selected } => Some((level, *selected)),
            _ => None,
        })
    }

    /// The deepest tree layer alone — what the selector column lists.
    pub(crate) fn stats_tree(&self) -> Option<&TreeLevel> {
        self.stats_scope().map(|(level, _)| level)
    }

    /// The slice the Text page's `selected` row focuses: row 0 is the
    /// text itself (`None` = every run of it), row `k > 0` the `k`th
    /// practiced slice. A selection past the end (the log changed under
    /// the page) falls back to the text.
    fn text_slice(&self, id: &str, selected: usize) -> Option<(usize, usize)> {
        if selected == 0 {
            return None;
        }
        self.slices_of(id)
            .into_iter()
            .nth(selected - 1)
            .and_then(|(row, _)| match row {
                SelectorRow::Slice(start, len) => Some((start, len)),
                _ => None,
            })
    }

    /// The selector column's highlighted row: the top tree layer's own
    /// selection, or the root's language row when nothing is drilled.
    #[must_use]
    pub fn selector_selected(&self) -> usize {
        self.nav
            .iter()
            .rev()
            .find_map(|layer| match layer {
                Layer::Tree { selected, .. } => Some(*selected),
                _ => None,
            })
            .unwrap_or(self.stats_lang)
    }

    /// The escape stack (round 3: the location moved to the top bar, the
    /// stack of layers `Esc` pops through sits at the bottom): `All runs`,
    /// then the root language pair when one is picked, then one crumb per
    /// stack layer — e.g. `All runs > Texts > songs > en > love-song`.
    /// Clicking a crumb pops to that depth ([`App::goto_crumb`]).
    #[must_use]
    pub fn crumbs(&self) -> Vec<String> {
        let mut out = vec!["All runs".to_owned()];
        if self.stats_tree().is_none()
            && let Some(SelectorRow::Lang(lang)) =
                self.selector_rows().get(self.stats_lang).map(|row| &row.0)
        {
            out.push("By Language".to_owned());
            out.push(lang.clone());
        }
        for layer in &self.nav {
            out.push(match layer {
                Layer::Tree { level, .. } => match level {
                    TreeLevel::Categories => "Texts".to_owned(),
                    TreeLevel::Category { c } => c.clone(),
                    TreeLevel::CategoryLanguage { l, .. } => l.clone(),
                    TreeLevel::Text { id } => id.rsplit('/').next().unwrap_or(id).to_owned(),
                },
                Layer::Menu { finished_at, .. } => {
                    format!("Run {}", crate::stamp::stamp(*finished_at))
                }
                Layer::Replay(_) => "Replay".to_owned(),
                Layer::Viewer { slice, .. } => {
                    if slice.is_some() {
                        "Show slice".to_owned()
                    } else {
                        "Show text".to_owned()
                    }
                }
            });
        }
        out
    }

    /// A breadcrumb click: pop the stack to crumb `i`. `All runs` also
    /// clears the language; the language crumbs keep it and drop the
    /// layers (the crumb count minus the stack length is how many of them
    /// there are, so the mapping is arithmetic).
    pub fn goto_crumb(&mut self, i: usize) {
        let crumbs = self.crumbs();
        if i >= crumbs.len() {
            return;
        }
        if i == 0 {
            self.stats_lang = 0;
        }
        // Crumb `base + k` is stack layer `k`: clicking it keeps that
        // layer (and everything below); anything above the stack's own
        // crumbs — the root, the language pair — pops the whole stack.
        let base = crumbs.len() - self.nav.len();
        let keep = i.saturating_sub(base) + usize::from(i >= base);
        self.nav.truncate(keep);
        self.stats_selected = 0;
    }

    /// The *logical location* in the menu tree — the Stats tab's top bar
    /// (round 3, owner: the top shows where you are, the escape stack
    /// moves to the bottom): `stats > all runs`, `stats > languages > en`,
    /// `stats > texts > books > en > alice > slice 0-11`. The run menu is
    /// not a place, so it leaves the location at the page below; replay
    /// and the text view append theirs. A plain label — escaping is the
    /// bottom strip's job.
    #[must_use]
    pub fn location(&self) -> Vec<String> {
        let mut parts = vec!["stats".to_owned()];
        match self.stats_tree() {
            None => match self.selector_rows().get(self.stats_lang) {
                Some((SelectorRow::Lang(lang), _)) => {
                    parts.push("languages".to_owned());
                    parts.push(lang.clone());
                }
                _ => parts.push("all runs".to_owned()),
            },
            Some(TreeLevel::Categories) => parts.push("texts".to_owned()),
            Some(TreeLevel::Category { c }) => parts.extend(["texts".to_owned(), c.clone()]),
            Some(TreeLevel::CategoryLanguage { c, l }) => {
                parts.extend(["texts".to_owned(), c.clone(), l.clone()]);
            }
            Some(TreeLevel::Text { id }) => {
                parts.push("texts".to_owned());
                if let Some((TreeLevel::CategoryLanguage { c, l }, _)) =
                    self.nav.iter().rev().find_map(|layer| match layer {
                        Layer::Tree {
                            level: level @ TreeLevel::CategoryLanguage { .. },
                            selected,
                        } => Some((level, *selected)),
                        _ => None,
                    })
                {
                    parts.push(c.clone());
                    parts.push(l.clone());
                }
                parts.push(id.rsplit('/').next().unwrap_or(id).to_owned());
                // The Text layer is the deepest tree layer, so its own
                // selection is what `selector_selected` finds.
                if let Some((start, len)) = self.text_slice(id, self.selector_selected()) {
                    parts.push(format!("slice {start}-{}", start + len));
                }
            }
        }
        match self.nav.last() {
            Some(Layer::Replay(_)) => parts.push("replay".to_owned()),
            Some(Layer::Viewer { .. }) => parts.push("text".to_owned()),
            _ => {}
        }
        parts
    }

    /// The runs the Stats tab shows: the current scope's attempts, newest
    /// first — the highlighted one is what `Enter` puts a menu on. The
    /// scope is the deepest drill-down level, or the root's language.
    /// Borrowed so a frame costs a filter and a sort, not a copy of every
    /// keylog.
    #[must_use]
    pub fn stats_runs(&self) -> Vec<&Attempt> {
        let tree = self.stats_tree();
        let root_lang = if tree.is_none() && self.stats_lang > 0 {
            series::languages(&self.attempts)
                .into_iter()
                .nth(self.stats_lang - 1)
                .map(|(name, _)| name)
        } else {
            None
        };
        let category = match tree {
            Some(TreeLevel::Category { c } | TreeLevel::CategoryLanguage { c, .. }) => {
                Some(c.as_str())
            }
            _ => None,
        };
        let tree_lang = match tree {
            Some(TreeLevel::CategoryLanguage { l, .. }) => Some(l.as_str()),
            _ => None,
        };
        let (text, slice) = match self.stats_scope() {
            Some((TreeLevel::Text { id }, selected)) => {
                (Some(id.as_str()), self.text_slice(id, selected))
            }
            _ => (None, None),
        };
        let mut runs: Vec<&Attempt> = self
            .attempts
            .iter()
            .filter(|attempt| {
                let id = attempt.text_id.as_str();
                root_lang
                    .as_deref()
                    .is_none_or(|lang| series::language_of(id) == lang)
                    && category.is_none_or(|cat| series::category_of(id) == cat)
                    && tree_lang.is_none_or(|lang| series::language_of(id) == lang)
                    && text.is_none_or(|want| id == want)
                    && slice.is_none_or(|(start, len)| {
                        // "Runs of this text that overlap the drilled slice."
                        start < attempt.start + attempt.len && attempt.start < start + len
                    })
            })
            .collect();
        runs.sort_by_key(|attempt| std::cmp::Reverse(attempt.finished_at));
        runs
    }

    /// The chart's selection: the runs inside its window, and the window's
    /// `(from, until)`. The window is [`chart_window`] — a year at most,
    /// stretched to the log's span while the data is young. The right edge
    /// is the app's clock, or the newest run when the clock has not been
    /// fed yet — a year ending in 1970 is not a year of anything.
    #[must_use]
    pub fn stats_window(&self) -> (Vec<&Attempt>, (i64, i64)) {
        let all = self.stats_runs();
        let until = all
            .first()
            .map_or(self.now, |attempt| attempt.finished_at.max(self.now));
        let oldest = all.last().map_or(until, |attempt| attempt.finished_at);
        let (from, until) = chart_window(oldest, until);
        let runs = all
            .into_iter()
            .filter(|attempt| attempt.finished_at >= from && attempt.finished_at <= until)
            .collect();
        (runs, (from, until))
    }

    /// The headline: the length-weighted exponential average of the
    /// selected language's last [`DEFAULT_SPAN`] runs. `None` = no runs on
    /// screen, which renders a dash rather than a zero.
    #[must_use]
    pub fn stats_ewpm(&self) -> Option<f64> {
        series::ewpm(&self.stats_runs(), DEFAULT_SPAN)
    }

    /// The top layer of the stack, if any — what the screen shows.
    #[must_use]
    pub fn top_layer(&self) -> Option<&Layer> {
        self.nav.last()
    }

    fn replay_mut(&mut self) -> Option<&mut Replay> {
        match self.nav.last_mut() {
            Some(Layer::Replay(replay)) => Some(replay),
            _ => None,
        }
    }

    /// The whole installed text of `id`, or `None` once it has left the
    /// corpus — the viewers say so rather than showing an empty panel.
    fn text_of(&self, id: &str) -> Option<String> {
        self.corpus.find(id).map(|entry| entry.text.clone())
    }

    /// The slice a run actually practiced, resolved out of the corpus.
    fn slice_text(&self, attempt: &Attempt) -> Option<String> {
        self.text_of(&attempt.text_id)
            .map(|text| text.chars().skip(attempt.start).take(attempt.len).collect())
    }

    /// The run the menu floats above: matched by id and finish time, so a
    /// scope change underneath it either finds the same run or retires the
    /// menu.
    fn menu_attempt(&self) -> Option<Attempt> {
        match self.nav.last()? {
            Layer::Menu {
                text_id,
                finished_at,
                ..
            } => self
                .attempts
                .iter()
                .find(|a| a.text_id == *text_id && a.finished_at == *finished_at)
                .cloned(),
            _ => None,
        }
    }

    /// `Enter` on a highlighted run, or a click on its row: open its
    /// actions popup (plan round 2 — replay became one option among five).
    fn open_run_menu(&mut self) {
        let runs = self.stats_runs();
        let Some(attempt) = runs
            .get(self.stats_selected.min(runs.len().saturating_sub(1)))
            .copied()
        else {
            return;
        };
        self.nav.push(Layer::Menu {
            text_id: attempt.text_id.clone(),
            finished_at: attempt.finished_at,
            item: 0,
        });
    }

    /// Run the highlighted menu item. Each action **pushes a layer above
    /// the menu**, so `Esc` from any of them lands back on the menu
    /// (owner: "esc should pop one layer of the stack and return you to
    /// the previous option").
    fn run_menu_item(&mut self) {
        let Some(&Layer::Menu { item, .. }) = self.nav.last() else {
            return;
        };
        let Some(attempt) = self.menu_attempt() else {
            self.nav.pop();
            return;
        };
        let layer = match item {
            0 => Layer::Replay(Replay::new(&attempt, self.slice_text(&attempt))),
            1 | 2 => {
                // Text info and slice info open the *same page*; slice
                // info arrives focused on the run's slice: its row among
                // the text's practiced slices, or the text row itself when
                // the log shifted and this run's slice is gone.
                let selected = if item == 1 {
                    0
                } else {
                    self.slices_of(&attempt.text_id)
                        .iter()
                        .position(|(row, _)| {
                            matches!(row, SelectorRow::Slice(s, l)
                                if *s == attempt.start && *l == attempt.len)
                        })
                        .map_or(0, |pos| pos + 1)
                };
                Layer::Tree {
                    level: TreeLevel::Text {
                        id: attempt.text_id.clone(),
                    },
                    selected,
                }
            }
            3 | 4 => Layer::Viewer {
                text_id: attempt.text_id.clone(),
                text: self.text_of(&attempt.text_id),
                meta: self
                    .corpus
                    .find(&attempt.text_id)
                    .map(|entry| entry.meta.clone()),
                slice: (item == 4).then_some((attempt.start, attempt.len)),
                scroll: 0,
            },
            _ => return,
        };
        self.nav.push(layer);
    }

    /// Enter/`o`/click on a selector row: what the row *does* — at the
    /// root it picks the language or enters the tree; inside the tree it
    /// pushes the level below.
    fn activate_row(&mut self, row: usize) {
        let Some((kind, _)) = self.selector_rows().get(row).cloned() else {
            return;
        };
        let push = |app: &mut Self, level| {
            app.nav.push(Layer::Tree { level, selected: 0 });
            app.stats_selected = 0;
        };
        match kind {
            SelectorRow::All => self.stats_lang = 0,
            SelectorRow::Lang(_) => self.stats_lang = row,
            SelectorRow::Texts => {
                self.stats_lang = 0;
                push(self, TreeLevel::Categories);
            }
            SelectorRow::Category(c) => push(self, TreeLevel::Category { c }),
            SelectorRow::Language(l) => {
                let Some(TreeLevel::Category { c }) = self.stats_tree().cloned() else {
                    return;
                };
                push(self, TreeLevel::CategoryLanguage { c, l });
            }
            SelectorRow::Text(id) => {
                if matches!(self.stats_tree(), Some(TreeLevel::Text { .. })) {
                    // The text page: row 0 is the text, the rows below are
                    // its slices — activating one only *switches the view*
                    // (round 3), it does not push.
                    self.select_top_row(row);
                } else {
                    push(self, TreeLevel::Text { id });
                }
            }
            SelectorRow::Slice(..) => self.select_top_row(row),
        }
    }

    /// Move the top tree layer's selection to `row` without pushing — the
    /// Text page's rows switch the view in place — and start the new scope
    /// on its top run.
    fn select_top_row(&mut self, row: usize) {
        if let Some(Layer::Tree { selected, .. }) = self.nav.last_mut() {
            *selected = row;
        }
        self.stats_selected = 0;
    }

    /// Activate the selector row highlighted on the top-most tree layer.
    fn activate_top_row(&mut self) {
        let Some(row) = self.nav.iter().rev().find_map(|layer| match layer {
            Layer::Tree { selected, .. } => Some(*selected),
            _ => None,
        }) else {
            return;
        };
        self.activate_row(row);
    }

    /// A click on the Stats tab: a breadcrumb crumb pops to that depth, a
    /// selector row selects (root) or drills (tree), a run row selects and
    /// opens its menu. While the menu floats, every click either picks an
    /// item or pops it.
    pub fn on_hit(&mut self, hit: Hit) {
        if self.screen != Screen::Stats {
            return;
        }
        if let Some(Layer::Menu { .. }) = self.nav.last() {
            match hit {
                Hit::MenuItem(item) => {
                    if let Some(Layer::Menu { item: slot, .. }) = self.nav.last_mut() {
                        *slot = item;
                    }
                    self.run_menu_item();
                }
                _ => {
                    self.nav.pop();
                }
            }
            return;
        }
        // A full-body leaf (replay, viewer) only answers to the location
        // bar — the lists behind it cannot be clicked through it.
        if matches!(
            self.nav.last(),
            Some(Layer::Replay(_) | Layer::Viewer { .. })
        ) {
            if let Hit::Crumb(i) = hit {
                self.goto_crumb(i);
            }
            return;
        }
        match hit {
            Hit::Crumb(i) => self.goto_crumb(i),
            Hit::Language(row) => {
                let rows = self.selector_rows().len().max(1);
                let row = row.min(rows - 1);
                // A click highlights the row it lands on before acting,
                // so the level below opens with the trail visible above.
                if let Some(Layer::Tree { selected, .. }) = self.nav.last_mut() {
                    *selected = row;
                }
                self.activate_row(row);
                self.stats_selected = 0;
            }
            Hit::Run(row) => {
                let last = self.stats_runs().len().saturating_sub(1);
                self.stats_selected = row.min(last);
                self.open_run_menu();
            }
            _ => {}
        }
    }

    /// The wheel over the Stats tab: the scrollable thing under the cursor
    /// — the viewer scrolls lines, the run list three runs, the menu one
    /// item. Over a replay there is nothing to scroll: its text follows
    /// the cursor by itself.
    pub fn on_scroll(&mut self, up: bool) {
        if self.screen != Screen::Stats {
            return;
        }
        match self.nav.last() {
            Some(Layer::Replay(_)) => {}
            Some(Layer::Viewer { .. }) => {
                if let Some(Layer::Viewer { scroll, .. }) = self.nav.last_mut() {
                    let step = if up { -3 } else { 3 };
                    let moved = (i32::from(*scroll) + step).clamp(0, i32::from(u16::MAX));
                    *scroll = u16::try_from(moved).unwrap_or(u16::MAX);
                }
            }
            Some(Layer::Menu { .. }) => {
                if let Some(Layer::Menu { item, .. }) = self.nav.last_mut() {
                    *item = if up {
                        item.saturating_sub(1)
                    } else {
                        (*item + 1).min(MENU_ITEMS.len() - 1)
                    };
                }
            }
            _ => self.move_stats_run(3, !up),
        }
    }

    /// The replay's own clock: the event loop hands over the seconds since
    /// the last frame, so the app still never reads a clock itself.
    pub fn on_replay_tick(&mut self, dt: f64) {
        if let Some(replay) = self.replay_mut() {
            replay.tick(dt);
        }
    }

    /// Stats tab keys: the tab shell (`Tab`, `?`, `q`) stays global, and
    /// the top stack layer owns everything else — `Esc` pops exactly one
    /// layer, wherever it lands the same two lists answer: `←/→` (`h`/`l`)
    /// walk the selector, `↑/↓` (`j`/`k`) the run list.
    fn on_stats_key(&mut self, code: KeyCode) {
        match self.nav.last() {
            Some(Layer::Replay(_)) => self.on_replay_key(code),
            Some(Layer::Viewer { .. }) => self.on_viewer_key(code),
            Some(Layer::Menu { .. }) => self.on_menu_key(code),
            Some(Layer::Tree { .. }) => self.on_tree_key(code),
            None => self.on_root_key(code),
        }
    }

    /// The Stats shell keys, valid at every layer. `Esc` is deliberately
    /// *not* one of them — it pops the stack instead of leaving the tab.
    /// `true` when the code was a shell key.
    fn stats_shell_key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('?') => self.goto(Screen::Help),
            KeyCode::Char('q') => self.should_quit = true,
            _ => return false,
        }
        true
    }

    /// The root: language rows with `←/→`, the run list with `↑/↓`, `Enter`
    /// on a run opens its menu (`o` opens the highlighted selector row —
    /// the way into the `texts` tree), `Esc` leaves the tab.
    fn on_root_key(&mut self, code: KeyCode) {
        if self.stats_shell_key(code) {
            return;
        }
        match code {
            KeyCode::Esc => self.goto_practice(),
            KeyCode::Enter => {
                if self.stats_runs().is_empty() {
                    let row = self.stats_lang;
                    self.activate_row(row);
                } else {
                    self.open_run_menu();
                }
            }
            KeyCode::Char('o') => {
                let row = self.stats_lang;
                self.activate_row(row);
            }
            KeyCode::Left | KeyCode::Char('h') => self.cycle_selector(false),
            KeyCode::Right | KeyCode::Char('l') => self.cycle_selector(true),
            KeyCode::Up | KeyCode::Char('k') => self.move_stats_run(1, false),
            KeyCode::Down | KeyCode::Char('j') => self.move_stats_run(1, true),
            KeyCode::PageUp => self.move_stats_run(10, false),
            KeyCode::PageDown => self.move_stats_run(10, true),
            KeyCode::Home => self.stats_selected = 0,
            KeyCode::End => self.stats_selected = self.stats_runs().len().saturating_sub(1),
            _ => {}
        }
    }

    /// A drill-down level: same two lists (the selector row moves within
    /// the level), `Enter` on a run opens its menu, `o` drills the
    /// highlighted row one level deeper, `Esc` pops this layer — back to
    /// the option that opened it.
    fn on_tree_key(&mut self, code: KeyCode) {
        if self.stats_shell_key(code) {
            return;
        }
        match code {
            KeyCode::Esc => {
                self.nav.pop();
                self.stats_selected = 0;
            }
            KeyCode::Enter => {
                if self.stats_runs().is_empty() {
                    self.activate_top_row();
                } else {
                    self.open_run_menu();
                }
            }
            KeyCode::Char('o') => self.activate_top_row(),
            KeyCode::Left | KeyCode::Char('h') => self.cycle_selector(false),
            KeyCode::Right | KeyCode::Char('l') => self.cycle_selector(true),
            KeyCode::Up | KeyCode::Char('k') => self.move_stats_run(1, false),
            KeyCode::Down | KeyCode::Char('j') => self.move_stats_run(1, true),
            KeyCode::PageUp => self.move_stats_run(10, false),
            KeyCode::PageDown => self.move_stats_run(10, true),
            KeyCode::Home => self.stats_selected = 0,
            KeyCode::End => self.stats_selected = self.stats_runs().len().saturating_sub(1),
            _ => {}
        }
    }

    /// The run menu popup: `↑/↓` walk the five actions, `Enter` runs one
    /// (pushing a layer above the menu), `Esc`/`←` pop just the menu.
    fn on_menu_key(&mut self, code: KeyCode) {
        if self.stats_shell_key(code) {
            return;
        }
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.nav.pop();
            }
            KeyCode::Enter => self.run_menu_item(),
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(Layer::Menu { item, .. }) = self.nav.last_mut() {
                    *item = item.saturating_sub(1);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(Layer::Menu { item, .. }) = self.nav.last_mut() {
                    *item = (*item + 1).min(MENU_ITEMS.len() - 1);
                }
            }
            _ => {}
        }
    }

    /// The text viewer: a reading pane — `↑/↓` and `PgUp`/`PgDn` scroll,
    /// `Home`/`End` jump (the renderer clamps to the wrapped text), `Esc`
    /// pops back to the menu that opened it.
    fn on_viewer_key(&mut self, code: KeyCode) {
        if self.stats_shell_key(code) {
            return;
        }
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.nav.pop();
            }
            _ => {
                let Some(Layer::Viewer { scroll, .. }) = self.nav.last_mut() else {
                    return;
                };
                match code {
                    KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        *scroll = scroll.saturating_add(1);
                    }
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                    KeyCode::PageDown => *scroll = scroll.saturating_add(10),
                    KeyCode::Home => *scroll = 0,
                    KeyCode::End => *scroll = u16::MAX,
                    _ => {}
                }
            }
        }
    }

    /// The replay viewer owns the keyboard while it is up: `Space` plays or
    /// pauses, `+`/`-` step the rate, `End` jumps to the finished run, `Esc`
    /// closes it back onto the list (whose highlight never moved). The shell
    /// keys still work, so a viewer is never a trap.
    fn on_replay_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.nav.pop();
            }
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('?') => self.goto(Screen::Help),
            KeyCode::Char('q') => self.should_quit = true,
            code => {
                let Some(replay) = self.replay_mut() else {
                    return;
                };
                match code {
                    KeyCode::Char(' ') => replay.toggle(),
                    KeyCode::Char('+' | '=') => replay.change_speed(true),
                    KeyCode::Char('-' | '_') => replay.change_speed(false),
                    KeyCode::End => replay.jump_end(),
                    _ => {}
                }
            }
        }
    }

    /// `←/→`: walk the active selector — the top tree layer's own
    /// highlight, or the root's language rows (wrapping through
    /// [`ALL_LANG`]). The run list belongs to whatever is selected, so
    /// the root restarts its highlight at the top; a fresh context, a
    /// fresh focus.
    fn cycle_selector(&mut self, forward: bool) {
        let rows = self.selector_rows().len().max(1);
        let step = if forward { 1 } else { rows - 1 };
        if let Some(Layer::Tree { level, selected }) = self.nav.last_mut() {
            *selected = (*selected + step) % rows;
            if matches!(level, TreeLevel::Text { .. }) {
                // On the text page the scope follows the row, so the run
                // highlight starts again at the top of the new scope.
                self.stats_selected = 0;
            }
        } else {
            self.stats_lang = (self.stats_lang + step) % rows;
            self.stats_selected = 0;
        }
    }

    /// `↑/↓`: move the highlighted run, clamped to the runs on screen —
    /// an empty list stays at 0, so `End` on a fresh log cannot overshoot.
    fn move_stats_run(&mut self, steps: usize, forward: bool) {
        let last = self.stats_runs().len().saturating_sub(1);
        let current = self.stats_selected.min(last);
        self.stats_selected = if forward {
            (current + steps).min(last)
        } else {
            current.saturating_sub(steps)
        };
    }

    /// Rebuild the session from the current trial text (also used when the
    /// trial itself is swapped — `Session::restart` would keep the *old*
    /// trial's text, silently breaking text switching).
    fn restart_trial(&mut self) {
        self.session = Session::new(self.trial.text.clone());
        self.caps_hint = false;
        self.caps_streak = 0;
        self.history_recorded = false;
    }

    /// Rebuild trial + session for the entry with id `id`, if present.
    /// An explicit (user-chosen) load has no recommender story to tell.
    fn load_entry(&mut self, id: &str) {
        let Some(entry) = self.corpus.find(id) else {
            return;
        };
        let budget = self.slice_budget_for(entry.meta.kind());
        self.trial = trial::build(entry, self.mode, budget);
        self.why = None;
        self.restart_trial();
    }

    /// The kind of the text the run is on (prose when the corpus lost it).
    #[must_use]
    pub fn trial_kind(&self) -> Kind {
        self.corpus
            .find(&self.trial.text_id)
            .map_or(Kind::Prose, |entry| entry.meta.kind())
    }

    /// Whether the chosen pool still holds both kinds — then the why-line
    /// names the kind whose profile made the pick.
    #[must_use]
    pub fn pool_mixed(&self) -> bool {
        let (mut prose, mut code) = (false, false);
        for entry in self.corpus.entries() {
            if self.filter.passes(entry) {
                match entry.meta.kind() {
                    Kind::Prose => prose = true,
                    Kind::Code => code = true,
                }
            }
        }
        prose && code
    }

    /// How long a run of *this* kind to offer: its length criterion while it
    /// is on, else the trial window (see [`RowSet::slice_budget`]).
    fn slice_budget_for(&self, kind: Kind) -> usize {
        self.config.for_kind(kind).slice_budget(self.window_words)
    }

    /// The recommender's pick: paragraph-aligned slice candidates of
    /// every surviving text, scored through the live model
    /// (`selection_weights`), sampled with the shared dart sampler.
    /// The dart flies at the metrics in candidate (corpus) order, so the
    /// same seed lands on the same slice; the metric-descending ranking
    /// exists only for the why-line display.
    fn pick_candidate(&mut self) -> Option<(String, Slice, WhyLine)> {
        let now = self.now as f64;
        let band = match self.mode {
            TrialMode::Whole => usize::MAX,
            TrialMode::TimeTrial { secs } => band_chars(secs, self.model.baseline(now)),
        };
        let mut cands: Vec<Candidate> = Vec::new();
        let mut slices: Vec<Slice> = Vec::new();
        for entry in self.corpus.entries() {
            if !self.filter.passes(entry) {
                continue;
            }
            // The candidate belongs to its kind: the kind's profile scores
            // it and its length row cuts the slice budget.
            let kind = entry.meta.kind();
            let rows = self.config.for_kind(kind);
            let budget = rows.slice_budget(self.window_words);
            for s in trial::slice_candidates(&entry.text, self.mode, band, budget) {
                // The criteria score the RUN, not the text it came from: in
                // whole mode a 5 000-word text is a source of short runs like
                // any other. Word count is the slice's own; average word
                // length stays a property of the text (a slice's vocabulary is
                // its text's, and per-slice rescanning costs a full corpus pass).
                let (length, difficulty) = rows.shape_terms(s.words, entry.avg_word_len);
                slices.push(s);
                cands.push(Candidate {
                    text_id: &entry.meta.id,
                    kind,
                    length,
                    difficulty,
                    damp: rows.shape_damp(s.words, entry.avg_word_len),
                    start: s.start,
                    len: s.len,
                });
            }
        }
        if cands.is_empty() {
            return None;
        }
        let history = TextHistory::from_attempts(&self.attempts);
        let mut kernel = score::Kernel::new(&self.model, now);
        for kind in [Kind::Prose, Kind::Code] {
            let rows = self.config.for_kind(kind);
            kernel.set_kind_prefs(
                kind,
                Prefs {
                    weak: rows.weakness.weight.value(),
                    speed: rows.speed.weight.value(),
                    nov: rows.novelty.weight.value(),
                },
            );
        }
        let scored = selection_weights(&cands, &self.seqs, &history, &mut kernel, now);
        let weights: Vec<f64> = scored.iter().map(|s| s.metric).collect();
        let idx = weighted_sample(&weights, &mut self.rng)?;
        let winner = scored[idx];
        // One ScoredSlice per candidate, in candidate order, so the dart indexes
        // both vectors with the same number.
        let slice = slices[idx];
        // The rank is within the winner's kind: that is the pool its own
        // profile ranked it against.
        let rivals = scored.iter().filter(|s| s.cand.kind == winner.cand.kind);
        let rank = 1 + rivals.clone().filter(|s| s.metric > winner.metric).count();
        let why = WhyLine {
            factor: dominant_factor(&scored[idx]),
            kind: winner.cand.kind,
            rank,
            of: rivals.count(),
            start: winner.cand.start,
            len: winner.cand.len,
        };
        Some((winner.cand.text_id.to_owned(), slice, why))
    }

    /// `n`: remember the current text and pick a new one — the weakness
    /// recommender's sliced pick (with its why-line), falling back to
    /// nothing only when no text survives the absolute filters.
    fn next_text(&mut self) {
        let Some((id, slice, why)) = self.pick_candidate() else {
            return;
        };
        let previous = self.trial.text_id.clone();
        let Some(entry) = self.corpus.find(&id) else {
            return;
        };
        self.trial = trial::build_slice(entry, self.mode, slice);
        self.why = Some(why);
        if id != previous {
            self.history.push(previous);
        }
        self.restart_trial();
    }

    /// F3: walk back through the history of played texts.
    fn prev_text(&mut self) {
        if let Some(id) = self.history.pop() {
            self.load_entry(&id);
        }
    }

    /// F4: whole -> 30s -> 60s -> 120s -> whole, re-cutting the same text.
    fn cycle_mode(&mut self) {
        self.mode = self.mode.next();
        let id = self.trial.text_id.clone();
        self.load_entry(&id);
    }

    /// Configuration screen keys: `↑`/`↓` walk the cursor over the rows,
    /// `enter` selects the row under the cursor (a criterion that was off is
    /// selected at `preference`) or deselects it, keeping its level. On a
    /// selected row the arrows change meaning: `↑`/`↓` walk its five relevance
    /// stops (`off · advice · preference · priority · requirement`), `←`/`→`
    /// step its slider. `esc` applies and closes. Unselected, the slider keys
    /// do nothing; the window row has no relevance, so there `↑`/`↓` always
    /// walk the cursor.
    fn on_reco_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.commit_config(),
            KeyCode::Tab => self.switch_panel(true),
            KeyCode::BackTab => self.switch_panel(false),
            _ if self.draft.panel == DraftPanel::Sources => self.on_sources_key(key),
            KeyCode::Enter => self.toggle_select(),
            KeyCode::Up | KeyCode::Down => {
                let up = key.code == KeyCode::Up;
                if self.draft.edit && self.criterion().is_some() {
                    self.nudge_weight(up);
                } else {
                    self.move_cursor(up);
                }
            }
            KeyCode::Left | KeyCode::Char('-') if self.draft.edit => {
                self.nudge_value(false, key.modifiers);
            }
            KeyCode::Right | KeyCode::Char('+') if self.draft.edit => {
                self.nudge_value(true, key.modifiers);
            }
            // The prose · code switch: a key, so both profiles are reachable
            // without the mouse. `Esc` still commits only the panel open now.
            KeyCode::Char('k') => self.switch_kind(),
            _ => {}
        }
    }

    /// `k`: switch which kind's profile the criteria panel is tuning. The
    /// two drafts swap — edits made on either side survive the flip, and
    /// the row cursor and selection ride along (both panels have the same
    /// rows), so tuning prose then code then walking back loses nothing.
    fn switch_kind(&mut self) {
        self.draft.kind = self.draft.kind.other();
        std::mem::swap(&mut self.draft.rows, &mut self.draft.other);
    }

    /// `Tab` / `Shift-Tab` inside the overlay: criteria gauges ⇄ source chips.
    /// (The tab *bar* only owns these keys while no overlay is up.)
    fn switch_panel(&mut self, forward: bool) {
        self.draft.panel = self.draft.panel.shifted(forward);
    }

    /// Keys of the sources panel — everything but `Esc` and `Tab`, which
    /// behave as everywhere in the overlay: the arrows walk the chip cursor,
    /// `space`/`enter` toggle the chip under it, and `a` lights every chip or
    /// clears them (`a` on a full board is the way back to *all*).
    fn on_sources_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Left => self.walk_chip(false),
            KeyCode::Down | KeyCode::Right => self.walk_chip(true),
            KeyCode::Enter | KeyCode::Char(' ') => self.toggle_chip(),
            KeyCode::Char('a') => self.select_all_chips(),
            _ => {}
        }
    }

    /// The chip universe of the sources panel: the tallied values (busiest
    /// first, as [`Corpus`] tallies them) plus any selected value the corpus
    /// no longer holds — a selection whose texts are gone stays visible so it
    /// can still be turned off (and `a` can reach it).
    #[must_use]
    pub fn source_chips(&self) -> SourceChips {
        let with_chosen = |tally: Vec<(&str, usize)>, chosen: &[String]| -> Vec<(String, usize)> {
            let mut out: Vec<(String, usize)> =
                tally.into_iter().map(|(v, c)| (v.to_owned(), c)).collect();
            for value in chosen {
                if !out.iter().any(|(v, _)| v == value) {
                    out.push((value.clone(), 0));
                }
            }
            out
        };
        SourceChips {
            languages: with_chosen(self.corpus.languages(), &self.draft.sources.languages),
            categories: with_chosen(self.corpus.categories(), &self.draft.sources.categories),
        }
    }

    /// `↑↓←→` on the sources panel: step the cursor, wrapping; always a
    /// valid index into the flattened chip list.
    fn walk_chip(&mut self, forward: bool) {
        let chips = self.source_chips();
        let total = chips.languages.len() + chips.categories.len();
        if total == 0 {
            self.draft.chip = 0;
            return;
        }
        self.draft.chip %= total;
        self.draft.chip = if forward {
            (self.draft.chip + 1) % total
        } else {
            (self.draft.chip + total - 1) % total
        };
    }

    /// `space`/`enter` on a chip: flip that one value in its dimension.
    fn toggle_chip(&mut self) {
        let chips = self.source_chips();
        let total = chips.languages.len() + chips.categories.len();
        if total == 0 {
            return;
        }
        self.draft.chip %= total;
        let (list, values, idx) = if self.draft.chip < chips.languages.len() {
            (
                &mut self.draft.sources.languages,
                &chips.languages[..],
                self.draft.chip,
            )
        } else {
            let idx = self.draft.chip - chips.languages.len();
            (
                &mut self.draft.sources.categories,
                &chips.categories[..],
                idx,
            )
        };
        let Some((value, _)) = values.get(idx) else {
            return;
        };
        if let Some(at) = list.iter().position(|c| c == value) {
            list.remove(at);
        } else {
            list.push(value.clone());
        }
    }

    /// `a`: light every chip, or — from a full board — clear both dimensions
    /// back to *all* (empty selections also mean all, so clearing is the
    /// same pool, just spelled the minimal way).
    fn select_all_chips(&mut self) {
        let chips = self.source_chips();
        let total = chips.languages.len() + chips.categories.len();
        if total == 0 {
            return;
        }
        let lit = |values: &[(String, usize)], list: &[String]| {
            values.iter().all(|(v, _)| list.iter().any(|c| c == v))
        };
        let all_on = lit(&chips.languages, &self.draft.sources.languages)
            && lit(&chips.categories, &self.draft.sources.categories);
        if all_on {
            self.draft.sources = Sources::default();
        } else {
            self.draft.sources.languages = chips.languages.iter().map(|(v, _)| v.clone()).collect();
            self.draft.sources.categories =
                chips.categories.iter().map(|(v, _)| v.clone()).collect();
        }
        self.draft.chip %= total;
    }

    /// `(offered, total)` — texts the *draft's* selection keeps in the pool,
    /// out of everything the CLI's id-prefix flags leave. Counted through the
    /// very [`Filter`] a commit would install, so the read-out is what the
    /// recommender will obey.
    #[must_use]
    pub fn draft_pool(&self) -> (usize, usize) {
        let base = Filter {
            categories: Vec::new(),
            languages: Vec::new(),
            include: self.filter.include.clone(),
            exclude: self.filter.exclude.clone(),
        };
        let total = self
            .corpus
            .entries()
            .iter()
            .filter(|e| base.passes(e))
            .count();
        let offered = self
            .corpus
            .entries()
            .iter()
            .filter(|e| self.draft.sources.filter_over(&base).passes(e))
            .count();
        (offered, total)
    }

    /// Unselected `↑`/`↓`: walk the cursor over the rows, wrapping.
    fn move_cursor(&mut self, up: bool) {
        let rows = self.draft.rows.rows().len() + 1;
        self.draft.row = if up {
            (self.draft.row + rows - 1) % rows
        } else {
            (self.draft.row + 1) % rows
        };
    }

    /// The criterion the cursor is on (`None` on the window row).
    fn criterion(&self) -> Option<usize> {
        self.draft.row.checked_sub(1)
    }

    /// `enter`: select the row under the cursor — a criterion at `off` is
    /// selected at `preference`, the smallest real want — or deselect it,
    /// keeping whatever level it was at. Selecting the window row is legal:
    /// it has no relevance, only the slider to edit.
    fn toggle_select(&mut self) {
        self.draft.edit = !self.draft.edit;
        if self.draft.edit
            && let Some(idx) = self.criterion()
            && self.draft.rows.rows()[idx].1.weight == Weight::Off
        {
            self.draft.rows.set_weight(idx, Weight::Preference);
        }
    }

    /// Selected `↑`/`↓`: one stop along the five relevance stops. Only
    /// criteria have a relevance — the window row never reaches here.
    fn nudge_weight(&mut self, up: bool) {
        if let Some(idx) = self.criterion() {
            let weight = self.draft.rows.rows()[idx].1.weight;
            let next = if up { weight.next() } else { weight.prev() };
            self.draft.rows.set_weight(idx, next);
        }
    }

    /// Selected `←`/`→`: one step of the row's slider. A plain arrow moves
    /// the needle one character of the bar, `shift` a fifth of one and `ctrl`
    /// three — each axis rounds that bar arithmetic to nice numbers, so every
    /// bar behaves the same way (owner key map, 2026-12-17). The window and
    /// length rows share the 20–200 word axis; the model-driven rows have no
    /// slider, only a relevance.
    fn nudge_value(&mut self, up: bool, mods: KeyModifiers) {
        match self.draft.row {
            0 => {
                let clamped = self.draft.window_words.clamp(WINDOW_MIN, WINDOW_MAX);
                let step = words_step(mods) as usize;
                self.draft.window_words = if up {
                    clamped.saturating_add(step).min(WINDOW_MAX)
                } else {
                    clamped.saturating_sub(step).max(WINDOW_MIN)
                };
            }
            1 => {
                let step = f64::from(words_step(mods));
                let target = self.draft.rows.length.target;
                self.draft.rows.length.target =
                    if up { target + step } else { target - step }.clamp(LENGTH_MIN, LENGTH_MAX);
            }
            2 => {
                let step = difficulty_step(mods);
                let target = self.draft.rows.difficulty.target;
                self.draft.rows.difficulty.target = if up { target + step } else { target - step }
                    .clamp(DIFFICULTY_MIN, DIFFICULTY_MAX);
            }
            _ => {}
        }
    }

    /// Apply the drafted configuration and re-cut the current text; the next
    /// pick (`n`, or `enter` on the end screen) is chosen with it.
    fn commit_config(&mut self) {
        self.window_words = self.draft.window_words;
        *self.config.for_kind_mut(self.draft.kind) = self.draft.rows;
        *self.config.for_kind_mut(self.draft.kind.other()) = self.draft.other;
        self.commit_sources();
        self.overlay = Overlay::None;
        let id = self.trial.text_id.clone();
        let still_offered = self
            .corpus
            .find(&id)
            .is_some_and(|entry| self.filter.passes(entry));
        if still_offered {
            self.load_entry(&id);
        } else {
            // The run's own text just fell out of the chosen pool — the tab
            // has spoken, so the recommender picks from what is left.
            self.next_text();
        }
    }

    /// Install the draft's pool selection: `all`-shaped dimensions normalize
    /// to empty, and a selection that would leave no text to practice is
    /// undone with a footer note — offering nothing is a worse outcome than
    /// overruling a mis-click.
    fn commit_sources(&mut self) {
        let chips = self.source_chips();
        let langs: Vec<&str> = chips.languages.iter().map(|(v, _)| v.as_str()).collect();
        let cats: Vec<&str> = chips.categories.iter().map(|(v, _)| v.as_str()).collect();
        let mut sources = self.draft.sources.clone().normalized(&langs, &cats);
        if !sources.is_all() {
            let base = Filter {
                categories: Vec::new(),
                languages: Vec::new(),
                include: self.filter.include.clone(),
                exclude: self.filter.exclude.clone(),
            };
            let offered = self
                .corpus
                .entries()
                .iter()
                .filter(|e| sources.filter_over(&base).passes(e))
                .count();
            if offered == 0 {
                self.warning =
                    Some("no text matches that source selection — offering all again".to_owned());
                sources = Sources::default();
            }
        }
        sources.apply_to(&mut self.filter);
        self.draft.sources = sources.clone();
        self.sources = sources;
    }

    /// The whole persisted picture right now — what the event loop diffs
    /// against the file and rewrites when it moved (`persist`).
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            config: self.config,
            sources: self.sources.clone(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
