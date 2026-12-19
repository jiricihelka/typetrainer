//! Application state: owns the corpus, filters, current trial and session,
//! and routes keys/ticks into them. Rendering never mutates state (`ui.rs`).

use rand::SeedableRng;
use rand::rngs::SmallRng;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::corpus::{Corpus, Kind, SliceNode};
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
use typetrainer_stats::series::{self, DEFAULT_SPAN, Order};
use typetrainer_stats::slice_metrics;
use typetrainer_stats::tunables::Tunables;

use crate::persist;
use crate::ui::short::{kind_name, lang_name};
use crate::ui::theme::Theme;

mod texts;

pub use texts::{ExplorerNav, TextsRow, source_label};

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
    /// Texts: the text explorer — the corpus as a directory tree beside a
    /// page of metadata and a scrollable preview (plan `texts-tab`).
    /// Shares its escape stack with Stats; `Tab` walks to it.
    Texts,
    /// Stats: the headline EWPM, the language it was typed in, the year of
    /// runs and a replay of any one of them. `s` from anywhere lands here.
    Stats,
    /// Help: how to read the screens — colours, free editing, the finish gate,
    /// the whole key map (the app's only user manual, per root `AGENTS.md`).
    Help,
}

impl Screen {
    /// The tabs, left to right in the tab bar.
    pub const TABS: [Self; 5] = [
        Self::Practice,
        Self::Config,
        Self::Texts,
        Self::Stats,
        Self::Help,
    ];

    /// The tab's word in the tab bar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Practice => "practice",
            Self::Config => "config",
            Self::Texts => "texts",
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
            Self::Texts => 2,
            Self::Stats => 3,
            Self::Help => 4,
        }
    }

    /// `Tab` / `Shift-Tab`: the next or previous tab, wrapping at both ends.
    #[must_use]
    pub const fn shifted(self, forward: bool) -> Self {
        let len = Self::TABS.len();
        Self::TABS[(self.index() + if forward { 1 } else { len - 1 }) % len]
    }
}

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
    /// The sidebar column's row `n` of whichever tab or text page is in
    /// view (row `0` is the busiest entry, or the text's own row on a
    /// page).
    Selector(usize),
    /// The run list's row `n` of the window it is showing.
    Run(usize),
    /// The escape strip's crumb `n` (the sidebar tab is always crumb `0`).
    Crumb(usize),
    /// One of the sidebar's tabs (round 6): switch the list it
    /// shows, closing a text page first.
    Tab(SidebarTab),
    /// The run menu's item `n` while the menu is up.
    MenuItem(usize),
    /// A press anywhere else while the run menu floats — it pops the menu.
    MenuOutside,
    /// Border, chart: nothing to act on.
    Nothing,
}

/// Which of the two sidebar tabs the Stats tab shows (plan round 5, owner:
/// "the sidebar should have two options, the first one is by language and
/// the second is by texts"; round 6 renamed the second to *by type* and
/// made it step down kinds ▸ languages ▸ texts). The tab is an applied
/// scope, not a view filter: the Lang tab scopes everything to the
/// selected language, the by-type tab to its chain plus the highlighted
/// row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    /// The languages of the log, most-run first (round 10 dropped the
    /// `all` row — see [`StatsScope`]).
    #[default]
    Lang,
    /// The log stepped down: kinds, then a kind's languages, then those
    /// texts — the round-6 "Texts should be split into text types and
    /// then languages".
    Type,
}

impl SidebarTab {
    /// The tab's word in the panel's border tabs and the navigation bar
    /// (both labels are seven columns wide, which the border's
    /// hit-test uses).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Lang => "by lang",
            Self::Type => "by type",
        }
    }
}

/// What the Stats view scopes to (round 11, owner: "Alt + arrow should
/// never switch left sidebar tabs. Doing alt + left arrow on the root
/// of the menu should bring you one step out with a single entry named
/// 'all runs'"). While [`Self::Row`] the highlighted sidebar row names
/// the scope; [`Self::AllRuns`] is one step *out* of the tab's root —
/// the sidebar holds the single `all runs` entry and the lists show the
/// whole log. `Alt+←` there is home; any row move or open steps back
/// into the tab.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum StatsScope {
    /// The highlighted sidebar row names the scope.
    #[default]
    Row,
    /// One step out of the tab: the single `all runs` entry, the whole
    /// log in the lists and the headline.
    AllRuns,
}

/// Where a sidebar tab stands in its step-down chain (plan round 6;
/// round 10 mirrors it onto both tabs, owner: "the by language tab
/// should be just the same as the by type, but the type and language
/// are swapped"). By type steps kind ▸ language ▸ text, by lang
/// language ▸ kind ▸ text; the level is derived from what is set — the
/// count of descended fields — and both tabs reach their texts at the
/// last level. An open text page sits above the whole chain, and each
/// level remembers its own highlighted row.
#[derive(Debug, Default, Clone)]
pub struct ChainNav {
    /// The descended kind (by type's first level, by lang's second).
    pub kind: Option<String>,
    /// The descended language (by lang's first level, by type's second).
    pub lang: Option<String>,
    /// Each level's remembered row, in the tab's own order.
    pub sel: [usize; 3],
}

/// One layer of the Stats/Texts navigation stack (`App::nav`, shared by
/// both tabs since plan `texts-tab`). The top layer is what the screen
/// shows; `Esc` pops **exactly one** layer and returns to the option
/// below (owner: "all the menu navigation should be stack based and esc
/// should pop one layer"). A tab treats a top layer belonging to the
/// *other* tab as its own root: the stack may hold foreign layers
/// (crosslinks, `Tab` between the pair), they are simply not this tab's.
#[derive(Debug, Clone)]
pub enum Layer {
    /// The page of one text (round 5: what the old drill-down tree came
    /// to): row 0 is the text itself (every run of it), row `k > 0` the
    /// `k`th practiced slice (runs overlapping it). `entry` is the row in
    /// view — switching rows switches the scope in place.
    Text {
        /// The corpus id.
        id: String,
        /// The highlighted row: `0` the text, `k` the `k`th slice.
        entry: usize,
    },
    /// The interaction menu: an actions popup floating above the run or
    /// the sidebar row it belongs to (round 10, owner: "Alt + enter
    /// should open the interaction menu for the currently selected
    /// element in the left bar"). A run is matched by id and timestamp,
    /// because the scoped list can re-sort underneath the menu — a run
    /// that scrolled out retires the menu.
    Menu {
        /// What the popup is about, and the actions it offers.
        target: MenuTarget,
        /// The highlighted item into [`MenuTarget::items`].
        item: usize,
    },
    /// The keystroke replay (a leaf view; the stack keeps what opened it).
    Replay(Replay),
    /// The text shown plainly — all of it, or with the run's slice
    /// highlighted (the row menu's *View Text* / *View Slice*, or `o`
    /// on a slice row).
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
        /// Which slice map (plan `named-slices` M7/M8) is drawn over
        /// the text. *View Slice* opens `Both`, *View Text* `Off`;
        /// `s` cycles the states.
        map: SliceMap,
        /// The first visible line of the wrapped text.
        scroll: u16,
    },
    /// One text's page on the Texts tab (plan `texts-tab`): the sidebar
    /// lists the text and its whole named slice tree, the body its
    /// metadata and a scrollable preview.
    TextsPage {
        /// The corpus id.
        id: String,
        /// The highlighted sidebar row: `0` the text, `k` the `k`th
        /// slice node.
        entry: usize,
        /// The first visible line of the wrapped preview.
        scroll: u16,
        /// Which slice map is drawn over the preview; `s` cycles it.
        map: SliceMap,
    },
}

/// How the text viewer overlays the slice tree (plan `named-slices`
/// M8): what `s` cycles through, off → markings → colours → both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceMap {
    /// The plain reader.
    Off,
    /// Only the `──── Verse 1 ────` marker rules over each node.
    Markings,
    /// Only the recursive palette: every node's text in its hue —
    /// a hue per top-level sibling, each child a lighter or darker
    /// variant of its parent's (`Theme::slice_ink`).
    Colours,
    /// Marker rules and palette together.
    Both,
}

