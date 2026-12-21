//! Application state: owns the corpus, filters, current trial and session,
//! and routes keys/ticks into them. Rendering never mutates state (`ui.rs`).

use rand::SeedableRng;
use rand::rngs::SmallRng;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::corpus::{Corpus, Kind, SliceNode};
use typetrainer_core::engine::{KeyStamp, Session, ghost_pos, sliding_wpm};
use typetrainer_core::select::{
    Filter, Profile, RowSet, Settings, Sources, TextSets, select, weighted_sample,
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

mod config;
mod texts;

pub use config::{ConfigNav, ConfigPage, SetCol};
pub use texts::{ExplorerNav, Peek, TextsRow, source_label};

/// Which modal panel (if any) is on top of the current screen. Carries
/// the save/load dialogs' state (round 2 M8), so it is `Clone` but no
/// longer `Copy`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Overlay {
    /// No panel open.
    #[default]
    None,
    /// The Practice tab's `Esc` menu (plan `improved-config` M3): the
    /// run's own keys over the typing screen, clock paused until the
    /// first keystroke after it closes.
    Quick,
    /// The Recommender page's `s` dialog (round 2 M8): name the working
    /// profile. `enter` saves; while `confirm` is set the name already
    /// exists and a second `enter` overwrites it.
    ProfileSave {
        /// The name being typed.
        buf: String,
        /// The name exists — `enter` again overwrites.
        confirm: bool,
    },
    /// The Recommender page's `l` profile manager (round 2 M8, grown
    /// into a manager in round 3 M10): the saved profiles, `sel` the
    /// list cursor; `r` opens an inline rename over the marked row.
    ProfileLoad {
        /// The row the list cursor rests on.
        sel: usize,
        /// The row being renamed and the name being typed (round 3
        /// M10); `None` while the list itself has the keys.
        rename: Option<(usize, String)>,
    },
    /// The range picker `r` opens on a text page (plan `improved-ui`
    /// M3): the text's slice rows listed, `start`..=`end` the chosen
    /// span (`↑↓` the start cursor, `Shift+↑↓` the end), `enter` starts
    /// the run, `esc` cancels. The recommender's splitting rules do not
    /// apply — any span of nodes goes.
    RangePick {
        /// The picked text's corpus id.
        id: String,
        /// The row the start cursor rests on.
        start: usize,
        /// The row the end cursor rests on (inclusive).
        end: usize,
    },
}

/// Where the live run came from (plan `improved-ui` M3). The quick
/// menu answers a non-Recommender run differently: `n`/`p` (the
/// recommender's text-walk) are refused and `b` returns to the pick.
#[derive(Debug, Default, Clone, PartialEq)]
pub enum RunOrigin {
    /// The recommender's pick — the walk (`n`/`p`, `enter` on the end
    /// screen) is in force.
    #[default]
    Recommender,
    /// A slice span picked by hand on the Texts tab (plan
    /// `improved-ui` M3).
    Pick,
    /// A race against a stored run (plan `improved-ui` M4): the
    /// `Attempt` is the ghost — its keylog drives the recording cursor
    /// the practice renderer chases. Always a whole run of the stored
    /// slice; finishing records an ordinary attempt.
    Race(Attempt),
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

/// What a mouse press on the Stats or Texts tab was aimed at, already
/// resolved to a row of the app's own lists by [`crate::ui::stats_hit`]
/// and [`crate::ui::texts_hit`]: the geometry lives with the renderer,
/// the meaning lives here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The sidebar column's row `n` of whichever tab or text page is in
    /// view (row `0` is the busiest entry, or the text's own row on a
    /// page).
    Selector(usize),
    /// The run list's row `n` of the window it is showing.
    Run(usize),
    /// The escape strip's item `n` (plan `improved-config` M4): one item
    /// per `Esc` still pressed; clicking item `n` pops to that level.
    Strip(usize),
    /// The Texts tree's row `n` of the window it is showing (plan
    /// `texts-tab`): opens like `Enter` does.
    TextsRow(usize),
    /// The Config tab's page sidebar row `n` (plan `improved-config`):
    /// opens that page, the way `Alt+↑/↓` steps to it.
    ConfigPage(usize),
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
#[derive(Debug, Default, Clone, PartialEq, Eq)]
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
    /// The run-info page (a leaf view; the stack keeps what opened it) —
    /// the replay animated over the run's text, chart and summary.
    Replay(Replay),
    /// The text shown plainly — all of it, or with the run's slice
    /// highlighted (the row menu's *View Text* / *View Slice*, or `o`
    /// on a slice row). The slice map drawn over it is the app-wide
    /// [`App::texts_map`], not layer state (plan `improved-ui` M1).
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
    /// A crosslink marker (plan `texts-tab`): the *Go to Text* / *Go to
    /// slice* actions push it above the source tab's own layers, so the
    /// stack below stays intact and the destination tab's `Esc` walks
    /// back through it. While it is the top layer the destination tab
    /// shows its root; popping it returns to `from`.
    Link {
        /// The tab the marker leads back to.
        from: Screen,
    },
    /// One text's page on the Texts tab (plan `texts-tab`): the sidebar
    /// lists the text and its whole named slice tree, the body its
    /// metadata and a scrollable preview. The slice map riding over it
    /// is the tab's [`App::texts_map`], not page state.
    TextsPage {
        /// The corpus id.
        id: String,
        /// The highlighted sidebar row: `0` the text, `k` the `k`th
        /// slice node.
        entry: usize,
        /// The first visible line of the wrapped preview.
        scroll: u16,
    },
}

/// How the text viewer overlays the slice tree (plan `named-slices`
/// M8): what `v` cycles through, off → markings → colours → both. One
/// mode app-wide, persisted (plan `improved-ui` M1).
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
    /// The next state of the `v` cycle.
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

    /// The footer's word for this state — what `v` switches *to*.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Markings => "marks",
            Self::Colours => "colours",
            Self::Both => "both",
        }
    }

    /// The word [`Settings`] stores for this state
    /// ([`typetrainer_core::select::Settings::slice_map`]).
    ///
    /// [`Settings`]: typetrainer_core::select::Settings
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Markings => "markings",
            Self::Colours => "colours",
            Self::Both => "both",
        }
    }

    /// The state a saved word names; `None` and unknown words are the
    /// reader default, as if the file had never seen a map.
    #[must_use]
    pub fn parse(word: Option<&str>) -> Self {
        match word {
            Some("markings") => Self::Markings,
            Some("colours") => Self::Colours,
            Some("both") => Self::Both,
            _ => Self::Off,
        }
    }
}

/// The run menu's actions (owner review 2026-12-21, plan `improved-ui`):
/// the info page and the race lead, the two focus keys follow, and the
/// two *Go to* jumps cross to the Texts tab. Each mirrors a hotkey on
/// the run list (`w · r · s · S`), so the menu is the discoverable form
/// of the same six moves.
pub const RUN_MENU_ITEMS: [&str; 6] = [
    "View Run Info",
    "Race Against",
    "Focus Text",
    "Focus Slice",
    "Go to Slice",
    "Go to Text",
];