impl SliceMap {
    /// The next state of the `s` cycle.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Markings,
            Self::Markings => Self::Colours,
            Self::Colours => Self::Both,
            Self::Both => Self::Off,
        }
    }

    /// Whether the marker rules show in this state.
    #[must_use]
    pub const fn marks(self) -> bool {
        matches!(self, Self::Markings | Self::Both)
    }

    /// Whether the palette colours show in this state.
    #[must_use]
    pub const fn colours(self) -> bool {
        matches!(self, Self::Colours | Self::Both)
    }

    /// The footer's word for this state — what `s` switches *to*.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Markings => "marks",
            Self::Colours => "colours",
            Self::Both => "both",
        }
    }
}

/// The run menu's actions (round 10, owner: "The row interaction menu
/// should have just options - Go to Text and Replay").
pub const RUN_MENU_ITEMS: [&str; 2] = ["Go to Text", "Replay"];

/// What a [`Layer::Menu`] popup is about, and which actions it offers
/// (round 10, owner: the sidebar rows get an interaction menu on
/// `Alt+Enter` — a language or kind has *Open*, a text adds *View
/// Text*, a slice has *View Slice*).
#[derive(Debug, Clone, PartialEq)]
pub enum MenuTarget {
    /// One run of the list, its identity as id plus finish time.
    Run {
        /// The run's corpus id.
        text_id: String,
        /// The run's finish time — together with `text_id`, its identity.
        finished_at: i64,
    },
    /// The sidebar's highlighted row.
    Selector(SelectorRow),
}

impl MenuTarget {
    /// The popup's actions, in order; the renderer, the keys and the
    /// clicks all size off this one list.
    #[must_use]
    pub fn items(&self) -> &'static [&'static str] {
        match self {
            Self::Run { .. } => &RUN_MENU_ITEMS,
            Self::Selector(SelectorRow::Slice(..)) => &["View Slice"],
            Self::Selector(SelectorRow::Text(_)) => &["View Text", "Open"],
            Self::Selector(_) => &["Open"],
        }
    }
}

/// One row of the Stats sidebar — its shape follows the active tab's
/// chain level (languages or kinds at the first two levels, their texts
/// at the last), and a text page offers the text itself beside its
/// practiced slices. The tab's own root list has no `all` pseudo-row
/// (round 10, owner: "the top most entry with the name of the category
/// ... is no longer needed, since the information is in the nav bar")
/// — but one step *out* of the root is a single [`SelectorRow::All`]
/// entry named `all runs` (round 11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectorRow {
    /// A kind row, the id's first segment (by type's first level, by
    /// lang's second).
    Kind(String),
    /// A language row (by lang's first level, by type's second).
    Lang(String),
    /// A text row, by whole id.
    Text(String),
    /// A slice row `(start, len)` of the text page.
    Slice(usize, usize),
    /// The single `all runs` entry one step out of either tab's root
    /// (round 11, owner: "Doing alt + left arrow on the root of the
    /// menu should bring you one step out with a single entry named
    /// 'all runs'"). Its scope is the whole log; opening it steps back
    /// into the tab.
    All,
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
    /// The last drawn frame's area, set by the event loop: the key
    /// handler scrolls the Texts preview at the size the renderer wraps
    /// it at (plan `texts-tab`). Zero until the first frame.
    pub viewport: ratatui::layout::Rect,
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
    /// Where the by-lang tab stands in its step-down chain (languages ▸
    /// kinds ▸ texts, round 10) — the mirror of [`App::stats_type`]; a
    /// text page overrides both with its own row.
    pub stats_lang: ChainNav,
    /// Where the by-type tab stands in its step-down chain (kinds ▸
    /// languages ▸ texts), each level with its highlighted row.
    pub stats_type: ChainNav,
    /// Which sidebar tab is open (plan round 5, owner: the sidebar has
    /// two options, `Alt+←/→` and the border's tabs switch between them).
    pub sidebar_tab: SidebarTab,
    /// Where the Texts tab's explorer stands: the descended corpus
    /// directory and each level's remembered row (plan `texts-tab`) —
    /// the explorer's mirror of [`App::stats_lang`].
    pub explore: ExplorerNav,
    /// Whether the run list follows the highlighted sidebar row or the
    /// whole log (round 10 — [`StatsScope`]).
    pub stats_scope: StatsScope,
    /// The order the sidebar's rows cycle through with `o` / `Shift+O`
    /// (round 14, owner: "ordered by number of runs. There should be a
    /// 'o' hotkey that cycles the order, 'shift + o' cycles the opposite
    /// way"); named on the sidebar's bottom border.
    pub sort: Order,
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