/// What a [`Layer::Menu`] popup is about, and which actions it offers
/// (round 10, owner: the sidebar rows get an interaction menu on
/// `Alt+Enter`; the 2026-12-21 review replaced *View Text* / *View
/// Slice* with the *Go to* jumps — run info and the Texts page carry
/// what the plain viewer used to).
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
            Self::Selector(SelectorRow::Slice(..)) => &["Open", "Go to Slice", "Go to Text"],
            Self::Selector(SelectorRow::Text(_)) => &["Open", "Go to Text"],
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

/// A finished run, played back on its **run-info page** (plan
/// `improved-ui` M2): the practiced text on the left with the keystrokes
/// unrolling over it, the run's speed chart and summary on the right.
/// The recorded keystrokes ride a clock the event loop feeds — `Session`
/// is not involved, nothing is typed, and a replay is never recorded
/// (owner: re-typing is a later, separate feature).
#[derive(Debug, Clone)]
pub struct Replay {
    /// The corpus id it was typed in, named on the panel even when the
    /// text itself is gone.
    pub text_id: String,
    /// The practiced slice, resolved from the corpus. `None` = that text is
    /// no longer installed, which the viewer says instead of crashing.
    pub text: Option<String>,
    /// The stored run: the page's summary (words, chars, time, incorrect,
    /// accuracy, net wpm) and the speed chart both read it (plan
    /// `improved-ui` M2).
    pub attempt: Attempt,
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
    /// (`None` when the corpus no longer carries the text). It opens on
    /// the **finished run, paused** (owner review 2026-12-21): the run
    /// shown whole and coloured, the chart full — nothing greys until
    /// `space` rewinds it and plays.
    #[must_use]
    pub fn new(attempt: &Attempt, text: Option<String>) -> Self {
        let keys = attempt.keys.clone();
        let t = keys.iter().map(|key| key.at).fold(0.0, f64::max);
        Self {
            text_id: attempt.text_id.clone(),
            attempt: attempt.clone(),
            text,
            speed: 1.0,
            playing: false,
            start: attempt.start,
            keys,
            t,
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

    /// The summary's word count: the words of the practiced slice; a text
    /// that left the corpus falls back to the WPM reading (five chars a
    /// word, plan `improved-ui` M2).
    #[must_use]
    pub fn words(&self) -> usize {
        match &self.text {
            Some(text) => text.split_whitespace().count(),
            None => self.attempt.len.div_ceil(5),
        }
    }

    /// The summary's incorrect count: the keystrokes the recording marks
    /// as misses (plan `improved-ui` M2).
    #[must_use]
    pub fn incorrect(&self) -> usize {
        self.keys.iter().filter(|key| !key.ok).count()
    }
}

/// The recorded run's speed trace as `(t, wpm)` points — the same reading
/// as the practice chart ([`sliding_wpm`]'s 5 s sliding average of the
/// correct keystrokes, sampled like [`Session::speed_series`]), asked of
/// a stored keylog instead of a live session (plan `improved-ui` M2).
/// `dur_s` is the run's length; an empty log or a zero duration — a line
/// from before keystrokes were kept — has no trace and no points.
#[must_use]
pub fn run_wpm_series(keys: &[KeyRecord], dur_s: f64) -> Vec<(f64, f64)> {
    if keys.is_empty() || dur_s <= 0.0 {
        return Vec::new();
    }
    // The practice chart's own sampling: about 200 buckets, never finer
    // than 0.05 s nor coarser than 0.25 s.
    let step = (dur_s / 200.0).clamp(0.05, 0.25);
    let stamps: Vec<KeyStamp> = keys
        .iter()
        .map(|key| KeyStamp {
            at_secs: key.at,
            pos: key.pos,
            correct: key.ok,
            typed: key.typed,
        })
        .collect();
    let mut t = 0.0;
    sliding_wpm(&stamps, 5.0, step, dur_s)
        .into_iter()
        .map(|wpm| {
            t += step;
            (t.min(dur_s), wpm)
        })
        .collect()
}

/// The chip universe of the Recommender page's filter rows, as
/// [`App::source_chips`] builds them: tallied `(value, entry count)` with
/// zero-count entries for selected values the active set no longer holds.
/// Owned so a panel draw or a key handler can hold it while it edits the
/// draft.
#[derive(Debug, Default)]
pub struct SourceChips {
    /// Language chips, busiest first.
    pub languages: Vec<(String, usize)>,
    /// Category chips, busiest first.
    pub categories: Vec<(String, usize)>,
}

/// Editing state behind the configuration screen; committed on `Esc`.
/// The Recommender page is **one panel** (plan `improved-config` round 2
/// M8): the active set, the five criteria, and the filters header behind
/// which the two vertical filter lists fold (round 3 M10/M11) — one
/// cursor walks the seven rows top-down, and the fold lives *inside* the
/// filters row the way the tree lives inside the sets page. A commit
/// writes [`Draft::rows`] and [`Draft::sources`] back into the App.
#[derive(Debug, Clone)]
pub struct Draft {
    /// The five criteria, as drafted.
    pub rows: RowSet,
    /// The filter values being toggled on the two lists.
    pub sources: Sources,
    /// The filter value cursor: an index into the list named by
    /// [`Draft::filters_col`], re-read modulo that list's length.
    pub chip: usize,
    /// Which row the cursor is on across the whole panel, 0-based and
    /// always `0..Draft::ROWS`: [`Draft::SET`], then the five criteria
    /// in [`RowSet::rows`] order, then [`Draft::FILTERS`].
    pub row: usize,
    /// Whether the row under the cursor is *selected* — `enter` toggles it,
    /// and only a selected criterion answers the arrows: `↑`/`↓` move its
    /// relevance, `←`/`→` its slider. Unselected, the arrows walk the cursor.
    pub edit: bool,
    /// Whether the two filter lists are showing below the header
    /// (round 3 M10). Runtime-only view state: re-seeded collapsed on
    /// every visit, never persisted, never part of a profile.
    pub filters_open: bool,
    /// Whether the keyboard is *inside* the open lists or on the header
    /// (round 3 M11) — the fold is a level of the cursor's path, not a
    /// row; only meaningful while [`Draft::filters_open`].
    pub filters_in: bool,
    /// Which list the value cursor is on (round 3 M11) — the twin of the
    /// sets page's list/tree columns.
    pub filters_col: FiltersCol,
}

/// Which of the two vertical filter lists inside the open fold holds the
/// cursor (round 3 M11). Types first, languages below — stacked, as the
/// sets page stacks its columns' rows.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FiltersCol {
    /// The categories the set's texts carry.
    #[default]
    Types,
    /// The languages of the texts the types admit.
    Languages,
}

impl Draft {
    /// The panel's row count: set, five criteria, the filters header.
    /// The filter lists are no rows (round 3 M11) — the fold lives
    /// inside the header, so the walk is seven wide open or shut.
    pub const ROWS: usize = 7;
    /// The row that names the active text set; `←`/`→` cycle it.
    pub const SET: usize = 0;
    /// The filters header: `enter` or `→` opens the lists and steps in,
    /// `←` steps back out (and closes from the header), and its summary
    /// names what the lists currently admit.
    pub const FILTERS: usize = 6;