/// The recommender dart's seed: `$TYPETRAINER_SEED` when it parses, a
/// fresh random seed otherwise. The env var exists so the screenshots
/// tape (`tools/tapes`) can pin the recommender's pick — "the same
/// seed lands on the same slice" is already the design; this exposes
/// it to a recording.
fn dart_seed(from_env: Option<String>) -> u64 {
    from_env
        .and_then(|raw| raw.trim().parse().ok())
        .unwrap_or_else(rand::random)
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
            SmallRng::seed_from_u64(dart_seed(std::env::var("TYPETRAINER_SEED").ok())),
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
            viewport: ratatui::layout::Rect::ZERO,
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
            stats_lang: ChainNav::default(),
            stats_type: ChainNav::default(),
            stats_scope: StatsScope::default(),
            sort: Order::default(),
            sidebar_tab: SidebarTab::default(),
            explore: ExplorerNav::default(),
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
                Screen::Texts => self.on_texts_key(key),
                Screen::Stats => self.on_stats_key(key),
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
    /// and Texts tabs share one escape stack (plan `texts-tab`), so moving
    /// **between them** keeps it: crosslinks can be escaped back along.
    /// Crossing any other tab boundary leaves the stack behind, never
    /// carries it along.
    fn goto(&mut self, screen: Screen) {
        let shared_pair = matches!(
            (self.screen, screen),
            (Screen::Stats | Screen::Texts, Screen::Stats | Screen::Texts)
        );
        if !shared_pair {
            self.nav.clear();
        }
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

    /// The sidebar column's rows for the strip's active tab or a text
    /// page, each with its run count. Both tabs mirror one chain (round
    /// 10): by type lists the log's kinds, then a kind's languages, then
    /// those texts; by lang lists the log's languages, then a language's
    /// kinds, then those texts; a text page lists the text itself above
    /// its named slice tree — or above its practiced slices when the
    /// text has no tree (plan `named-slices`) — the focused row scopes
    /// the view. Lists
    /// start at their first real entry, the busiest — there is no `all`
    /// row to lead them any more.
    #[must_use]
    pub fn selector_rows(&self) -> Vec<(SelectorRow, usize)> {
        if let Some((id, _)) = self.stats_page() {
            let mut rows = vec![(
                SelectorRow::Text(id.clone()),
                self.attempts.iter().filter(|a| a.text_id == *id).count(),
            )];
            rows.extend(self.page_rows(id));
            return rows;
        }
        // One step out of the root: a single `all runs` entry, whole
        // log counted (round 11 — it *is* the released scope, drawn).
        if self.stats_scope == StatsScope::AllRuns {
            return vec![(SelectorRow::All, self.attempts.len())];
        }
        let chain = self.chain();
        match (self.sidebar_tab, self.level()) {
            (SidebarTab::Lang, 0) => series::languages(&self.attempts, self.sort)
                .into_iter()
                .map(|(lang, runs)| (SelectorRow::Lang(lang), runs))
                .collect(),
            (SidebarTab::Lang, 1) => chain
                .lang
                .iter()
                .flat_map(|lang| series::kinds_in(&self.attempts, lang, self.sort))
                .map(|(kind, runs)| (SelectorRow::Kind(kind), runs))
                .collect(),
            (SidebarTab::Type, 0) => series::kinds(&self.attempts, self.sort)
                .into_iter()
                .map(|(kind, runs)| (SelectorRow::Kind(kind), runs))
                .collect(),
            (SidebarTab::Type, 1) => chain
                .kind
                .iter()
                .flat_map(|kind| series::languages_in(&self.attempts, kind, self.sort))
                .map(|(lang, runs)| (SelectorRow::Lang(lang), runs))
                .collect(),
            _ => self.chain_texts(),
        }
    }

    /// The last level's rows for either tab: the texts of the descended
    /// kind *and* language, both tabs ending on the same pair.
    fn chain_texts(&self) -> Vec<(SelectorRow, usize)> {
        let chain = self.chain();
        match (chain.kind.as_deref(), chain.lang.as_deref()) {
            (Some(kind), Some(lang)) => {
                series::texts_by(&self.attempts, Some(kind), Some(lang), self.sort)
                    .into_iter()
                    .map(|(id, runs)| (SelectorRow::Text(id), runs))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The distinct practiced slices of one text, oldest start first, with
    /// run counts — the selector under a text.
    fn slices_of(&self, id: &str) -> Vec<(SelectorRow, usize)> {
        let mut counts: std::collections::BTreeMap<(usize, usize), (usize, i64)> =
            std::collections::BTreeMap::new();
        for attempt in self.attempts.iter().filter(|a| a.text_id == id) {
            let entry = counts.entry((attempt.start, attempt.len)).or_default();
            entry.0 += 1;
            entry.1 = entry.1.max(attempt.finished_at);
        }
        // Ordered like every other sidebar list (round 14); a slice's
        // "name" is its range, so name order reads numerically.
        let range = |row: &SelectorRow| match row {
            SelectorRow::Slice(start, len) => (*start, *len),
            _ => (0, 0),
        };
        let mut rows: Vec<(SelectorRow, usize, i64)> = counts
            .into_iter()
            .map(|((start, len), (runs, newest))| (SelectorRow::Slice(start, len), runs, newest))
            .collect();
        rows.sort_by(|a, b| match self.sort {
            Order::Runs => b.1.cmp(&a.1).then_with(|| range(&a.0).cmp(&range(&b.0))),
            Order::Name => range(&a.0).cmp(&range(&b.0)),
            Order::Recent => b.2.cmp(&a.2).then_with(|| range(&a.0).cmp(&range(&b.0))),
        });
        rows.into_iter().map(|(row, runs, _)| (row, runs)).collect()
    }

    /// The text's named slice tree, `None` when the text has none or has
    /// left the corpus (plan `named-slices`).
    fn tree_of(&self, id: &str) -> Option<&[SliceNode]> {
        self.corpus
            .find(id)
            .map(|entry| entry.meta.slices.as_slice())
            .filter(|tree| !tree.is_empty())
    }

    /// The selector rows of a text page: the tree flattened in document
    /// order when there is one (a run counts for every node it overlaps,
    /// ancestors included), history's practiced slices otherwise
    /// (compatibility for tree-less corpora, plan `named-slices`).
    fn page_rows(&self, id: &str) -> Vec<(SelectorRow, usize)> {
        match self.tree_of(id) {
            Some(tree) => self.tree_rows(tree, id),
            None => self.slices_of(id),
        }
    }

    /// Flatten `tree` depth-first and count the runs overlapping each
    /// node; the sidebar order follows `self.sort` like every other
    /// list, ties keeping document order.
    fn tree_rows(&self, tree: &[SliceNode], id: &str) -> Vec<(SelectorRow, usize)> {
        fn walk(list: &[SliceNode], out: &mut Vec<FlatNode>) {
            for node in list {
                out.push(FlatNode {
                    start: node.start,
                    len: node.len,
                    doc: out.len(),
                });
                walk(&node.subs, out);
            }
        }
        let mut flat = Vec::new();
        walk(tree, &mut flat);
        let mut rows: Vec<(SelectorRow, usize, i64, usize)> = flat
            .iter()
            .map(|n| {
                let range = (n.start, n.len);
                let (mut runs, mut newest) = (0_usize, 0_i64);
                for attempt in self.attempts.iter().filter(|a| a.text_id == id) {
                    if slice_metrics::overlaps(range, (attempt.start, attempt.len)) {
                        runs += 1;
                        newest = newest.max(attempt.finished_at);
                    }
                }
                (SelectorRow::Slice(n.start, n.len), runs, newest, n.doc)
            })
            .collect();
        rows.sort_by(|a, b| match self.sort {
            Order::Runs => b.1.cmp(&a.1).then_with(|| a.3.cmp(&b.3)),
            Order::Name => a.3.cmp(&b.3),
            Order::Recent => b.2.cmp(&a.2).then_with(|| a.3.cmp(&b.3)),
        });
        rows.into_iter()
            .map(|(row, runs, _, _)| (row, runs))
            .collect()
    }

    /// The focused slice of a **named-tree** page: chart, EWPM and runs
    /// table show each run's in-slice part only (plan `named-slices`).
    /// `None` on row 0, on tree-less pages (their history rows keep the
    /// stored values) and away from a text page.
    #[must_use]
    pub fn slice_scope(&self) -> Option<(usize, usize)> {
        let (id, entry) = self.stats_page()?;
        self.tree_of(id)?;
        self.text_slice(id, entry)
    }

    /// The sidebar label of a slice row on the open text page: a named
    /// node wears its name indented two columns per level, a sibling
    /// join `first – last`, anything else its raw range.
    #[must_use]
    pub fn slice_label_at(&self, start: usize, len: usize) -> String {
        let raw = || format!("{start}-{}", start + len);
        let Some((id, _)) = self.stats_page() else {
            return raw();
        };
        let Some(tree) = self.tree_of(id) else {
            return raw();
        };
        match trial::resolve_slice_label(tree, start, len) {
            Some(name) => {
                format!(
                    "{}{name}",
                    "  ".repeat(node_depth(tree, start, len).unwrap_or(0))
                )
            }
            None => raw(),
        }
    }

    /// The metrics the runs table and the chart show for one run under
    /// the current scope: the in-slice part on a named slice scope, the
    /// stored values everywhere else. `None` = the run grazed the slice
    /// with no measurable keystroke inside (renders an em-dash).
    #[must_use]
    pub fn run_metrics(&self, attempt: &Attempt) -> Option<(f64, f64)> {
        match self.slice_scope() {
            Some(range) => slice_metrics::partial(attempt, range).map(|p| (p.wpm, p.acc)),
            None => Some((attempt.wpm, attempt.acc)),
        }
    }

    /// The slice column of the runs table: a run range named in its own
    /// text's tree shows that node's **short** label (`V1`, `V1 – C`
    /// for a sibling join; the full name where no `short` is set, plan
    /// `named-slices` M6); anything else — legacy runs, tree-less
    /// texts — its raw `start-end` range.
    #[must_use]
    pub fn slice_cell(&self, attempt: &Attempt) -> String {
        match self
            .tree_of(&attempt.text_id)
            .and_then(|tree| trial::resolve_slice_short(tree, attempt.start, attempt.len))
        {
            Some(name) => name,
            None => format!("{}-{}", attempt.start, attempt.start + attempt.len),
        }
    }

    /// The chart's dots for the visible runs: stored wpm, except on a
    /// named slice scope where every run plots its in-slice part.
    #[must_use]
    pub fn chart_dots(&self, visible: &[&Attempt], from: i64, until: i64) -> Vec<(f64, f64)> {
        match self.slice_scope() {
            Some(range) => {
                let runs: Vec<(i64, f64)> = visible
                    .iter()
                    .filter_map(|a| {
                        slice_metrics::partial(a, range).map(|p| (a.finished_at, p.wpm))
                    })
                    .collect();
                series::dots_metriced(&runs, from, until)
            }
            None => series::dots(visible, from, until),
        }
    }

    /// The open text page *with its focused row*, if any (a menu or a
    /// view may float above it). The focused row scopes the chart and the
    /// run list: row 0 the whole text, row `k` the `k`th slice.
    pub(crate) fn stats_page(&self) -> Option<(&String, usize)> {
        self.nav.iter().rev().find_map(|layer| match layer {
            Layer::Text { id, entry } => Some((id, *entry)),
            _ => None,
        })
    }

    /// The descended chain of the active tab.
    fn chain(&self) -> &ChainNav {
        match self.sidebar_tab {
            SidebarTab::Lang => &self.stats_lang,
            SidebarTab::Type => &self.stats_type,
        }
    }

    /// The active tab's chain, mutably.
    fn chain_mut(&mut self) -> &mut ChainNav {
        match self.sidebar_tab {
            SidebarTab::Lang => &mut self.stats_lang,
            SidebarTab::Type => &mut self.stats_type,
        }
    }

    /// How deep the active tab's chain has descended: its two facets
    /// first, the pair's texts last — the count of descended fields,
    /// which serves both tabs since one descends `kind` first and the
    /// other `lang`.
    fn level(&self) -> usize {
        let chain = self.chain();
        usize::from(chain.kind.is_some()) + usize::from(chain.lang.is_some())
    }

    /// How deep by type has stepped: `0` lists the log's kinds, `1` a
    /// kind's languages, `2` that pair's texts. Test-facing: the UI
    /// reads the chain fields themselves, the assertions want a number.
    #[cfg(test)]
    #[must_use]
    pub fn type_level(&self) -> usize {
        usize::from(self.stats_type.kind.is_some()) + usize::from(self.stats_type.lang.is_some())
    }

    /// How deep by lang has stepped: `0` lists the log's languages, `1`
    /// a language's kinds, `2` that pair's texts (the round-10 mirror,
    /// owner: descending it "shouldn't move you to the by type tab").
    /// Test-facing, like [`Self::type_level`].
    #[cfg(test)]
    #[must_use]
    pub fn lang_level(&self) -> usize {
        usize::from(self.stats_lang.kind.is_some()) + usize::from(self.stats_lang.lang.is_some())
    }

    /// The tab the strip and the crumb strip show: a text page belongs
    /// to the tab it was opened from (round 10), so its crumbs and its
    /// location read in that tab's order.
    #[must_use]
    pub fn tab_in_view(&self) -> SidebarTab {
        self.sidebar_tab
    }

    /// The language the log's root lists at row `row`, read off the
    /// same order the lists show it.
    fn row_lang_at(&self, row: usize) -> Option<String> {
        series::languages(&self.attempts, self.sort)
            .into_iter()
            .nth(row)
            .map(|(lang, _)| lang)
    }

    /// The kind the log's root lists at row `row`.
    fn row_kind_at(&self, row: usize) -> Option<String> {
        series::kinds(&self.attempts, self.sort)
            .into_iter()
            .nth(row)
            .map(|(kind, _)| kind)
    }

    /// The kind the by-lang tab's second level lists at row `row`,
    /// within the descended language.
    fn lang_kind_at(&self, row: usize) -> Option<String> {
        let lang = self.stats_lang.lang.as_deref()?;
        series::kinds_in(&self.attempts, lang, self.sort)
            .into_iter()
            .nth(row)
            .map(|(kind, _)| kind)
    }

    /// The language the by-type tab's second level lists at row `row`,
    /// within the descended kind.
    fn kind_lang_at(&self, row: usize) -> Option<String> {
        let kind = self.stats_type.kind.as_deref()?;
        series::languages_in(&self.attempts, kind, self.sort)
            .into_iter()
            .nth(row)
            .map(|(lang, _)| lang)
    }

    /// The text the active tab's last level lists at row `row`, within
    /// the descended kind-and-language pair (both chains end alike).
    fn chain_text_at(&self, row: usize) -> Option<String> {
        let chain = self.chain();
        series::texts_by(
            &self.attempts,
            chain.kind.as_deref(),
            chain.lang.as_deref(),
            self.sort,
        )
        .into_iter()
        .nth(row)
        .map(|(id, _)| id)
    }

    /// The slice the Text page's `selected` row focuses: row 0 is the
    /// text itself (`None` = every run of it), row `k > 0` the `k`th
    /// page row — a named node of the text's tree, or a practiced slice
    /// when it has none. A selection past the end (the log changed under
    /// the page) falls back to the text.
    fn text_slice(&self, id: &str, selected: usize) -> Option<(usize, usize)> {
        if selected == 0 {
            return None;
        }
        self.page_rows(id)
            .into_iter()
            .nth(selected - 1)
            .and_then(|(row, _)| match row {
                SelectorRow::Slice(start, len) => Some((start, len)),
                _ => None,
            })
    }

    /// The sidebar's highlighted row: the text page's own focus when one
    /// is open, else the active tab's stored selection.
    #[must_use]
    pub fn selector_selected(&self) -> usize {
        self.stats_page()
            .map_or(self.chain().sel[self.level()], |(_, entry)| entry)
    }

    /// Move the highlighted row of whatever list is in view. The run list
    /// belongs to the row, so a new row starts it at the top; choosing a
    /// row scopes the view again (round 10: only stepping back off the
    /// root releases the scope to all runs).
    fn set_selector_selected(&mut self, row: usize) {
        if let Some(Layer::Text { entry, .. }) = self
            .nav
            .iter_mut()
            .rev()
            .find(|layer| matches!(layer, Layer::Text { .. }))
        {
            *entry = row;
        } else {
            let level = self.level();
            self.chain_mut().sel[level] = row;
        }
        self.stats_selected = 0;
        self.stats_scope = StatsScope::Row;
    }

    /// The navigation bar at the foot of the Stats tab (round 14,
    /// owner: "The navigator bar should not show the By Types or By
    /// languages — that is clear from the type of text that follows. For
    /// all runs it should show just 'Statistics'"): `Statistics` first,
    /// then only what the chain has actually descended (kind then
    /// language on by type, language then kind on by lang) and the open
    /// text page's name — dictionary human names throughout. The tab
    /// itself is no crumb; a root, inside the tab or one step out at
    /// `all runs`, reads as the lone `Statistics`. It is also the
    /// escape stack — clicking a crumb pops to it.
    #[must_use]
    pub fn crumbs(&self) -> Vec<String> {
        if self.screen == Screen::Texts {
            return self.texts_crumbs();
        }
        let mut out = vec!["Statistics".to_owned()];
        let chain = self.chain();
        // The chain's facets read in descent order: by lang leads with
        // the language, by type with the kind.
        let facets = [
            chain.lang.as_deref().map(|lang| lang_name(lang).to_owned()),
            chain.kind.as_deref().map(|kind| kind_name(kind).to_owned()),
        ];
        for at in if self.tab_in_view() == SidebarTab::Lang {
            [0, 1]
        } else {
            [1, 0]
        } {
            if let Some(name) = &facets[at] {
                out.push(name.clone());
            }
        }
        if let Some((id, _)) = self.stats_page() {
            out.push(self.text_title(id));
        }
        out
    }

    /// The text's human name for the navigation bar: its metadata
    /// title (owner, 2026-12-19: "full names of texts from metadata"),
    /// falling back to the id's last segment when the text left the
    /// corpus.
    #[must_use]
    pub fn text_title(&self, id: &str) -> String {
        self.corpus.find(id).map_or_else(
            || id.rsplit('/').next().unwrap_or(id).to_owned(),
            |entry| entry.meta.title.clone(),
        )
    }

    /// A breadcrumb click: pop to that crumb's depth — crumb 0 is
    /// `Statistics`, the tab's root, crumb 1 its first descended facet,
    /// crumb 2 the second; the open page is popped by any crumb above
    /// it. The deepest crumb names where you already are, so it asks
    /// for nothing.
    pub fn goto_crumb(&mut self, i: usize) {
        let crumbs = self.crumbs();
        if i >= crumbs.len() || i == crumbs.len() - 1 {
            return;
        }
        // Pop the page and whatever floated above it; at the root, pop
        // the whole stack (a menu or view can sit there too).
        match self
            .nav
            .iter()
            .rposition(|layer| matches!(layer, Layer::Text { .. }))
        {
            Some(at) => self.nav.truncate(at),
            None => self.nav.clear(),
        }
        match i {
            0 => *self.chain_mut() = ChainNav::default(),
            1 => {
                // Drop the *second* descended facet, keep the first.
                let lang_tab = self.sidebar_tab == SidebarTab::Lang;
                let chain = self.chain_mut();
                if lang_tab {
                    chain.kind = None;
                } else {
                    chain.lang = None;
                }
                chain.sel[2] = 0;
            }
            _ => {}
        }
        self.stats_selected = 0;
        self.stats_scope = StatsScope::Row;
    }

    /// The *logical location* shown in the headline: `Statistics > English`,
    /// `Statistics > Poetry > English > The Tyger`, `Statistics > The
    /// Tyger > Slice 0-11`, `Statistics > All runs` one step out — the
    /// crumb path (whose leading `Statistics` is this line's own first
    /// word), then the highlighted row's name (the scope one level below
    /// the chain) or the open page's slice, all in dictionary human
    /// names (owner, 2026-12-19; round 14 dropped the redundant `By
    /// Type`/`By lang` word — the names below say which tab it is). A
    /// released scope (round 10: the root stepped back) stops at `All
    /// runs`. The run menu is not a place, so it leaves the location at
    /// the page below; replay and the text view append theirs. A plain
    /// label — escaping is the bottom strip's job.
    #[must_use]
    pub fn location(&self) -> Vec<String> {
        if self.screen == Screen::Texts {
            return self.texts_location();
        }
        let mut parts = vec!["Statistics".to_owned()];
        parts.extend(self.crumbs().into_iter().skip(1));
        if let Some((id, entry)) = self.stats_page() {
            if let Some((start, len)) = self.text_slice(id, entry) {
                parts.push(match self.tree_of(id) {
                    Some(tree) => trial::resolve_slice_label(tree, start, len)
                        .unwrap_or_else(|| format!("Slice {start}-{}", start + len)),
                    None => format!("Slice {start}-{}", start + len),
                });
            }
        } else if self.stats_scope == StatsScope::AllRuns {
            parts.push("All runs".to_owned());
        } else if self.stats_scope == StatsScope::Row {
            let row = self.selector_selected();
            let named = match (self.tab_in_view(), self.level()) {
                (SidebarTab::Lang, 0) => self.row_lang_at(row).map(|l| lang_name(&l).to_owned()),
                (SidebarTab::Lang, 1) => self.lang_kind_at(row).map(|k| kind_name(&k).to_owned()),
                (SidebarTab::Type, 0) => self.row_kind_at(row).map(|k| kind_name(&k).to_owned()),
                (SidebarTab::Type, 1) => self.kind_lang_at(row).map(|l| lang_name(&l).to_owned()),
                _ => self.chain_text_at(row).map(|id| self.text_title(&id)),
            };
            parts.extend(named);
        }
        match self.nav.last() {
            Some(Layer::Replay(_)) => parts.push("Replay".to_owned()),
            Some(Layer::Viewer { .. }) => parts.push("Text".to_owned()),
            _ => {}
        }
        parts
    }

    /// The (kind, language, text) triple the current scope names: the
    /// highlighted sidebar row one level below the descended chain, or
    /// all `None` when a text page is open (it filters by its own id)
    /// or the row-scope is released (round 10: stepping back off the
    /// root shows the whole log).
    #[must_use]
    pub fn scope_parts(&self) -> (Option<String>, Option<String>, Option<String>) {
        if self.stats_page().is_some() || self.stats_scope == StatsScope::AllRuns {
            return (None, None, None);
        }
        let sel = self.selector_selected();
        match (self.sidebar_tab, self.level()) {
            (SidebarTab::Lang, 0) => (None, self.row_lang_at(sel), None),
            (SidebarTab::Lang, 1) => (self.lang_kind_at(sel), self.stats_lang.lang.clone(), None),
            (SidebarTab::Type, 0) => (self.row_kind_at(sel), None, None),
            (SidebarTab::Type, 1) => (self.stats_type.kind.clone(), self.kind_lang_at(sel), None),
            _ => {
                let chain = self.chain();
                (
                    chain.kind.clone(),
                    chain.lang.clone(),
                    self.chain_text_at(sel),
                )
            }
        }
    }

    /// The runs the Stats tab shows: the current scope's attempts, newest
    /// first — the highlighted one is what `Enter` puts a menu on. The
    /// scope is the open text page's focused row, or the highlighted
    /// sidebar row ([`App::scope_parts`] on either tab's chain). Borrowed
    /// so a frame costs a filter and a sort, not a copy of every keylog.
    #[must_use]
    pub fn stats_runs(&self) -> Vec<&Attempt> {
        let page = self.stats_page().map(|(id, _)| id.clone());
        let (kind, lang, text) = self.scope_parts();
        let page = page.as_deref();
        let slice = self
            .stats_page()
            .and_then(|(id, entry)| self.text_slice(id, entry));
        let mut runs: Vec<&Attempt> = self
            .attempts
            .iter()
            .filter(|attempt| {
                let id = attempt.text_id.as_str();
                kind.as_deref()
                    .is_none_or(|want| series::category_of(id) == want)
                    && lang
                        .as_deref()
                        .is_none_or(|want| series::language_of(id) == want)
                    && page.or(text.as_deref()).is_none_or(|want| id == want)
                    && slice.is_none_or(|(start, len)| {
                        // "Runs of this text that overlap the focused slice."
                        slice_metrics::overlaps((start, len), (attempt.start, attempt.len))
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

    /// What the chart's dots are, in words (round 10, owner: "on the
    /// top of the graph there should be a text that describes what runs
    /// are included — for example *English Songs* or *<song name>* or
    /// *<song name>: <slice>*"): the open page names its text (and the
    /// focused slice), the highlighted row names its language, its kind
    /// or the pair — a released scope says `All runs`.
    #[must_use]
    pub fn chart_scope(&self) -> String {
        if let Some((id, entry)) = self.stats_page() {
            let title = self.text_title(id);
            return match self.text_slice(id, entry) {
                Some((start, len)) => {
                    let label = self
                        .tree_of(id)
                        .and_then(|tree| trial::resolve_slice_label(tree, start, len))
                        .unwrap_or_else(|| format!("Slice {start}-{}", start + len));
                    format!("{title}: {label}")
                }
                None => title,
            };
        }
        let (kind, lang, text) = self.scope_parts();
        match (text, kind, lang) {
            (Some(id), ..) => self.text_title(&id),
            (None, Some(kind), Some(lang)) => {
                format!("{} {}", lang_name(&lang), kind_name(&kind))
            }
            (None, Some(kind), None) => kind_name(&kind).to_owned(),
            (None, None, Some(lang)) => lang_name(&lang).to_owned(),
            (None, None, None) => "All runs".to_owned(),
        }
    }

    /// The headline: the length-weighted exponential average of the
    /// selected language's last [`DEFAULT_SPAN`] runs. `None` = no runs on
    /// screen, which renders a dash rather than a zero. On a named slice
    /// scope every run joins with its in-slice wpm, weighted by its
    /// in-slice chars (plan `named-slices`).
    #[must_use]
    pub fn stats_ewpm(&self) -> Option<f64> {
        let runs = self.stats_runs();
        match self.slice_scope() {
            Some(range) => {
                let metriced: Vec<(i64, f64, f64)> = runs
                    .iter()
                    .filter_map(|a| {
                        slice_metrics::partial(a, range)
                            .map(|p| (a.finished_at, p.wpm, p.in_chars as f64))
                    })
                    .collect();
                series::ewpm_metriced(&metriced, DEFAULT_SPAN)
            }
            None => series::ewpm(&runs, DEFAULT_SPAN),
        }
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

    /// `Enter` on a highlighted run, or a click on its row: open its
    /// actions popup — *Go to Text* and *Replay* (round 10, owner).
    fn open_run_menu(&mut self) {
        let runs = self.stats_runs();
        let Some(attempt) = runs
            .get(self.stats_selected.min(runs.len().saturating_sub(1)))
            .copied()
        else {
            return;
        };
        self.nav.push(Layer::Menu {
            target: MenuTarget::Run {
                text_id: attempt.text_id.clone(),
                finished_at: attempt.finished_at,
            },
            item: 0,
        });
    }

    /// `Alt+Enter` on the sidebar (round 10, owner: "Alt + enter should
    /// open the interaction menu for the currently selected element in
    /// the left bar"): a popup of what the highlighted row can do —
    /// *Open* for a kind or language, *View Text* and *Open* for a text,
    /// *View Slice* for a slice. `o`/`Alt+→` keep opening the row
    /// directly; plain `Enter` belongs to the run list's menu while the
    /// scope has runs.
    fn open_selector_menu(&mut self) {
        let Some((row, _)) = self.selector_rows().get(self.selector_selected()).cloned() else {
            return;
        };
        self.nav.push(Layer::Menu {
            target: MenuTarget::Selector(row),
            item: 0,
        });
    }

    /// The run the menu is floating over, matched by id and timestamp —
    /// the scoped list can re-sort underneath, a run that vanished
    /// retires the menu.
    fn menu_attempt(&self, text_id: &str, finished_at: i64) -> Option<Attempt> {
        self.attempts
            .iter()
            .find(|a| a.text_id == text_id && a.finished_at == finished_at)
            .cloned()
    }

    /// Run the highlighted menu item. Each action of a run menu **pushes
    /// a layer above the menu**, so `Esc` from any of them lands back on
    /// the menu (owner: "esc should pop one layer of the stack and
    /// return you to the previous option"); *Go to Text* instead clears
    /// the stack and moves the sidebar (round 10: "The Go to Text option
    /// will focus the text (in the same left bar mode)"). A selector
    /// menu pops itself first and then does what the row's keys do.
    fn run_menu_item(&mut self) {
        let Some(&Layer::Menu { item, ref target }) = self.nav.last() else {
            return;
        };
        match target.clone() {
            MenuTarget::Run {
                text_id,
                finished_at,
            } => {
                let Some(attempt) = self.menu_attempt(&text_id, finished_at) else {
                    self.nav.pop();
                    return;
                };
                match item {
                    0 => {
                        self.nav.clear();
                        self.focus_text(&attempt.text_id);
                    }
                    1 => {
                        let replay = Replay::new(&attempt, self.slice_text(&attempt));
                        self.nav.push(Layer::Replay(replay));
                    }
                    _ => {}
                }
            }
            MenuTarget::Selector(row) => {
                self.nav.pop();
                match (row, item) {
                    // *View Text*: the plain reader of the whole text,
                    // pushed above where the menu was.
                    (SelectorRow::Text(id), 0) => {
                        let text = self.text_of(&id);
                        self.nav.push(Layer::Viewer {
                            meta: self.corpus.find(&id).map(|entry| entry.meta.clone()),
                            text_id: id,
                            text,
                            slice: None,
                            map: SliceMap::Off,
                            scroll: 0,
                        });
                    }
                    // *Open* — and the slice's only action, *View
                    // Slice* — is what the row's own open keys do, so it
                    // runs through the same door, at the row's current
                    // index.
                    (row, _) => {
                        let index = self.selector_rows().iter().position(|(r, _)| *r == row);
                        if let Some(index) = index {
                            self.open_selector_row(index);
                        }
                    }
                }
            }
        }
    }

    /// *Go to Text*: focus the run's text in the sidebar list **the
    /// tab currently open** (round 10, owner) — that tab's chain filled
    /// from the id, the text's own row highlighted, no page opened. The
    /// run list scopes to the text itself.
    fn focus_text(&mut self, id: &str) {
        let kind = series::category_of(id).to_owned();
        let lang = series::language_of(id).to_owned();
        let position = |at: Option<usize>| at.unwrap_or(0);
        let kind_row = position(
            series::kinds(&self.attempts, self.sort)
                .iter()
                .position(|(k, _)| *k == kind),
        );
        let lang_row = position(
            series::languages(&self.attempts, self.sort)
                .iter()
                .position(|(l, _)| *l == lang),
        );
        match self.sidebar_tab {
            SidebarTab::Type => {
                let lang_in_kind = position(
                    series::languages_in(&self.attempts, &kind, self.sort)
                        .iter()
                        .position(|(l, _)| *l == lang),
                );
                let text_row = position(
                    series::texts_by(&self.attempts, Some(&kind), Some(&lang), self.sort)
                        .iter()
                        .position(|(t, _)| t == id),
                );
                self.stats_type = ChainNav {
                    kind: Some(kind),
                    lang: Some(lang),
                    sel: [kind_row, lang_in_kind, text_row],
                };
            }
            SidebarTab::Lang => {
                let kind_in_lang = position(
                    series::kinds_in(&self.attempts, &lang, self.sort)
                        .iter()
                        .position(|(k, _)| *k == kind),
                );
                let text_row = position(
                    series::texts_by(&self.attempts, Some(&kind), Some(&lang), self.sort)
                        .iter()
                        .position(|(t, _)| t == id),
                );
                self.stats_lang = ChainNav {
                    kind: Some(kind),
                    lang: Some(lang),
                    sel: [lang_row, kind_in_lang, text_row],
                };
            }
        }
        self.stats_scope = StatsScope::Row;
        self.stats_selected = 0;
    }

    /// Open (Enter / `o` / `Alt+→` / click / the row menu's *Open*)
    /// sidebar row `row`: a kind or language row descends one level of
    /// the **active tab's own** chain (round 10: by lang walks language
    /// ▸ kind ▸ text on the spot — opening a language no longer hops
    /// into by type); a text row opens its page; on the page a slice row
    /// opens the plain view of that slice. Selecting is part of opening —
    /// the row is highlighted before it acts.
    fn open_selector_row(&mut self, row: usize) {
        // Read the row before selecting it: selecting re-scopes from
        // `all runs` to the tab, which would replace the row read.
        let Some((kind, _)) = self.selector_rows().get(row).cloned() else {
            return;
        };
        self.set_selector_selected(row);
        match kind {
            // `set_selector_selected` above has already stepped back
            // into the tab: the `all runs` entry *is* the step in.
            SelectorRow::All => {}
            SelectorRow::Kind(name) => {
                let type_tab = self.sidebar_tab == SidebarTab::Type;
                let chain = self.chain_mut();
                chain.kind = Some(name);
                if type_tab {
                    // by type leads with the kind: its languages start fresh.
                    chain.lang = None;
                    chain.sel[1] = 0;
                }
                chain.sel[2] = 0;
                self.stats_selected = 0;
            }
            SelectorRow::Lang(name) => {
                let type_tab = self.sidebar_tab == SidebarTab::Type;
                let chain = self.chain_mut();
                chain.lang = Some(name);
                if !type_tab {
                    // by lang leads with the language: its kinds start fresh.
                    chain.kind = None;
                    chain.sel[1] = 0;
                }
                chain.sel[2] = 0;
                self.stats_selected = 0;
            }
            SelectorRow::Text(id) => {
                if self.stats_page().is_none() {
                    self.nav.push(Layer::Text { id, entry: 0 });
                    self.stats_selected = 0;
                }
                // The page's own text row is already in view.
            }
            SelectorRow::Slice(start, len) => {
                let Some((id, _)) = self.stats_page() else {
                    return;
                };
                let id = id.clone();
                self.nav.push(Layer::Viewer {
                    meta: self.corpus.find(&id).map(|entry| entry.meta.clone()),
                    text_id: id.clone(),
                    text: self.text_of(&id),
                    slice: Some((start, len)),
                    map: SliceMap::Both,
                    scroll: 0,
                });
            }
        }
    }

    /// Switch the sidebar to `tab` (a click on its tab in the border, or
    /// plain `←/→` / `h` / `l`, owner 2026-12-19 round 9: the plain
    /// arrows *only* switch tabs, the Alt chords navigate inside the
    /// menu): a text page belongs to the old list, so it closes first.
    fn select_tab(&mut self, tab: SidebarTab) {
        if self.sidebar_tab == tab {
            return;
        }
        if self.stats_page().is_some() {
            self.close_text_page();
        }
        self.sidebar_tab = tab;
        self.stats_selected = 0;
        // A tab always lands on its root list, even one step out
        // (round 11): switching tabs *by name* steps back in.
        self.stats_scope = StatsScope::Row;
    }

    /// `Alt+←` / root `Esc`: one step back (owner, round 6: "esc
    /// should go back"). Closes a text page, steps the active tab's
    /// chain up one level, or — at either tab's root — steps *out* of
    /// the tab to the single `all runs` entry (round 11, owner: "Alt +
    /// arrow should never switch left sidebar tabs"; the Alt chord no
    /// longer hops between tabs, and the released scope is a drawn
    /// entry, not an invisible flag). `false` when already out, so
    /// `Esc` there can leave the tab instead.
    fn sidebar_back(&mut self) -> bool {
        if self.stats_page().is_some() {
            self.close_text_page();
            return true;
        }
        match self.sidebar_tab {
            SidebarTab::Type => {
                if self.stats_type.lang.take().is_some() {
                    self.stats_type.sel[2] = 0;
                } else if self.stats_type.kind.take().is_some() {
                    self.stats_type.sel[1] = 0;
                } else if self.stats_scope != StatsScope::AllRuns && !self.attempts.is_empty() {
                    self.stats_scope = StatsScope::AllRuns;
                    self.stats_type.sel[0] = 0;
                } else {
                    return false;
                }
                self.stats_selected = 0;
                true
            }
            SidebarTab::Lang => {
                if self.stats_lang.kind.take().is_some() {
                    self.stats_lang.sel[2] = 0;
                } else if self.stats_lang.lang.take().is_some() {
                    self.stats_lang.sel[1] = 0;
                } else if self.stats_scope != StatsScope::AllRuns && !self.attempts.is_empty() {
                    // The row-scope only exists when there are rows to
                    // stand on: an empty log steps out of the tab at
                    // once, like any other home.
                    self.stats_scope = StatsScope::AllRuns;
                    self.stats_lang.sel[0] = 0;
                } else {
                    return false;
                }
                self.stats_selected = 0;
                true
            }
        }
    }

    /// `Alt+→`: forward — opens the highlighted row wherever the cursor
    /// stands: a kind or language descends one level of the tab's own
    /// chain (round 10: by lang walks its own chain, it no longer hops
    /// into by type), a text opens its page, a slice opens its view.
    fn sidebar_forward(&mut self) {
        if self.stats_page().is_some() {
            return;
        }
        let row = self.selector_selected();
        self.open_selector_row(row);
    }

    /// The selection hotkeys (round 12, owner: "Add hotkeys in the
    /// statistics menu: `v` opens the view text/slice view of the item
    /// selected on the left bar, if text/slice is not selected, does
    /// nothing. `w` starts the replay of the selected row. `t` jumps to
    /// the text of the selected row. `s` jumps to the slice of the
    /// selected row"). `v` reads the highlighted sidebar row; `w`, `t`
    /// and `s` run, jump to the text of, and jump to the slice of the
    /// selected run — the same actions the run menu offers, without the
    /// menu. `true` when the char was one of them.
    fn on_selection_hotkey(&mut self, c: char) -> bool {
        match c {
            'v' => self.view_selected_row(),
            'w' => self.replay_selected_run(),
            't' | 's' => {
                let Some(attempt) = self.selected_run() else {
                    return true;
                };
                // A jump clears the stack, exactly like *Go to Text*.
                self.nav.clear();
                if c == 't' {
                    self.focus_text(&attempt.text_id);
                } else {
                    self.focus_slice(&attempt);
                }
            }
            _ => return false,
        }
        true
    }

    /// `o` / `Shift+O` (round 14, owner: "All the elements in the left
    /// bar should be by default ordered by number of runs. There should
    /// be a 'o' hotkey that cycles the order, 'shift + o' cycles the
    /// opposite way"): cycle [`App::sort`] and carry the highlighted row
    /// along — the held row is looked up again in the new order, so the
    /// same language/kind/text/slice stays selected while it moves;
    /// a row that left the log lands on the nearest index. The write
    /// goes straight to the page entry or the chain (not through
    /// [`App::set_selector_selected`], which would reset the run
    /// highlight and re-scope the view — neither is cycling's business).
    fn cycle_sort(&mut self, back: bool) {
        let held = self
            .selector_rows()
            .get(self.selector_selected())
            .map(|(row, _)| row.clone());
        self.sort = self.sort.next(back);
        if let Some(held) = held {
            let rows = self.selector_rows();
            let at = rows
                .iter()
                .position(|(row, _)| *row == held)
                .unwrap_or_else(|| self.selector_selected().min(rows.len().saturating_sub(1)));
            if let Some(Layer::Text { entry, .. }) = self
                .nav
                .iter_mut()
                .rev()
                .find(|layer| matches!(layer, Layer::Text { .. }))
            {
                *entry = at;
            } else {
                let level = self.level();
                self.chain_mut().sel[level] = at;
            }
        }
    }

    /// The run the selection hotkeys act on: the highlighted row of the
    /// scope's run list.
    fn selected_run(&self) -> Option<Attempt> {
        let runs = self.stats_runs();
        let at = self.stats_selected.min(runs.len().saturating_sub(1));
        runs.get(at).map(|attempt| (*attempt).clone())
    }

    /// `v`: the plain reader for the highlighted sidebar row — the
    /// whole text or the slice, whatever the row is. A facet row (or
    /// `all runs`) answers with nothing.
    fn view_selected_row(&mut self) {
        match self
            .selector_rows()
            .get(self.selector_selected())
            .map(|(row, _)| row.clone())
        {
            Some(SelectorRow::Text(id)) => {
                let text = self.text_of(&id);
                self.nav.push(Layer::Viewer {
                    meta: self.corpus.find(&id).map(|entry| entry.meta.clone()),
                    text_id: id,
                    text,
                    slice: None,
                    map: SliceMap::Off,
                    scroll: 0,
                });
            }
            Some(SelectorRow::Slice(start, len)) => {
                let Some((id, _)) = self.stats_page() else {
                    return;
                };
                let id = id.clone();
                let text = self.text_of(&id);
                self.nav.push(Layer::Viewer {
                    meta: self.corpus.find(&id).map(|entry| entry.meta.clone()),
                    text_id: id,
                    text,
                    slice: Some((start, len)),
                    map: SliceMap::Both,
                    scroll: 0,
                });
            }
            _ => {}
        }
    }

    /// `w`: replay the selected run, the menu's *Replay* without the
    /// menu.
    fn replay_selected_run(&mut self) {
        let Some(attempt) = self.selected_run() else {
            return;
        };
        let replay = Replay::new(&attempt, self.slice_text(&attempt));
        self.nav.push(Layer::Replay(replay));
    }

    /// `s`: the sidebar on the run's own slice — *Go to Text* (the
    /// chain filled from the id), then its page opened with the run's
    /// slice row highlighted.
    fn focus_slice(&mut self, attempt: &Attempt) {
        self.focus_text(&attempt.text_id);
        let id = attempt.text_id.clone();
        self.nav.push(Layer::Text {
            id: id.clone(),
            entry: 0,
        });
        // Row 0 is the text itself; the tree rows follow (on a tree-less
        // page, the practiced slices). A run whose range names no node
        // lands on the text row.
        let at = self
            .page_rows(&id)
            .iter()
            .position(|(row, _)| *row == SelectorRow::Slice(attempt.start, attempt.len));
        if let Some(at) = at
            && let Some(Layer::Text { entry, .. }) = self.nav.last_mut()
        {
            *entry = at + 1;
        }
    }

    /// Pop the text page and anything floating above it.
    fn close_text_page(&mut self) {
        if let Some(at) = self
            .nav
            .iter()
            .rposition(|layer| matches!(layer, Layer::Text { .. }))
        {
            self.nav.truncate(at);
        }
        self.stats_selected = 0;
    }

    /// `Alt+↑/↓`: move the sidebar's highlighted row, clamped to the
    /// rows on screen. The run list follows the row, so it restarts.
    pub(crate) fn move_selector_row(&mut self, steps: usize, forward: bool) {
        let last = self.selector_rows().len().saturating_sub(1);
        let current = self.selector_selected().min(last);
        let next = if forward {
            (current + steps).min(last)
        } else {
            current.saturating_sub(steps)
        };
        self.set_selector_selected(next);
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
            Hit::Tab(tab) => self.select_tab(tab),
            Hit::Selector(row) => {
                // A click highlights the row it lands on before acting,
                // so the tab switch or page it opens shows the trail.
                let rows = self.selector_rows().len().max(1);
                self.open_selector_row(row.min(rows - 1));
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
                let last = self.menu_len().saturating_sub(1);
                if let Some(Layer::Menu { item, .. }) = self.nav.last_mut() {
                    *item = if up {
                        item.saturating_sub(1)
                    } else {
                        (*item + 1).min(last)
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
    /// layer, wherever it lands the same two lists answer: plain `←/→`
    /// switch the sidebar tabs, `Alt+←/→` walk the chain back and
    /// forward, `Alt+↑/↓` its rows, `↑/↓` the run list.
    fn on_stats_key(&mut self, key: KeyEvent) {
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match self.nav.last() {
            // A view or dialog floats above the lists; the one chord it
            // owes the sidebar is the way out, like `Esc`.
            Some(Layer::Replay(_) | Layer::Viewer { .. } | Layer::Menu { .. })
                if alt && key.code == KeyCode::Left =>
            {
                self.nav.pop();
            }
            Some(Layer::Replay(_)) => self.on_replay_key(key.code),
            Some(Layer::Viewer { .. }) => self.on_viewer_key(key.code),
            Some(Layer::Menu { .. }) => self.on_menu_key(key.code),
            // A Texts layer on top (crosslink stack, `Tab` walked over)
            // is the Stats root: the other tab's business (plan
            // `texts-tab`).
            Some(Layer::Text { .. } | Layer::TextsPage { .. }) | None if alt => {
                self.on_sidebar_alt(key.code);
            }
            Some(Layer::Text { .. } | Layer::TextsPage { .. }) | None => {
                self.on_sidebar_key(key.code);
            }
        }
    }

    /// The sidebar's `Alt` chords (plan round 5, revised 2026-12-19 by
    /// the owner: "make alt arrows navigate inside the menu (together
    /// with alt enter)"): `Alt+←` steps one place back, `Alt+→` opens
    /// the highlighted row down the tab's own chain, `Alt+↑/↓` move the
    /// row, `Alt+Enter` opens its interaction menu. The tabs themselves
    /// switch on plain `←/→`.
    fn on_sidebar_alt(&mut self, code: KeyCode) {
        match code {
            KeyCode::Left => {
                self.sidebar_back();
            }
            KeyCode::Right => self.sidebar_forward(),
            KeyCode::Up => self.move_selector_row(1, false),
            KeyCode::Down => self.move_selector_row(1, true),
            KeyCode::PageUp => self.move_selector_row(10, false),
            KeyCode::PageDown => self.move_selector_row(10, true),
            KeyCode::Home => self.set_selector_selected(0),
            KeyCode::End => {
                let last = self.selector_rows().len().saturating_sub(1);
                self.set_selector_selected(last);
            }
            KeyCode::Enter => self.open_selector_menu(),
            _ => {}
        }
    }

    /// The Stats/Texts shell keys, valid at every layer of either tab.
    /// `Esc` is deliberately *not* one of them — it pops the stack
    /// instead of leaving the tab. `true` when the code was a shell key.
    fn shell_keys(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('?') => self.goto(Screen::Help),
            KeyCode::Char('q') => self.should_quit = true,
            _ => return false,
        }
        true
    }

    /// The lists — sidebar tab or text page, same two lists everywhere:
    /// `←/→` (`h`/`l`) switch the sidebar tabs, `↑/↓` (`j`/`k`)
    /// the run list, `Enter` on a run opens its menu (on an empty list it
    /// opens the highlighted sidebar row), `Esc` steps back — leaving
    /// the tab once home — and `v`/`w`/`t`/`s` act on the selection
    /// ([`App::on_selection_hotkey`], round 12). `o` / `O` cycle the
    /// row order ([`App::cycle_sort`], round 14).
    fn on_sidebar_key(&mut self, code: KeyCode) {
        if self.shell_keys(code) {
            return;
        }
        match code {
            KeyCode::Esc => {
                if !self.sidebar_back() {
                    self.goto_practice();
                }
            }
            KeyCode::Enter => {
                if self.stats_runs().is_empty() {
                    let row = self.selector_selected();
                    self.open_selector_row(row);
                } else {
                    self.open_run_menu();
                }
            }
            KeyCode::Char(c @ ('v' | 'w' | 't' | 's')) => {
                self.on_selection_hotkey(c);
            }
            KeyCode::Char('o') => self.cycle_sort(false),
            KeyCode::Char('O') => self.cycle_sort(true),
            KeyCode::Left | KeyCode::Char('h') => {
                self.select_tab(SidebarTab::Lang);
            }
            KeyCode::Right | KeyCode::Char('l') => self.select_tab(SidebarTab::Type),
            KeyCode::Up | KeyCode::Char('k') => self.move_stats_run(1, false),
            KeyCode::Down | KeyCode::Char('j') => self.move_stats_run(1, true),
            KeyCode::PageUp => self.move_stats_run(10, false),
            KeyCode::PageDown => self.move_stats_run(10, true),
            KeyCode::Home => self.stats_selected = 0,
            KeyCode::End => self.stats_selected = self.stats_runs().len().saturating_sub(1),
            _ => {}
        }
    }

    /// The floating menu popup (a run's or a sidebar row's): `↑/↓` walk
    /// its items, `Enter` runs one, `Esc`/`←` pop just the menu.
    fn on_menu_key(&mut self, code: KeyCode) {
        if self.shell_keys(code) {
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
                let last = self.menu_len().saturating_sub(1);
                if let Some(Layer::Menu { item, .. }) = self.nav.last_mut() {
                    *item = (*item + 1).min(last);
                }
            }
            _ => {}
        }
    }

    /// How many actions the floating menu offers — the keys and the
    /// clicks clamp the cursor to this (round 10: the run menu and the
    /// row menus are different sizes, each from [`MenuTarget::items`]).
    fn menu_len(&self) -> usize {
        match self.nav.last() {
            Some(Layer::Menu { target, .. }) => target.items().len(),
            _ => 0,
        }
    }

    /// The text viewer: a reading pane — `↑/↓` and `PgUp`/`PgDn` scroll,
    /// `Home`/`End` jump (the renderer clamps to the wrapped text), `Esc`
    /// pops back to the menu that opened it.
    fn on_viewer_key(&mut self, code: KeyCode) {
        if self.shell_keys(code) {
            return;
        }
        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.nav.pop();
            }
            // The slice map of plan `named-slices` M7/M8: `s` cycles
            // the map states over the text.
            KeyCode::Char('s') => {
                if let Some(Layer::Viewer { map, meta, .. }) = self.nav.last_mut()
                    && meta.as_ref().is_some_and(|m| !m.slices.is_empty())
                {
                    *map = map.next();
                }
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
    pub(crate) fn restart_trial(&mut self) {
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

    /// The recommender's pick: named slice candidates of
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
            for s in
                trial::named_candidates(&entry.text, &entry.meta.slices, self.mode, band, budget)
            {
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

/// One flattened tree node: range and document rank (sidebar rows,
/// plan `named-slices`).
struct FlatNode {
    start: usize,
    len: usize,
    doc: usize,
}

/// Depth of the node covering exactly `start..start+len` (root nodes are
/// level 0); `None` for joins and ranges outside the tree. The sidebar
/// indents two columns per level (plan `named-slices`).
fn node_depth(list: &[SliceNode], start: usize, len: usize) -> Option<usize> {
    for node in list {
        if node.start == start && node.len == len {
            return Some(0);
        }
        if let Some(d) = node_depth(&node.subs, start, len) {
            return Some(d + 1);
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests;