    /// What the folded filters currently admit, in a phrase: the chosen
    /// values by name (`songs · en`, types first), or `all texts` while
    /// both lists are empty — the filters header's summary (round 3 M10).
    #[must_use]
    pub fn filters_summary(&self) -> String {
        let picked: Vec<&str> = self
            .sources
            .categories
            .iter()
            .chain(&self.sources.languages)
            .map(String::as_str)
            .collect();
        if picked.is_empty() {
            return "all texts".to_owned();
        }
        picked.join(" · ")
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

/// Consecutive shifted-letter misses that suggest the user has Caps Lock
/// on (raw-mode terminals expose no real caps state, hence the heuristic).
const CAPS_STREAK: u32 = 3;

pub struct App {
    pub corpus: Corpus,
    pub filter: Filter,
    /// The chosen pool (the committed half of what the panel's type and
    /// language filter rows toggle): `filter`'s language and category
    /// lists always mirror it, while the CLI's id-prefix lists stay
    /// untouched by the tab.
    pub sources: Sources,
    /// What the user wants the next pick to look like (the committed half
    /// of [`App::draft`]); the Recommender page edits a draft of it.
    pub rows: RowSet,
    /// The user's named text sets and which one gates the pool (plan
    /// `improved-config`); the sets page edits it directly — its edits
    /// commit at once, there is no draft.
    pub sets: TextSets,
    /// The named profiles read from disk, kept whole so a save never
    /// drops them; `s`/`l` dialogs (round 2 M8) edit the list.
    pub profiles: Vec<Profile>,
    /// The name the working profile was last saved or loaded under;
    /// `None` reads as *unsaved* in the headline. Every edit of the
    /// working profile clears it (round 2 M8).
    pub profile_name: Option<String>,
    pub mode: TrialMode,
    pub trial: Trial,
    pub session: Session,
    pub overlay: Overlay,
    /// Where the live run came from (plan `improved-ui` M3): a run the
    /// user picked by hand answers its quick menu and end screen
    /// differently from the recommender's walk.
    pub run_origin: RunOrigin,
    /// The pair tabs' navigation stack as it stood when a hand-picked
    /// run or a race set off (owner review 2026-12-21: "After a manual
    /// run/race and returning to the menu, the escape stack should
    /// persist"). `goto` clears the stack for the run itself, so the
    /// way back is kept here and [`App::back_to_origin`] puts the whole
    /// breadcrumb trail back; the recommender's runs never fill it.
    pub(crate) run_nav_return: Vec<Layer>,
    pub screen: Screen,
    /// Where the Config tab stands: the page stack and (M2) its pages'
    /// cursors (plan `improved-config`).
    pub config_nav: ConfigNav,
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
    /// The slice map every text preview rides on — the Texts tab's and
    /// Stats' viewers alike (owner, `texts-tab` review round 3; one
    /// app-wide mode since plan `improved-ui` M1): a *viewing mode*,
    /// kept as you switch entries and screens, `v` cycles it, and the
    /// settings file keeps it across runs.
    pub texts_map: SliceMap,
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
        rows: RowSet,
        mode: TrialMode,
        preferred_id: Option<&str>,
    ) -> Option<Self> {
        Self::with_rng(
            corpus,
            filter,
            rows,
            mode,
            preferred_id,
            SmallRng::seed_from_u64(dart_seed(std::env::var("TYPETRAINER_SEED").ok())),
        )
    }

    /// [`App::new`] with an explicit RNG (deterministic tests).
    #[must_use]
    pub fn with_rng(
        corpus: Corpus,
        filter: Filter,
        rows: RowSet,
        mode: TrialMode,
        preferred_id: Option<&str>,
        mut rng: SmallRng,
    ) -> Option<Self> {
        let entry = preferred_id
            .and_then(|id| corpus.find(id))
            .or_else(|| select(&corpus, &filter, &rows, &mut rng))?;
        let trial = trial::build(entry, mode, rows.slice_budget());
        let session = Session::new(trial.text.clone());
        // The pool the tab will show is the one the (already merged — CLI
        // flags plus saved file, see `main.rs`) filter carries.
        let sources = Sources::from_filter(&filter);
        Some(Self {
            corpus,
            filter,
            sources: sources.clone(),
            rows,
            sets: TextSets::default(),
            profiles: Vec::new(),
            profile_name: None,
            mode,
            trial,
            session,
            overlay: Overlay::default(),
            run_origin: RunOrigin::default(),
            run_nav_return: Vec::new(),
            screen: Screen::default(),
            config_nav: ConfigNav::default(),
            viewport: ratatui::layout::Rect::ZERO,
            draft: Draft {
                rows,
                sources,
                chip: 0,
                row: 0,
                edit: false,
                filters_open: false,
                filters_in: false,
                filters_col: FiltersCol::default(),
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
            texts_map: SliceMap::Off,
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
            Overlay::None => match self.screen {
                Screen::Practice => self.on_practice_key(key),
                Screen::Config => self.on_config_key(key),
                Screen::Texts => self.on_texts_key(key),
                Screen::Stats => self.on_stats_key(key),
                Screen::Help => self.on_help_key(key.code),
            },
            Overlay::Quick => self.on_quick_key(key),
            Overlay::ProfileSave { .. } => self.on_profile_save_key(key),
            Overlay::ProfileLoad { .. } => self.on_profile_load_key(key),
            Overlay::RangePick { .. } => self.on_range_pick_key(key),
        }
    }

    /// `Esc` on the Practice tab: the quick menu over the run (plan
    /// `improved-config` M3). The clock pauses like any other detour;
    /// the Config tab itself is one `Tab` away.
    fn open_quick(&mut self) {
        self.session.pause();
        self.overlay = Overlay::Quick;
    }

    /// The quick menu's keys: `Esc`/`Enter` close it back to typing
    /// (the clock stays paused until the first keystroke, exactly as
    /// after any tab), `n`/`p`/`m`/`r` act on the run and keep the
    /// menu open so it names the new text, and the shell's crosslinks
    /// (`Tab`, `?`, `q`, `f`) still work over it. A run the user picked
    /// by hand (plan `improved-ui` M3) has no recommender walk to walk:
    /// `n`/`p` are refused there and `b` quits the run back onto its
    /// text's page.
    fn on_quick_key(&mut self, key: KeyEvent) {
        if self.shell_keys(key.code) {
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.overlay = Overlay::None,
            KeyCode::Char('n') if matches!(self.run_origin, RunOrigin::Recommender) => {
                self.next_text();
            }
            KeyCode::Char('p') if matches!(self.run_origin, RunOrigin::Recommender) => {
                self.prev_text();
            }
            KeyCode::Char('b') => self.back_to_origin(),
            KeyCode::Char('m') => self.cycle_mode(),
            KeyCode::Char('r') => self.restart_trial(),
            _ => {}
        }
    }

    /// `b` in the quick menu and `enter` on the end screen of a picked
    /// or raced run (plan `improved-ui` M3, M4): the run is **quit** —
    /// nothing is recorded, attempts land only when a run finishes — and
    /// the app lands back where the run began: a pick returns to the
    /// Texts page of its text (its slice focused when the run's range
    /// names a node), a race to the Stats tab, whose list heads with
    /// the run it was chasing (and now, if it was finished, with its
    /// own record too). The Recommender's own runs have nowhere to be
    /// returned to; the key does nothing for them (the end screen's
    /// `enter` walks on).
    ///
    /// Left from its **graph** (the run finished, owner hot fix
    /// 2026-12-21) the screen closes behind you: Practice resets to a
    /// fresh recommender run and any *back to practice* marker of the
    /// walk goes with it, so `Tab`/`Esc` on the tab find typing again —
    /// a race or a pick never strands the tab on its finished graph.
    /// Left mid-run the trial merely restarts and keeps its origin: a
    /// walk back re-runs it (M3).
    pub(crate) fn back_to_origin(&mut self) {
        if matches!(self.run_origin, RunOrigin::Recommender) {
            return;
        }
        self.overlay = Overlay::None;
        let origin = std::mem::replace(&mut self.run_origin, RunOrigin::Recommender);
        let closed_graph = self.session.is_finished();
        // Where the run stood, read **before** a reset re-cuts the trial.
        let run_text = self.trial.text_id.clone();
        let run_slice = (self.trial.start, self.trial.text.chars().count());
        if closed_graph {
            self.next_text();
            self.restart_trial();
        } else {
            self.run_origin = origin.clone();
            self.restart_trial();
        }
        if let RunOrigin::Race(attempt) = &origin {
            let attempt = attempt.clone();
            // The escape stack the race took away (owner review
            // 2026-12-21): the page walked into before the race is
            // put back exactly as it stood, menu aside.
            let saved = std::mem::take(&mut self.run_nav_return);
            self.goto(Screen::Stats);
            self.nav = saved;
            if closed_graph {
                self.forget_the_graph();
            }
            // The list may have re-sorted under the fresh attempt:
            // walk back to the same place by identity (owner review
            // 2026-12-21), not the index left behind.
            self.refocus_stats_after(&attempt);
            return;
        }
        let saved = std::mem::take(&mut self.run_nav_return);
        if !saved.is_empty() {
            // A hand-picked run goes back to the very page its `r`
            // stood on, the whole breadcrumb trail with it — the same
            // persistence the race return gets.
            self.session.pause();
            self.screen = Screen::Texts;
            self.nav = saved;
            if closed_graph {
                self.forget_the_graph();
            }
            return;
        }
        self.goto_texts_text(&run_text, Some(run_slice));
        if closed_graph {
            self.forget_the_graph();
        }
    }

    /// Retire every *back to practice* marker from the stack: the run
    /// closed its graph screen (owner hot fix 2026-12-21) and Practice
    /// now holds a fresh recommender run — the strip may not promise a
    /// walk back onto a screen that no longer exists.
    fn forget_the_graph(&mut self) {
        self.nav.retain(|layer| {
            !matches!(
                layer,
                Layer::Link {
                    from: Screen::Practice
                }
            )
        });
    }

    /// Where the recording of a race stands (plan `improved-ui` M4), as
    /// an index into the **trial's** text — the ghost's whole-text
    /// position offset by the slice's start, pinned to the end once the
    /// log has played out. `None` unless the live run is a race; the
    /// clock is the session's own, so pausing (a tab, the quick menu)
    /// holds the recording beside you.
    #[must_use]
    pub fn race_ghost(&self) -> Option<usize> {
        let RunOrigin::Race(attempt) = &self.run_origin else {
            return None;
        };
        let at_s = self.session.elapsed_secs();
        let whole = ghost_pos(attempt.keys.iter().map(|k| (k.at, k.pos)), at_s)
            .unwrap_or(attempt.start + attempt.len);
        Some(
            whole
                .saturating_sub(self.trial.start)
                .min(self.trial.text.chars().count()),
        )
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
        // The quick menu belongs to the run it opened over: any tab
        // change closes it (plan `improved-config` M3).
        self.overlay = Overlay::None;
        if self.screen == Screen::Config && screen != Screen::Config {
            // Leaving the Recommender page with an edited draft still
            // applies it (plan `improved-config`).
            self.leave_recommender();
        }
        let shared_pair = matches!(
            (self.screen, screen),
            (Screen::Stats | Screen::Texts, Screen::Stats | Screen::Texts)
        );
        if !shared_pair {
            self.nav.clear();
        }
        if screen == Screen::Config {
            // A fresh visit to the tab rests on its home page, and the
            // Recommender page shows the configuration in force.
            self.config_nav = ConfigNav::default();
            self.seed_draft();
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
    /// On the end screen `Enter` jumps straight to the next text and `t`/`s`
    /// crosslink to the Texts and Stats tabs (plan `improved-ui` M1).
    ///
    /// No keystroke is silently refused while a run is live: `Enter` is the
    /// whitespace keystroke it looks like (it seals a line break the way a
    /// space seals a word, and counts as a mistake where a letter belongs),
    /// and `Ctrl-D` ends a *timed* run — but only a clean one, so a run can
    /// never end with a mistake in it (`Session::try_finish`).
    fn on_practice_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.open_quick(),
            // The tab bar is reachable from typing: `Tab` is not a keystroke
            // here (a tab character is typed as `Ctrl-I` on most terminals, and
            // the corpus has none), so it navigates instead of doing nothing.
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Backspace => self.session.on_backspace(),
            KeyCode::Enter if self.session.is_finished() => {
                // The end screen's `enter` walks the recommender on —
                // unless the run was picked by hand, where it does what
                // `b` does: back to the text the pick came from (plan
                // `improved-ui` M3).
                if matches!(self.run_origin, RunOrigin::Recommender) {
                    self.next_text();
                } else {
                    self.back_to_origin();
                }
            }
            // The results screen's crosslinks (plan `improved-ui` M1):
            // `t` opens the practiced text on the Texts tab, focused on
            // its first slice node (the plain text when it has none);
            // `s` scopes the Stats by-type chain to that text — the run
            // just finished leads its list. (Round 2 M6 once removed a
            // finished-run `s`; the owner asked for it back, aimed at
            // the text rather than the tab.)
            KeyCode::Char('t') if self.session.is_finished() => {
                let id = self.trial.text_id.clone();
                let first = self
                    .texts_page_rows(&id)
                    .into_iter()
                    .find_map(|(row, _)| match row {
                        TextsRow::Slice(start, len) => Some((start, len)),
                        _ => None,
                    });
                self.goto_texts_text(&id, first);
            }
            KeyCode::Char('s') if self.session.is_finished() => {
                let id = self.trial.text_id.clone();
                self.goto_stats_row(&TextsRow::Text(id));
                // The way back the text page has always had (owner
                // review 2026-12-21): a crosslink marker rides above
                // the landed scope, so one `Esc` on Stats comes back
                // to the graph that jumped.
                if self.screen == Screen::Stats {
                    self.nav.push(Layer::Link {
                        from: Screen::Practice,
                    });
                }
            }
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

    /// Help-tab keys: reading, not editing — the same ways out as every other
    /// tab, plus the two overlays that are reachable from anywhere.
    fn on_help_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Enter => self.goto_practice(),
            KeyCode::Tab => self.cycle_tab(true),
            KeyCode::BackTab => self.cycle_tab(false),
            KeyCode::Char('q') => self.should_quit = true,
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
    pub(crate) fn page_rows(&self, id: &str) -> Vec<(SelectorRow, usize)> {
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

    /// The tab the location bar and the escape strip show: a text page
    /// belongs to the tab it was opened from (round 10), so its path
    /// reads in that tab's order.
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
    #[must_use]
    pub(crate) fn text_slice(&self, id: &str, selected: usize) -> Option<(usize, usize)> {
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

    /// The page entry `k > 0` stands on the `k-1`th row of
    /// [`App::page_rows`] — the inverse of [`App::text_slice`], for code
    /// that knows a slice and needs the row to focus (the focus keys,
    /// the race return, the crosslink landing). A range that names no
    /// row of the page settles on the text row.
    fn page_entry_for(&self, id: &str, slice: (usize, usize)) -> usize {
        self.page_rows(id)
            .into_iter()
            .position(|(row, _)| row == SelectorRow::Slice(slice.0, slice.1))
            .map_or(0, |at| at + 1)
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

    /// The descended part of the Stats chain (round 14, owner: "The
    /// navigator bar should not show the By Types or By languages —
    /// that is clear from the type of text that follows"): only what the
    /// chain has actually descended (kind then language on by type,
    /// language then kind on by lang) and the open text page's name —
    /// dictionary human names throughout. [`App::location`] leads it
    /// with the tab's own `Statistics`.
    #[must_use]
    pub(crate) fn stats_path(&self) -> Vec<String> {
        let mut out = Vec::new();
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

    /// The escape strip (plan `improved-config` M4, replacing the crumb
    /// mirror): one item per `Esc` still pressed to climb out of the
    /// stack the tab in view is holding, bottom of the stack first —
    /// the rightmost item is what the next `Esc` pops, and the strip
    /// shrinks from the right as they go. A navigation action pushes
    /// one onto the right; a tab switch resets it to the new tab's
    /// stack (the strip reads the state, so it never needs pushing).
    /// It names what `Esc` unwinds, never where the eye stands — that
    /// is the top [`App::location`] bar's job. An empty strip means the
    /// tab holds nothing above its own root.
    #[must_use]
    pub fn escape_strip(&self) -> Vec<String> {
        match self.screen {
            // The quick menu is the only thing `Esc` pops on Practice.
            Screen::Practice => {
                if self.overlay == Overlay::Quick {
                    vec!["type on".to_owned()]
                } else {
                    Vec::new()
                }
            }
            // The pages pushed over the tab's home, oldest first; an
            // open save/load dialog floats above them all (round 2 M8).
            Screen::Config => {
                let mut items: Vec<String> = self
                    .config_nav
                    .stack
                    .iter()
                    .map(|page| page.label().to_owned())
                    .collect();
                match self.overlay {
                    Overlay::ProfileSave { .. } => items.push("save".to_owned()),
                    Overlay::ProfileLoad { .. } => items.push("load".to_owned()),
                    _ => {}
                }
                items
            }
            Screen::Texts => self.texts_escape_steps(),
            Screen::Stats => {
                let mut out = self.stats_path();
                // The leaf views float above the page; the run menu is
                // not a place, so it never enters the strip. A marker
                // from another tab's jump names the way back (results'
                // `s`, owner review 2026-12-21).
                match self.nav.last() {
                    Some(Layer::Replay(_)) => out.push("Run info".to_owned()),
                    Some(Layer::Viewer { .. }) => out.push("Text".to_owned()),
                    Some(&Layer::Link { from }) => out.push(format!("back to {}", from.label())),
                    _ => {}
                }
                out
            }
            Screen::Help => Vec::new(),
        }
    }

    /// A strip click (plan `improved-config` M4): pop levels until the
    /// clicked item is the deepest one — the walk is the `Esc` walk,
    /// one press at a time, so every level in between stays consistent.
    /// The deepest item names where you already are, so it asks for
    /// nothing; a press that would leave the tab ends the walk.
    pub fn pop_strip(&mut self, i: usize) {
        let from = self.screen;
        // One iteration per item, plus room for the pops that carry no
        // item of their own (a menu floating above the strip's levels).
        let budget = self.escape_strip().len() + 2;
        for _ in 0..budget {
            if self.screen != from || self.escape_strip().len() <= i + 1 {
                break;
            }
            self.on_key(KeyCode::Esc.into());
        }
    }

    /// The *logical location* shown in the headline: `Statistics > English`,
    /// `Statistics > Poetry > English > The Tyger`, `Statistics > The
    /// Tyger > Slice 0-11`, `Statistics > All runs` one step out — the
    /// descended chain path (whose leading `Statistics` is this line's
    /// own first word), then the highlighted row's name (the scope one
    /// level below the chain) or the open page's slice, all in
    /// dictionary human names (owner, 2026-12-19; round 14 dropped the
    /// redundant `By Type`/`By lang` word — the names below say which
    /// tab it is). A released scope (round 10: the root stepped back)
    /// stops at `All runs`. The run menu is not a place, so it leaves
    /// the location at the page below; replay and the text view append
    /// theirs. The Config tab answers `Config > Recommender` or
    /// `Config > Text sets` — the tab and its focused page. A plain
    /// label — escaping is the bottom strip's job.
    #[must_use]
    pub fn location(&self) -> Vec<String> {
        if self.screen == Screen::Texts {
            return self.texts_location();
        }
        // The tab and the page whose body fills the right column —
        // "where you are", while the strip below says "how out"
        // (plan `improved-config`).
        if self.screen == Screen::Config {
            return vec![
                "Config".to_owned(),
                self.config_nav.top().label().to_owned(),
            ];
        }
        let mut parts = vec!["Statistics".to_owned()];
        parts.extend(self.stats_path());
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
            Some(Layer::Replay(_)) => parts.push("Run info".to_owned()),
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
    /// actions popup — *Go to Text* and *Run info* (round 10, owner).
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
    /// *Open* for a kind or language, *Open* and *Go to Text* for a
    /// text, *Open*, *Go to Slice* and *Go to Text* for a slice (owner
    /// review 2026-12-21). `o`/`Alt+→` keep opening the row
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
    /// return you to the previous option"); *Go to Text* crosses to the
    /// Texts tab above a `Link` marker, leaving the menu in place for
    /// `Esc` to return to (plan `texts-tab` — it used to clear the
    /// stack and move the stats sidebar). A selector menu pops itself
    /// first and then does what the row's keys do.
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
                        let replay = Replay::new(&attempt, self.slice_text(&attempt));
                        self.nav.push(Layer::Replay(replay));
                    }
                    1 => self.race_attempt(&attempt),
                    2 => self.focus_stats_text(&attempt.text_id),
                    3 => self.focus_stats_slice(&attempt),
                    4 => {
                        self.goto_texts_text(&attempt.text_id, Some((attempt.start, attempt.len)));
                    }
                    5 => self.goto_texts_text(&attempt.text_id, None),
                    _ => {}
                }
            }
            MenuTarget::Selector(row) => {
                self.nav.pop();
                match (row, item) {
                    // *Go to Text* crosses to the Texts tab on the
                    // row's text; *Go to Slice* focuses the row's own
                    // node there (owner review 2026-12-21 — these two
                    // replace the old *View Text* / *View Slice*, run
                    // info and the Texts page carrying what the plain
                    // reader used to).
                    (SelectorRow::Text(id), 1) => self.goto_texts_text(&id, None),
                    (SelectorRow::Slice(start, len), 1) => {
                        let Some((id, _)) = self.stats_page() else {
                            return;
                        };
                        let id = id.clone();
                        self.goto_texts_text(&id, Some((start, len)));
                    }
                    (SelectorRow::Slice(..), 2) => {
                        let Some((id, _)) = self.stats_page() else {
                            return;
                        };
                        let id = id.clone();
                        self.goto_texts_text(&id, None);
                    }
                    // *Open* is what the row's own open keys do, so it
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
                self.texts_map = SliceMap::Both;
                self.nav.push(Layer::Viewer {
                    meta: self.corpus.find(&id).map(|entry| entry.meta.clone()),
                    text_id: id.clone(),
                    text: self.text_of(&id),
                    slice: Some((start, len)),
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
        // A page's `Alt+→` opens its highlighted row (owner review
        // 2026-12-21: with `v` retired this is the page's view toggle —
        // a slice row opens its reader, the text row is already in
        // view). Only when the page is the topmost layer: a Texts layer
        // above belongs to the other tab, and Stats shows its root.
        let page_top = matches!(self.nav.last(), Some(Layer::Text { .. }));
        if self.stats_page().is_some() && !page_top {
            return;
        }
        let row = self.selector_selected();
        self.open_selector_row(row);
    }

    /// The selection hotkeys (round 12, owner: "Add hotkeys in the
    /// statistics menu"; re-aimed by the 2026-12-21 review, which
    /// dropped `v` — run info and the *Go to* jumps carry its jobs):
    /// `w` opens the selected run's info page, `r` races it, `t` jumps
    /// to the highlighted slice's node — else the selected run's text —
    /// on the Texts tab, and `s` / `S` focus the sidebar on the
    /// selected run's text · slice. The same actions the run menu
    /// offers, without the menu. `true` when the char was one of them.
    fn on_selection_hotkey(&mut self, c: char) -> bool {
        match c {
            'w' => self.replay_selected_run(),
            // `r` races the run (plan `improved-ui` M4).
            'r' => self.race_selected_run(),
            // `t` follows the sidebar (owner review 2026-12-21): a
            // selected slice row crosses to the Texts tab focused on
            // that node; otherwise the selected run's text opens there.
            't' => {
                let slice = self
                    .stats_page()
                    .and_then(|(id, entry)| self.text_slice(id, entry).map(|s| (id.clone(), s)));
                if let Some((id, (start, len))) = slice {
                    self.goto_texts_text(&id, Some((start, len)));
                } else {
                    let Some(attempt) = self.selected_run() else {
                        return true;
                    };
                    self.goto_texts_text(&attempt.text_id, None);
                }
            }
            // `s` / `S` focus the sidebar on the selected run's text ·
            // slice — staying on Stats (owner review 2026-12-21; the
            // old crosslink lives on as the run menu's *Go to Slice*).
            's' => {
                let Some(attempt) = self.selected_run() else {
                    return true;
                };
                self.focus_stats_text(&attempt.text_id);
            }
            'S' => {
                let Some(attempt) = self.selected_run() else {
                    return true;
                };
                self.focus_stats_slice(&attempt);
            }
            _ => return false,
        }
        true
    }

    /// `s` on a record (owner review 2026-12-21): focus the sidebar on
    /// the record's text **in the current tab** — the chain descends by
    /// identity, so a list that re-sorted underneath still lands on the
    /// right rows, and the text row stands highlighted with its runs as
    /// the scoped list. No tab crossing, no page: one `Alt+←` per level
    /// walks back out.
    pub(crate) fn focus_stats_text(&mut self, id: &str) {
        self.descend_chain_to(id);
        if self.stats_page().is_some() {
            self.close_text_page();
        }
        self.stats_scope = StatsScope::Row;
        let row = self
            .selector_rows()
            .iter()
            .position(|(r, _)| *r == SelectorRow::Text(id.to_owned()))
            .unwrap_or(0);
        self.set_selector_selected(row);
    }

    /// `Shift+S` on a record: the [`App::focus_stats_text`] descent,
    /// then the text's **page** opens with the record's own slice row
    /// focused; a range that names no row of the page settles on the
    /// text row.
    pub(crate) fn focus_stats_slice(&mut self, attempt: &Attempt) {
        self.descend_chain_to(&attempt.text_id);
        if self.stats_page().is_some() {
            self.close_text_page();
        }
        self.stats_scope = StatsScope::Row;
        let entry = self.page_entry_for(&attempt.text_id, (attempt.start, attempt.len));
        self.nav.push(Layer::Text {
            id: attempt.text_id.clone(),
            entry,
        });
        self.stats_selected = 0;
    }

    /// Walk the **active tab's** chain down to `id`'s text by identity:
    /// the kind and language names come off the id itself, and each
    /// level's remembered row is the position of the name it names in
    /// the list as it stands now.
    fn descend_chain_to(&mut self, id: &str) {
        let kind = series::category_of(id).to_owned();
        let lang = series::language_of(id).to_owned();
        let pos = |list: &[(String, usize)], want: &str| {
            list.iter().position(|(name, _)| name == want).unwrap_or(0)
        };
        let mut chain = ChainNav {
            kind: Some(kind.clone()),
            lang: Some(lang.clone()),
            ..ChainNav::default()
        };
        chain.sel[2] = pos(
            &series::texts_by(&self.attempts, Some(&kind), Some(&lang), self.sort),
            id,
        );
        match self.sidebar_tab {
            SidebarTab::Type => {
                chain.sel[0] = pos(&series::kinds(&self.attempts, self.sort), &kind);
                chain.sel[1] = pos(
                    &series::languages_in(&self.attempts, &kind, self.sort),
                    &lang,
                );
                self.stats_type = chain;
            }
            SidebarTab::Lang => {
                chain.sel[0] = pos(&series::languages(&self.attempts, self.sort), &lang);
                chain.sel[1] = pos(&series::kinds_in(&self.attempts, &lang, self.sort), &kind);
                self.stats_lang = chain;
            }
        }
    }

    /// Where a raced run returns to (owner review 2026-12-21): **the
    /// same place, not the same index** — its finish added a run to the
    /// log, so a list ordered by run count may have shuffled beneath
    /// the cursor. Every chain level re-points at the row its name
    /// still names, the text row is re-found by id, a page's entry
    /// re-focuses the raced slice, and the run list lands on the run
    /// that was raced.
    fn refocus_stats_after(&mut self, attempt: &Attempt) {
        let pos = |list: &[(String, usize)], want: &str| {
            list.iter().position(|(name, _)| name == want).unwrap_or(0)
        };
        // by type: kinds ▸ languages ▸ texts; by lang: the same pair
        // the other way round. Levels without a remembered name keep
        // their row — the root lists hold no identity to lose.
        let type_chain = &self.stats_type;
        let (tk, tl) = (type_chain.kind.clone(), type_chain.lang.clone());
        if let Some(kind) = tk {
            self.stats_type.sel[0] = pos(&series::kinds(&self.attempts, self.sort), &kind);
            if let Some(lang) = tl {
                self.stats_type.sel[1] = pos(
                    &series::languages_in(&self.attempts, &kind, self.sort),
                    &lang,
                );
                self.stats_type.sel[2] = pos(
                    &series::texts_by(&self.attempts, Some(&kind), Some(&lang), self.sort),
                    &attempt.text_id,
                );
            }
        }
        let lang_chain = &self.stats_lang;
        let (ll, lk) = (lang_chain.lang.clone(), lang_chain.kind.clone());
        if let Some(lang) = ll {
            self.stats_lang.sel[0] = pos(&series::languages(&self.attempts, self.sort), &lang);
            if let Some(kind) = lk {
                self.stats_lang.sel[1] =
                    pos(&series::kinds_in(&self.attempts, &lang, self.sort), &kind);
                self.stats_lang.sel[2] = pos(
                    &series::texts_by(&self.attempts, Some(&kind), Some(&lang), self.sort),
                    &attempt.text_id,
                );
            }
        }
        // A page on the raced text re-focuses its entry on the raced
        // slice; one on any other text is this tab's own browsing and
        // its rows never moved.
        let raced_page = self
            .stats_page()
            .is_some_and(|(id, _)| *id == attempt.text_id);
        if raced_page {
            let entry = self.page_entry_for(&attempt.text_id, (attempt.start, attempt.len));
            if let Some(Layer::Text { entry: at, .. }) = self
                .nav
                .iter_mut()
                .rev()
                .find(|l| matches!(l, Layer::Text { .. }))
            {
                *at = entry;
            }
        }
        self.stats_selected = self
            .stats_runs()
            .iter()
            .position(|a| a.text_id == attempt.text_id && a.finished_at == attempt.finished_at)
            .unwrap_or(0);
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

    /// `w`: the selected run's info page, the menu's *Run info* without the
    /// menu.
    fn replay_selected_run(&mut self) {
        let Some(attempt) = self.selected_run() else {
            return;
        };
        let replay = Replay::new(&attempt, self.slice_text(&attempt));
        self.nav.push(Layer::Replay(replay));
    }

    /// `r` on a run row (plan `improved-ui` M4): race it. The trial is
    /// the recorded slice — always a **whole** run of it, whoever typed
    /// it in a time trial — and the attempt becomes the ghost the
    /// practice screen colours against. Finishing records an ordinary
    /// attempt; `b` (or `enter` after the graph) returns to Stats. A
    /// text that left the corpus has nothing to type — the footer says
    /// so; a text that grew or shrank since is clamped to what it holds.
    fn race_selected_run(&mut self) {
        let Some(attempt) = self.selected_run() else {
            return;
        };
        self.race_attempt(&attempt);
    }

    /// The race itself — `r` and the run menu's *Race Against* share
    /// this door. A menu popped open under the jump would otherwise
    /// float over Stats on the way back; the race retires it.
    fn race_attempt(&mut self, attempt: &Attempt) {
        while matches!(self.nav.last(), Some(Layer::Menu { .. })) {
            self.nav.pop();
        }
        let Some(entry) = self.corpus.find(&attempt.text_id) else {
            self.warning = Some("that run's text is not in the corpus".to_owned());
            return;
        };
        let chars = entry.text.chars().count();
        let start = attempt.start.min(chars);
        let len = attempt.len.min(chars - start);
        if len == 0 {
            self.warning = Some("that run's slice is empty in this text".to_owned());
            return;
        }
        self.mode = TrialMode::Whole;
        self.trial = trial::build_slice(
            entry,
            TrialMode::Whole,
            trial::Slice {
                start,
                len,
                words: texts::span_words(&entry.text, start, start + len),
            },
        );
        self.why = None;
        self.run_origin = RunOrigin::Race(attempt.clone());
        self.restart_trial();
        self.overlay = Overlay::None;
        self.run_nav_return = self.nav.clone();
        self.goto(Screen::Practice);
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

    /// A click: an escape-strip item pops to that level, a selector row
    /// selects (root) or drills (tree), a run row selects and opens its
    /// menu. While the menu floats, every click either picks an item or
    /// pops it.
    pub fn on_hit(&mut self, hit: Hit) {
        if self.screen == Screen::Config {
            // The config tab clicks two things (plan `improved-config`):
            // a page name in the sidebar opens it, applying an edited
            // draft on the way out of the page, and a strip item peels
            // the pushed pages back the way `Esc` does.
            if let Hit::ConfigPage(i) = hit
                && let Some(&page) = ConfigPage::PAGES.get(i)
            {
                self.leave_recommender();
                self.config_nav.open(page);
            } else if let Hit::Strip(i) = hit {
                self.pop_strip(i);
            }
            return;
        }
        if self.screen == Screen::Texts {
            // Texts tab (plan `texts-tab`): the tree opens rows with a
            // click the way `Enter` does, and the escape strip steps the
            // explorer back to the item that was clicked.
            match hit {
                Hit::TextsRow(row) => self.texts_open_row(row),
                Hit::Strip(i) => self.pop_strip(i),
                _ => {}
            }
            return;
        }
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
        // A full-body leaf (replay, viewer) only answers to the escape
        // strip — the lists behind it cannot be clicked through it.
        if matches!(
            self.nav.last(),
            Some(Layer::Replay(_) | Layer::Viewer { .. })
        ) {
            if let Hit::Strip(i) = hit {
                self.pop_strip(i);
            }
            return;
        }
        match hit {
            Hit::Strip(i) => self.pop_strip(i),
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
        if self.screen == Screen::Texts {
            // The wheel follows the pointer here too (plan `texts-tab`):
            // over a page it scrolls the preview, over the explorer the
            // previewed text — three lines like the viewer's.
            if let Some(Layer::TextsPage { scroll, .. }) = self.nav.last_mut() {
                let step = if up { -3 } else { 3 };
                let moved = (i32::from(*scroll) + step).clamp(0, i32::from(u16::MAX));
                *scroll = u16::try_from(moved).unwrap_or(u16::MAX);
            } else if let Some((id, ..)) = self.texts_preview() {
                let current = self
                    .explore
                    .preview
                    .as_ref()
                    .filter(|peek| peek.id == id)
                    .map_or(0, |peek| peek.scroll);
                let step = if up { -3 } else { 3 };
                let moved = (i32::from(current) + step).clamp(0, i32::from(u16::MAX));
                self.explore.preview = Some(Peek {
                    id,
                    scroll: u16::try_from(moved).unwrap_or(u16::MAX),
                });
            }
            return;
        }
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
            Some(Layer::Text { .. } | Layer::TextsPage { .. } | Layer::Link { .. }) | None
                if alt =>
            {
                self.on_sidebar_alt(key.code);
            }
            Some(Layer::Text { .. } | Layer::TextsPage { .. } | Layer::Link { .. }) | None => {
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
            // `f` reaches the Recommender page from every tab that owns
            // these keys (plan `improved-config`); Practice is typing.
            KeyCode::Char('f') => self.open_recommender(),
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
                // A marker from another tab's jump (the results' `s`
                // lands on Stats above one, owner review 2026-12-21):
                // one `Esc` rides back the way the jump came, the same
                // unit escape the Texts tab gives its pages.
                if let Some(&Layer::Link { from }) = self.nav.last() {
                    self.nav.pop();
                    self.screen = from;
                    return;
                }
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
            KeyCode::Char(c @ ('w' | 't' | 's' | 'S' | 'r')) => {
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
            // The slice map of plan `named-slices` M7/M8: `v` cycles
            // the map states over the text — and it is the app-wide
            // mode (plan `improved-ui` M1), the same one the Texts
            // preview shows and the settings file keeps.
            KeyCode::Char('v') => {
                if let Some(Layer::Viewer { meta, .. }) = self.nav.last()
                    && meta.as_ref().is_some_and(|m| !m.slices.is_empty())
                {
                    self.texts_map = self.texts_map.next();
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
        let budget = self.rows.slice_budget();
        self.trial = trial::build(entry, self.mode, budget);
        self.why = None;
        self.restart_trial();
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
        // One working profile scores every candidate and cuts every slice
        // budget (round 2 M7: kinds no longer score apart).
        let rows = self.rows;
        let budget = rows.slice_budget();
        for entry in self.corpus.entries() {
            if !self.filter.passes(entry) {
                continue;
            }
            let kind = entry.meta.kind();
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
        // The kernel keeps its prefs per kind, but the one working profile
        // now feeds both (the recommender stopped telling kinds apart).
        for kind in [Kind::Prose, Kind::Code] {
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
        self.run_origin = RunOrigin::Recommender;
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

    /// `p` in the quick menu: walk back through the history of played texts.
    fn prev_text(&mut self) {
        if let Some(id) = self.history.pop() {
            self.run_origin = RunOrigin::Recommender;
            self.load_entry(&id);
        }
    }

    /// `m` in the quick menu: whole -> 30s -> 60s -> 120s -> whole,
    /// re-cutting the same text.
    fn cycle_mode(&mut self) {
        self.mode = self.mode.next();
        let id = self.trial.text_id.clone();
        self.load_entry(&id);
    }

    /// Apply the drafted configuration **and** re-cut the current text —
    /// `Esc` on the Recommender page, leaving for typing; the next pick
    /// (`n`, or `enter` on the end screen) is chosen with it. A page or
    /// tab switch that is not `Esc` only [`App::apply_draft`]s, so a
    /// side trip to Stats never throws the run away.
    fn commit_config(&mut self) {
        self.apply_draft();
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

    /// Write the draft into the committed configuration (the working
    /// criteria and the pool selection) without touching the running
    /// trial. The Recommender page's silent apply: any real edit leaves
    /// the working profile no longer matching whatever was last saved,
    /// so the name goes with it (round 2 M8).
    pub(crate) fn apply_draft(&mut self) {
        if self.draft_changed() {
            self.profile_name = None;
        }
        self.rows = self.draft.rows;
        self.commit_sources();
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
                // The starvation count is over the gated pool: chips
                // that empty the *set's* pool starve it just as much.
                set_nodes: self.filter.set_nodes.clone(),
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
    /// against the file and rewrites when it moved (`persist`). The
    /// viewer's slice map rides along (plan `improved-ui` M1), so a `v`
    /// cycle is a change like any other.
    #[must_use]
    pub fn settings(&self) -> Settings {
        Settings {
            rows: self.rows,
            sources: self.sources.clone(),
            profiles: self.profiles.clone(),
            sets: self.sets.clone(),
            slice_map: Some(self.texts_map.as_str().to_owned()),
        }
    }

    /// Adopt the slice map loaded from disk (main, at startup; plan
    /// `improved-ui` M1). `None` and unknown words are the reader's
    /// `Off`, so a first run — or a file from before v5 — starts plain.
    pub fn set_slice_map(&mut self, word: Option<&str>) {
        self.texts_map = SliceMap::parse(word);
    }

    /// Adopt the text sets loaded from disk (main, at startup — the app
    /// constructor itself takes no sets, the file read happens outside it).
    pub fn set_sets(&mut self, sets: TextSets) {
        self.sets = sets;
        self.sync_gate();
    }

    /// Adopt the saved profiles loaded from disk (main, at startup); the
    /// `s`/`l` dialogs are the only later writers (round 2 M8).
    pub fn set_profiles(&mut self, profiles: Vec<Profile>) {
        self.profiles = profiles;
    }

    /// Mirror the active set into the pool filter (plan `improved-config`):
    /// every enumeration of candidates runs through [`Filter::passes`], so
    /// one sync moves the recommender, the read-outs and the starvation
    /// counts at once. `default` mirrors to the empty gate — nothing is
    /// cut. Call after any store change that can move the gate: activation,
    /// deletion, and tree edits of the *active* set.
    pub(crate) fn sync_gate(&mut self) {
        self.filter.set_nodes.clone_from(&self.sets.active_nodes());
    }
}

/// One flattened tree node: range and document rank (sidebar rows,
/// plan `named-slices`).
struct FlatNode {
    start: usize,
    len: usize,
    doc: usize,
}

/// Whether the node covering exactly `start..start+len` has subslices —
/// the question `r` asks before running a slice outright (owner review
/// 2026-12-21): a slice with parts of its own offers the range picker
/// instead of running the whole thing.
fn node_has_subs(list: &[SliceNode], start: usize, len: usize) -> bool {
    list.iter().any(|node| {
        (node.start == start && node.len == len && !node.subs.is_empty())
            || node_has_subs(&node.subs, start, len)
    })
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
