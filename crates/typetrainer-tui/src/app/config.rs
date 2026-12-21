//! The Config tab (plan `improved-config`): a sidebar of config **pages**
//! beside the focused page's controls, with a help window under them
//! naming the option the cursor is on. Two pages: the *Recommender* —
//! the five criteria and the source chips, the
//! whole vocabulary the old `f` overlay edited (plan
//! `recommendation-config`) — and the *Text sets* page, where named
//! subsets of the corpus are made in a tree and one of them becomes the
//! gate the pool is cut through.
//!
//! The page stack is the tab's own escape stack: opening a page pushes
//! one item, `Esc` pops the rightmost, and from the home page `Esc`
//! leaves the tab. `Tab` is lateral — it walks the tab bar, not the
//! stack.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::select::{
    DIFFICULTY_MAX, DIFFICULTY_MIN, Filter, LENGTH_MAX, LENGTH_MIN, Profile, TextSets, Weight,
};

use super::{App, Draft, FiltersCol, Overlay, Screen, SourceChips};

/// One page of the Config tab's sidebar.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ConfigPage {
    /// The recommender's working profile: the set, the five criteria,
    /// the chip filters.
    /// The tab's home: entering the tab shows it without pushing.
    #[default]
    Recommender,
    /// Named text sets (plan `improved-config` M2).
    TextSets,
}

impl ConfigPage {
    /// The pages, top to bottom in the sidebar.
    pub const PAGES: [Self; 2] = [Self::Recommender, Self::TextSets];

    /// The page's word in the sidebar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Recommender => "Recommender",
            Self::TextSets => "Text sets",
        }
    }

    /// `Alt+↑/↓`: the neighbouring page, wrapping at both ends.
    #[must_use]
    pub const fn shifted(self, forward: bool) -> Self {
        let len = Self::PAGES.len();
        Self::PAGES[(self.index() + if forward { 1 } else { len - 1 }) % len]
    }

    /// Where this page sits in [`ConfigPage::PAGES`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Recommender => 0,
            Self::TextSets => 1,
        }
    }
}

/// Where the Config tab stands: the pages opened over its home page.
/// An empty stack means the tab shows the home [`ConfigPage::Recommender`]
/// without having pushed it — `Esc` there commits and leaves the tab,
/// while deeper presses peel opened pages off first. The stack resets
/// on every fresh visit to the tab (plan `improved-config`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConfigNav {
    /// The pages pushed over the home, oldest first; the last is shown.
    pub stack: Vec<ConfigPage>,
    /// The Text sets page: the set-list cursor (`0` is `default`).
    pub set_sel: usize,
    /// The Text sets page: the corpus-tree cursor.
    pub tree_sel: usize,
    /// The Text sets page: which column owns the cursor.
    pub col: SetCol,
    /// The Text sets page: a name being typed (`n` / `r`); while this
    /// holds, the page's keys feed the input instead of the lists.
    pub naming: Option<Naming>,
    /// The Text sets page: corpus directories whose contents are folded
    /// away (plan `improved-config` round 2 M5); `enter` toggles a part.
    /// Not persisted — a view preference, empty again next start.
    pub collapsed: Vec<String>,
}

impl ConfigNav {
    /// The page whose body fills the screen: the top of the stack, or
    /// the home page when nothing is pushed.
    #[must_use]
    pub fn top(&self) -> ConfigPage {
        self.stack.last().copied().unwrap_or_default()
    }

    /// Open `page`: the home page peels the stack off (it is what the
    /// tab rests on), any other page pushes once and never stacks a
    /// second copy of itself.
    pub fn open(&mut self, page: ConfigPage) {
        if page == ConfigPage::Recommender {
            self.stack.clear();
        } else if self.top() != page {
            self.stack.push(page);
        }
    }

    /// `Esc` / `Alt+←`: peel one pushed page; `false` at the home page,
    /// where the next `Esc` leaves the tab.
    pub fn back(&mut self) -> bool {
        self.stack.pop().is_some()
    }
}

/// Which column of the Text sets page carries the cursor: the list of
/// sets or the corpus tree of the one being browsed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SetCol {
    /// The set list: `n` new, `r` rename, `d` delete, `a` activate.
    #[default]
    List,
    /// The corpus tree: `space` selects whole parts, `t` jumps to Texts.
    Tree,
}

/// A set name being typed on the Text sets page (`n` creates, `r`
/// renames); [`App::on_textsets_key`] feeds it keys until `enter` or
/// `esc` closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    /// The set being renamed; `None` while creating a new one.
    pub old: Option<String>,
    /// What has been typed so far.
    pub buf: String,
}

/// One flattened row of the Text sets page's corpus tree (plan
/// `improved-config` M2): a corpus directory or text leaf with how much
/// of it the browsed set holds — the renderer draws `mark` plus an
/// `chosen/total` count, so the state reads without colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetNode {
    /// The node path: an id prefix for a directory, a full id for a leaf.
    pub path: String,
    /// 0 for a top directory, deeper for deeper ones; a leaf sits at its
    /// own depth.
    pub depth: usize,
    /// What the row is called: the last path segment, a text's title for
    /// leaves.
    pub label: String,
    /// Whether the row is a text rather than a directory.
    pub leaf: bool,
    /// Texts under the node that the browsed set holds.
    pub chosen: usize,
    /// Texts under the node at all.
    pub total: usize,
}

impl SetNode {
    /// The tri-state mark: ▣ whole part in, ▤ some, ░ none.
    #[must_use]
    pub fn mark(&self) -> char {
        if self.chosen == 0 {
            '░'
        } else if self.chosen >= self.total {
            '▣'
        } else {
            '▤'
        }
    }
}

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

/// One chip dimension's tally: `(value, texts)`, busiest first — the
/// shape [`App::chip_offer`] returns and the panel rows render.
type ChipTally = Vec<(String, usize)>;

impl App {
    /// The Config tab's keyboard (plan `improved-config`): `Alt` chords
    /// walk the page sidebar, the shell keys (`Tab`, `?`, `q`, `f`) work
    /// as everywhere, and everything else belongs to the focused page.
    pub(crate) fn on_config_key(&mut self, key: KeyEvent) {
        // While the sets page is typing a name it owns the whole
        // keyboard — `f`, `q` and `?` are ordinary letters of a name
        // (plan `improved-config`). Only `esc`/`enter` close the input.
        if self.config_nav.naming.is_some() {
            self.on_naming_key(key);
            return;
        }
        if key.modifiers.intersects(KeyModifiers::ALT) {
            self.on_config_alt(key.code);
            return;
        }
        if self.shell_keys(key.code) {
            return;
        }
        match key.code {
            KeyCode::Esc => self.config_esc(),
            // Round 2 M6: the `s`→Stats crosslink is gone — `Tab`
            // reaches Stats like everywhere else, freeing `s` for the
            // profile save dialog (plan `improved-config`).
            // `PageUp`/`PageDown` walk the page sidebar — the same step
            // `Alt+↑/↓` takes, spelled in keys every terminal (and the
            // VHS tapes, which cannot send Alt chords) can reach.
            KeyCode::PageUp | KeyCode::PageDown => {
                let next = self.config_nav.top().shifted(key.code == KeyCode::PageDown);
                self.leave_recommender();
                self.config_nav.open(next);
            }
            _ => match self.config_nav.top() {
                ConfigPage::Recommender => self.on_recommender_key(key),
                ConfigPage::TextSets => self.on_textsets_key(key),
            },
        }
    }

    /// The page sidebar's `Alt` chords — the same language Stats and
    /// Texts teach: `Alt+↑/↓` step to the neighbouring page (selecting
    /// is opening), `Alt+←` peels a page, `Alt+→`/`Alt+Enter` open the
    /// named page again.
    fn on_config_alt(&mut self, code: KeyCode) {
        let top = self.config_nav.top();
        match code {
            KeyCode::Up => {
                let next = top.shifted(false);
                self.leave_recommender();
                self.config_nav.open(next);
            }
            KeyCode::Down => {
                let next = top.shifted(true);
                self.leave_recommender();
                self.config_nav.open(next);
            }
            KeyCode::Left => self.config_back(),
            KeyCode::Right | KeyCode::Enter => {
                self.leave_recommender();
                self.config_nav.open(top);
            }
            _ => {}
        }
    }

    /// `f` from any tab: the Recommender page (plan `improved-config`) —
    /// the way the old `f` overlay opened, pointed at the page instead.
    pub fn open_recommender(&mut self) {
        if self.screen != Screen::Config {
            self.goto(Screen::Config);
        }
        self.config_nav.open(ConfigPage::Recommender);
    }

    /// `Esc` on the Config tab: one press does one thing per level —
    /// an edited Recommender draft commits (re-cutting the run), then a
    /// pushed page peels, and from the home page the tab itself closes
    /// onto typing. The draft check only answers at home: leaving for a
    /// page already applied the draft (`leave_recommender`).
    fn config_esc(&mut self) {
        if self.config_nav.top() == ConfigPage::Recommender && self.draft_changed() {
            self.commit_config();
        }
        if !self.config_nav.back() {
            self.goto_practice();
        }
    }

    /// `Alt+←`: peel one page; at home, the way out is plain `Esc`.
    fn config_back(&mut self) {
        self.leave_recommender();
        self.config_nav.back();
    }

    /// Leaving the Recommender page in any way that is not `Esc`
    /// (`Tab` to another tab, `Alt+↑/↓` to another page): an edited
    /// draft still takes effect — the page is the configuration now,
    /// and losing silent edits to a stray keystroke is the worse
    /// outcome. `commit_config` also re-cuts the run; a page only
    /// *applies*, so a trip to the Stats tab never throws the current
    /// trial away.
    pub(crate) fn leave_recommender(&mut self) {
        if self.screen == crate::app::Screen::Config
            && self.config_nav.top() == ConfigPage::Recommender
            && self.draft_changed()
        {
            self.apply_draft();
        }
    }

    /// Whether the draft holds anything the committed configuration
    /// does not: the Recommender page saves (and re-cuts) only on a
    /// real edit, never just for being looked at.
    #[must_use]
    pub fn draft_changed(&self) -> bool {
        self.rows != self.draft.rows || self.sources != self.draft.sources
    }

    /// The Recommender page's keys — the single panel of round 2 M8:
    /// `↑`/`↓` walk the seven rows (set, five criteria, the filters
    /// header), `enter` selects a criterion or opens the filters. The
    /// open lists answer the sets page (round 3 M11): `↑`/`↓` step the
    /// value, `←`/`→` cross types→languages and step back out (`←` past
    /// the types list reaches the header, a further `←` closes the
    /// fold), `space` toggles the marked value and `a` lights or clears
    /// the list. On a selected criterion the arrows change meaning
    /// (`↑`/`↓` the five relevance stops, `←`/`→` the slider); `←`/`→`
    /// on the set row cycle every set. `s` saves the working profile,
    /// `l` manages the saved ones. `Esc` is the tab's.
    fn on_recommender_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('s') => self.open_profile_save(),
            KeyCode::Char('l') => self.open_profile_load(),
            KeyCode::Enter => self.reco_enter(),
            KeyCode::Char(' ') if self.draft.filters_in => self.toggle_chip(),
            KeyCode::Char('a') if self.draft.filters_in => self.select_all_chips(),
            KeyCode::Up | KeyCode::Down => {
                let up = key.code == KeyCode::Up;
                if self.draft.filters_in {
                    self.walk_chip(up);
                } else if self.draft.edit && self.criterion().is_some() {
                    self.nudge_weight(up);
                } else {
                    self.move_cursor(up);
                }
            }
            KeyCode::Left | KeyCode::Char('-') if self.draft.filters_in => {
                self.cross_filters(false);
            }
            KeyCode::Right | KeyCode::Char('+') if self.draft.filters_in => {
                self.cross_filters(true);
            }
            KeyCode::Left | KeyCode::Char('-')
                if self.draft.row == Draft::FILTERS && self.draft.filters_open =>
            {
                self.draft.filters_open = false;
            }
            KeyCode::Right | KeyCode::Char('+') if self.draft.row == Draft::FILTERS => {
                self.enter_filters();
            }
            KeyCode::Left | KeyCode::Char('-') if self.draft.row == Draft::SET => {
                self.cycle_set(false);
            }
            KeyCode::Right | KeyCode::Char('+') if self.draft.row == Draft::SET => {
                self.cycle_set(true);
            }
            KeyCode::Left | KeyCode::Char('-') if self.draft.edit => {
                self.nudge_value(false, key.modifiers);
            }
            KeyCode::Right | KeyCode::Char('+') if self.draft.edit => {
                self.nudge_value(true, key.modifiers);
            }
            _ => {}
        }
    }

    /// `enter` on the Recommender panel: a criterion is selected for
    /// editing, a filter value is toggled, the filters header opens the
    /// fold *into* the lists (round 3 M11) or closes it again; the set
    /// row answers only the arrows (its `enter` would duplicate what
    /// `←`/`→` already do).
    fn reco_enter(&mut self) {
        if self.draft.filters_in {
            self.toggle_chip();
        } else if self.draft.row == Draft::FILTERS {
            if self.draft.filters_open {
                self.draft.filters_open = false;
            } else {
                self.enter_filters();
            }
        } else if self.criterion().is_some() {
            self.toggle_select();
        }
    }

    /// Open the fold and step inside it (round 3 M11): the cursor moves
    /// onto the types list — `→` from the header does the same, as `→`
    /// enters the sets page's tree. The value cursor rides along where
    /// it stands, re-read modulo the list.
    fn enter_filters(&mut self) {
        self.draft.filters_open = true;
        self.draft.filters_in = true;
        self.draft.edit = false;
    }

    /// `←`/`→` inside the open lists, as the sets page crosses its
    /// columns: `→` goes types→languages, `←` steps one level out —
    /// languages→types, types→the header. From the header a further
    /// `←` closes the fold (its own arm in the key map).
    fn cross_filters(&mut self, forward: bool) {
        match (forward, self.draft.filters_col) {
            (true, FiltersCol::Types) => self.draft.filters_col = FiltersCol::Languages,
            (true, FiltersCol::Languages) => {}
            (false, FiltersCol::Languages) => self.draft.filters_col = FiltersCol::Types,
            (false, FiltersCol::Types) => self.draft.filters_in = false,
        }
    }

    /// Re-cut the draft from the committed configuration: every fresh
    /// visit to the Config tab starts the Recommender page showing what
    /// is actually in force, so looking around never implies an edit
    /// (plan `improved-config`).
    pub(crate) fn seed_draft(&mut self) {
        self.draft = Draft {
            rows: self.rows,
            sources: self.sources.clone(),
            chip: 0,
            row: 0,
            edit: false,
            filters_open: false,
            filters_in: false,
            filters_col: FiltersCol::default(),
        };
    }

    /// The values the active set's texts offer per dimension:
    /// `(value, texts)` tallied over the gated pool, busiest first. The
    /// gate alone — the chip filters are what these chips *edit*, so
    /// they must never gate their own list. Languages tally only the
    /// texts the draft's type filter lets through (round 2 M8: the
    /// filters read the set, not the whole corpus).
    #[must_use]
    fn chip_offer(&self) -> (ChipTally, ChipTally) {
        let tally =
            |values: &mut ChipTally, value: &str| match values.iter_mut().find(|(v, _)| v == value)
            {
                Some((_, count)) => *count += 1,
                None => values.push((value.to_owned(), 1)),
            };
        let mut cats: ChipTally = Vec::new();
        let mut langs: ChipTally = Vec::new();
        for entry in self.corpus.entries() {
            if !self.sets.contains(&entry.meta.id) {
                continue;
            }
            let entry_cats = &self.draft.sources.categories;
            let admitted = entry_cats.is_empty() || entry_cats.contains(&entry.meta.category);
            if admitted {
                tally(&mut langs, &entry.meta.language);
            }
            tally(&mut cats, &entry.meta.category);
        }
        let order = |v: &mut [(String, usize)]| {
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        };
        order(&mut cats);
        order(&mut langs);
        (langs, cats)
    }

    /// The chip board for the *draft's* selection: what the active set
    /// offers ([`App::chip_offer`]), plus any chosen value the set no
    /// longer has (lit at `0`, so a stale choice stays visible and
    /// togglable instead of silently dropped).
    #[must_use]
    pub fn source_chips(&self) -> SourceChips {
        let (langs, cats) = self.chip_offer();
        let with_chosen =
            |tally: Vec<(String, usize)>, chosen: &[String]| -> Vec<(String, usize)> {
                let mut out = tally;
                for value in chosen {
                    if !out.iter().any(|(v, _)| v == value) {
                        out.push((value.clone(), 0));
                    }
                }
                out
            };
        SourceChips {
            languages: with_chosen(langs, &self.draft.sources.languages),
            categories: with_chosen(cats, &self.draft.sources.categories),
        }
    }

    /// Drop draft chip selections the *set* cannot offer (plan
    /// `improved-config` round 2 M8): a saved filter survives a set
    /// swap only as far as the new set's texts actually carry those
    /// values — keeping one would silently empty the pool.
    fn prune_draft_chips(&mut self) {
        let (langs, cats) = self.chip_offer();
        self.draft
            .sources
            .languages
            .retain(|v| langs.iter().any(|(c, _)| c == v));
        self.draft
            .sources
            .categories
            .retain(|v| cats.iter().any(|(c, _)| c == v));
    }

    /// `↑`/`↓` inside an open list (round 3 M11): step its value cursor,
    /// wrapping; an empty list keeps the cursor at 0.
    fn walk_chip(&mut self, up: bool) {
        let chips = self.source_chips();
        let list = if self.draft.filters_col == FiltersCol::Types {
            &chips.categories
        } else {
            &chips.languages
        };
        let total = list.len();
        if total == 0 {
            self.draft.chip = 0;
            return;
        }
        self.draft.chip %= total;
        self.draft.chip = if up {
            (self.draft.chip + total - 1) % total
        } else {
            (self.draft.chip + 1) % total
        };
    }

    /// `space`/`enter` inside an open list: flip the value under the
    /// cursor in that list's dimension.
    fn toggle_chip(&mut self) {
        let chips = self.source_chips();
        let (list, values) = if self.draft.filters_col == FiltersCol::Types {
            (&mut self.draft.sources.categories, &chips.categories[..])
        } else {
            (&mut self.draft.sources.languages, &chips.languages[..])
        };
        let Some((value, _)) = values.get(self.draft.chip % values.len().max(1)).cloned() else {
            return;
        };
        if let Some(at) = list.iter().position(|c| *c == value) {
            list.remove(at);
        } else {
            list.push(value);
        }
    }

    /// `a` inside an open list: light every value of *that dimension*,
    /// or — from a full list — clear it back to *all* (an empty selection
    /// also means all, so clearing is the same pool, spelled the
    /// minimal way).
    fn select_all_chips(&mut self) {
        let chips = self.source_chips();
        let (list, values) = if self.draft.filters_col == FiltersCol::Types {
            (&mut self.draft.sources.categories, &chips.categories)
        } else {
            (&mut self.draft.sources.languages, &chips.languages)
        };
        if values.is_empty() {
            return;
        }
        let all_on = values.iter().all(|(v, _)| list.iter().any(|c| c == v));
        if all_on {
            list.clear();
        } else {
            *list = values.iter().map(|(v, _)| v.clone()).collect();
        }
    }

    /// `(offered, total)` — texts the *draft's* selection keeps in the pool,
    /// out of everything the CLI's id-prefix flags leave. Counted through the
    /// very [`typetrainer_core::select::Filter`] a commit would install, so
    /// the read-out is what the recommender will obey.
    #[must_use]
    pub fn draft_pool(&self) -> (usize, usize) {
        let base = typetrainer_core::select::Filter {
            categories: Vec::new(),
            languages: Vec::new(),
            include: self.filter.include.clone(),
            exclude: self.filter.exclude.clone(),
            // The read-out counts the gated pool: what the recommender
            // will obey (plan `improved-config`).
            set_nodes: self.filter.set_nodes.clone(),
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

    /// Unselected `↑`/`↓`: walk the cursor over the panel's seven rows —
    /// set, five criteria, the filters header — wrapping (round 3 M11:
    /// the open lists are not rows; `↑`/`↓` inside them steps values
    /// instead). The value cursor rides along and is re-read against
    /// whichever list it lands on.
    fn move_cursor(&mut self, up: bool) {
        self.draft.row = if up {
            (self.draft.row + Draft::ROWS - 1) % Draft::ROWS
        } else {
            (self.draft.row + 1) % Draft::ROWS
        };
    }

    /// The criterion the cursor is on — rows 1..=5 of the panel; the set
    /// row and the filters header are not criteria.
    fn criterion(&self) -> Option<usize> {
        self.draft
            .row
            .checked_sub(Draft::SET + 1)
            .filter(|i| *i < self.draft.rows.rows().len())
    }

    /// `enter`: select the row under the cursor — a criterion at `off` is
    /// selected at `preference`, the smallest real want — or deselect it,
    /// keeping whatever level it was at.
    fn toggle_select(&mut self) {
        self.draft.edit = !self.draft.edit;
        if self.draft.edit
            && let Some(idx) = self.criterion()
            && self.draft.rows.rows()[idx].1.weight == Weight::Off
        {
            self.draft.rows.set_weight(idx, Weight::Preference);
        }
    }

    /// Selected `↑`/`↓`: one stop along the five relevance stops.
    fn nudge_weight(&mut self, up: bool) {
        if let Some(idx) = self.criterion() {
            let weight = self.draft.rows.rows()[idx].1.weight;
            let next = if up { weight.next() } else { weight.prev() };
            self.draft.rows.set_weight(idx, next);
        }
    }

    /// Selected `←`/`→`: one step of the criterion's slider. A plain
    /// arrow moves the needle one character of the bar, `shift` a fifth
    /// of one and `ctrl` three — each axis rounds that bar arithmetic to
    /// nice numbers, so every bar behaves the same way (owner key map,
    /// 2026-12-17). The length row runs the 20–200 word axis; the
    /// model-driven rows have no slider, only a relevance.
    fn nudge_value(&mut self, up: bool, mods: KeyModifiers) {
        match self.criterion() {
            Some(0) => {
                let step = f64::from(words_step(mods));
                let target = self.draft.rows.length.target;
                self.draft.rows.length.target =
                    if up { target + step } else { target - step }.clamp(LENGTH_MIN, LENGTH_MAX);
            }
            Some(1) => {
                let step = difficulty_step(mods);
                let target = self.draft.rows.difficulty.target;
                self.draft.rows.difficulty.target = if up { target + step } else { target - step }
                    .clamp(DIFFICULTY_MIN, DIFFICULTY_MAX);
            }
            _ => {}
        }
    }

    /// The help window's lines (plan `improved-config`, owner: "a help
    /// text window, which will show help for the currently focused
    /// configuration option"): the option the page's cursor rests on,
    /// what it does, and the keys that edit it. Text strings live here,
    /// beside the state they describe, so the manual cannot drift from
    /// the editor.
    #[must_use]
    pub fn config_help(&self) -> Vec<String> {
        match self.config_nav.top() {
            ConfigPage::TextSets => self.sets_help(),
            ConfigPage::Recommender => match self.criterion() {
                Some(idx) => {
                    let mut lines = match idx {
                        0 => vec![
                            "length — the slice length the pick reaches for".to_owned(),
                            format!(
                                "Target: {:.0} words — a run is cut about that long, whether or not the row pulls the pick.",
                                self.draft.rows.length.target
                            ),
                        ],
                        1 => vec![
                            "difficulty — characters per word the run should average".to_owned(),
                            format!("Target: {:.1} ch/word.", self.draft.rows.difficulty.target),
                        ],
                        2 => vec![
                            "weakness — leans picks toward text where your typing breaks"
                                .to_owned(),
                            "The keyboard model measures it; the row only carries a relevance."
                                .to_owned(),
                        ],
                        3 => vec![
                            "speed — leans toward the keys you type slowest".to_owned(),
                            "The keyboard model measures it; the row only carries a relevance."
                                .to_owned(),
                        ],
                        _ => vec![
                            "novelty — texts you have not read pull the next pick".to_owned(),
                            "History measures it; the row only carries a relevance.".to_owned(),
                        ],
                    };
                    lines.push(if self.draft.edit {
                        "selected — enter deselects · ↑/↓ relevance · ←/→ the slider · esc applies"
                            .to_owned()
                    } else {
                        "↑/↓ walk the rows · enter selects for editing · s saves · l loads"
                            .to_owned()
                    });
                    lines
                }
                None if self.draft.filters_in => {
                    let chips = self.source_chips();
                    let on_types = self.draft.filters_col == FiltersCol::Types;
                    let (dim, list) = if on_types {
                        (
                            "types — which categories the pool may offer",
                            &chips.categories,
                        )
                    } else {
                        (
                            "languages — which languages the set's texts are written in",
                            &chips.languages,
                        )
                    };
                    let value = if list.is_empty() {
                        let name = if on_types { "types" } else { "languages" };
                        format!("The active set offers no {name} at all — nothing to filter here.")
                    } else {
                        let (value, count) = &list[self.draft.chip % list.len()];
                        format!("The value under the cursor: `{value}` ({count} texts).")
                    };
                    vec![
                        dim.to_owned(),
                        value,
                        "↑/↓ step the value · space toggles · a lights or clears the list"
                            .to_owned(),
                        "←→ cross the lists · they follow the set · an empty list offers all"
                            .to_owned(),
                    ]
                }
                None if self.draft.row == Draft::SET => vec![
                    "set — the named subset the pool is cut through".to_owned(),
                    format!(
                        "Active: `{}` — ←/→ cycle every set · the same gate `a` lights on the Text sets page.",
                        self.sets.active
                    ),
                    "a profile saves this set with the sliders and filters · s saves · l loads"
                        .to_owned(),
                ],
                None if self.draft.row == Draft::FILTERS => vec![
                    "filters — the types and languages the pool may offer".to_owned(),
                    format!(
                        "Now: {} — an empty list offers all",
                        self.draft.filters_summary()
                    ),
                    if self.draft.filters_open {
                        "open — enter closes the lists again"
                    } else {
                        "enter opens the type & language lists below this row"
                    }
                    .to_owned(),
                    "↑/↓ pick a value · ←/→ cross the lists and step out · space toggles · \
                     a lights a list"
                        .to_owned(),
                ],
                None => vec![],
            },
        }
    }

    // --------------------------------------------------------------
    // The Text sets page (plan `improved-config` M2): named subsets of
    // the corpus, edited straight against the store — no draft, every
    // change commits (and persists) at once.
    // --------------------------------------------------------------

    /// The set list's rows: the implicit `default` first (it can always
    /// be browsed), then the user's sets in creation order.
    #[must_use]
    pub fn set_rows(&self) -> Vec<String> {
        let mut rows = vec![TextSets::DEFAULT.to_owned()];
        rows.extend(self.sets.sets.iter().map(|s| s.name.clone()));
        rows
    }

    /// The name of the set the list cursor rests on, clamped: the set
    /// the tree browses and the list keys (`r`/`d`/`a`) act on.
    #[must_use]
    pub fn set_cur(&self) -> String {
        let rows = self.set_rows();
        rows[self.config_nav.set_sel.min(rows.len() - 1)].clone()
    }

    /// Whether the browsed set is the implicit one: everything on it
    /// reads, nothing changes.
    #[must_use]
    pub fn browsing_default(&self) -> bool {
        self.set_cur() == TextSets::DEFAULT
    }

    /// The browsed set's corpus tree, flattened: every directory path
    /// and text id the corpus holds, sorted so parents always precede
    /// their children, each row counting how much of it the browsed set
    /// covers. Browsing `default` lights every part.
    #[must_use]
    pub fn set_tree(&self) -> Vec<SetNode> {
        let open = self.browsing_default();
        let browsed = self.set_cur();
        let set = self.sets.find(&browsed);
        let mut paths: Vec<String> = Vec::new();
        for entry in self.corpus.entries() {
            let id = &entry.meta.id;
            for (at, _) in id.match_indices('/') {
                paths.push(id[..at].to_owned());
            }
            paths.push(id.clone());
        }
        paths.sort();
        paths.dedup();
        paths
            .into_iter()
            .filter_map(|path| {
                // A row under a folded directory is not on the tree at
                // all — the cursor can never reach it (M5).
                if self
                    .config_nav
                    .collapsed
                    .iter()
                    .any(|folded| path.starts_with(&format!("{folded}/")))
                {
                    return None;
                }
                let pre = format!("{path}/");
                let (mut total, mut chosen) = (0usize, 0usize);
                for entry in self.corpus.entries() {
                    let id = &entry.meta.id;
                    if id == &path || id.starts_with(&pre) {
                        total += 1;
                        if open || set.is_some_and(|s| s.contains(id)) {
                            chosen += 1;
                        }
                    }
                }
                let leaf = self.corpus.entries().iter().any(|e| e.meta.id == path);
                let label = match leaf.then(|| self.corpus.find(&path)) {
                    Some(Some(entry)) => entry.meta.title.clone(),
                    _ => path.rsplit('/').next().unwrap_or(&path).to_owned(),
                };
                Some(SetNode {
                    depth: path.matches('/').count(),
                    leaf,
                    path,
                    label,
                    chosen,
                    total,
                })
            })
            .collect()
    }

    /// `enter` on a tree part: fold its contents away or back open.
    fn toggle_fold(&mut self, path: &str) {
        match self.config_nav.collapsed.iter().position(|c| c == path) {
            Some(at) => {
                self.config_nav.collapsed.remove(at);
            }
            None => self.config_nav.collapsed.push(path.to_owned()),
        }
    }

    /// The Text sets page's keys: `↑/↓` walk the focused column; `→` or
    /// `enter` opens the tree from the list, `←` walks back, `p` toggles
    /// the columns. On the list `n` makes, `r` renames, `d` deletes and
    /// `a` activates a set; on the tree `enter` folds a part open or
    /// shut (`enter` on a text still walks back), `space` selects whole
    /// parts and `t` jumps to the Texts tab. (A name being typed is
    /// answered by [`App::on_naming_key`] before the page is ever
    /// consulted.)
    fn on_textsets_key(&mut self, key: KeyEvent) {
        let list_last = self.set_rows().len() - 1;
        let tree_last = self.set_tree().len().saturating_sub(1);
        self.config_nav.set_sel = self.config_nav.set_sel.min(list_last);
        self.config_nav.tree_sel = self.config_nav.tree_sel.min(tree_last);
        match self.config_nav.col {
            SetCol::List => match key.code {
                KeyCode::Up => self.config_nav.set_sel -= self.config_nav.set_sel.min(1),
                KeyCode::Down => {
                    self.config_nav.set_sel = (self.config_nav.set_sel + 1).min(list_last);
                }
                KeyCode::Right | KeyCode::Enter | KeyCode::Char('p') => {
                    self.config_nav.col = SetCol::Tree;
                }
                KeyCode::Char('n') => {
                    self.config_nav.naming = Some(Naming {
                        old: None,
                        buf: String::new(),
                    });
                }
                KeyCode::Char('r') => {
                    if self.browsing_default() {
                        self.warning = Some(
                            "default is every text together — it cannot be renamed".to_owned(),
                        );
                    } else {
                        let old = self.set_cur();
                        self.config_nav.naming = Some(Naming {
                            buf: old.clone(),
                            old: Some(old),
                        });
                    }
                }
                KeyCode::Char('d') => self.sets_delete(),
                KeyCode::Char('a') => self.sets_activate(),
                _ => {}
            },
            SetCol::Tree => match key.code {
                KeyCode::Up => self.config_nav.tree_sel -= self.config_nav.tree_sel.min(1),
                KeyCode::Down => {
                    self.config_nav.tree_sel = (self.config_nav.tree_sel + 1).min(tree_last);
                }
                KeyCode::Left | KeyCode::Char('p') => {
                    self.config_nav.col = SetCol::List;
                }
                KeyCode::Enter => {
                    // A part folds open and shut under the cursor; a
                    // text leaf leaves the way `Enter` always did —
                    // back to the list (plan `improved-config` M5).
                    let node = self.set_tree().get(self.config_nav.tree_sel).cloned();
                    match node {
                        Some(node) if !node.leaf => self.toggle_fold(&node.path),
                        _ => self.config_nav.col = SetCol::List,
                    }
                }
                KeyCode::Char(' ') => self.sets_toggle(),
                KeyCode::Char('t') => self.sets_goto_texts(),
                _ => {}
            },
        }
    }

    /// Keys while a name is being typed: plain characters land in the
    /// buffer, backspace takes one off, `enter` accepts, `esc` cancels.
    fn on_naming_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.config_nav.naming = None,
            KeyCode::Backspace => {
                if let Some(naming) = &mut self.config_nav.naming {
                    naming.buf.pop();
                }
            }
            KeyCode::Enter => self.sets_name_commit(),
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(naming) = &mut self.config_nav.naming {
                    naming.buf.push(c);
                }
            }
            _ => {}
        }
    }

    /// `enter` on the name input: create the set or move the old name
    /// onto the new one. A refused name — blank-trimmed, `default`, or
    /// already taken — keeps the input open with a warning; a blank
    /// buffer simply cancels.
    fn sets_name_commit(&mut self) {
        let Some(naming) = self.config_nav.naming.take() else {
            return;
        };
        let name = naming.buf.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let ok = match &naming.old {
            None => self.sets.add_set(&name),
            Some(old) => self.sets.rename(old, &name),
        };
        if !ok {
            self.warning = Some(format!(
                "a set cannot be named `{name}` — `default` and existing names are taken"
            ));
            self.config_nav.naming = Some(naming);
            return;
        }
        // The list cursor follows the fresh or renamed set.
        if let Some(at) = self.set_rows().iter().position(|r| r == &name) {
            self.config_nav.set_sel = at;
        }
    }

    /// `d`: delete the chosen set. `default` is locked; deleting the
    /// *active* set releases the gate (the store does that itself).
    fn sets_delete(&mut self) {
        if self.browsing_default() {
            self.warning = Some("default is every text together — it cannot be deleted".to_owned());
            return;
        }
        let name = self.set_cur();
        self.sets.remove_set(&name);
        self.sync_gate();
        let last = self.set_rows().len() - 1;
        self.config_nav.set_sel = self.config_nav.set_sel.min(last);
    }

    /// `a`: gate the pool through the chosen set; on the `default` row
    /// it releases the gate. An empty set has nothing to gate, and a
    /// set whose every text the source chips already exclude would
    /// starve the pool, so `a` refuses both.
    fn sets_activate(&mut self) {
        let name = self.set_cur();
        self.activate_set_named(&name);
    }

    /// Move the gate to the named set: the same guarded activation the
    /// sets page's `a` runs — an empty set and a set starved by the
    /// source selection both refuse, warning instead of opening an
    /// empty pool. Success costs the working profile its saved name:
    /// the gate is part of it (round 2 M8).
    fn activate_set_named(&mut self, name: &str) {
        if name != TextSets::DEFAULT {
            let Some(set) = self.sets.find(name) else {
                return;
            };
            if set.nodes.is_empty() {
                self.warning = Some(format!(
                    "`{name}` has no parts yet — open the tree with → and choose some"
                ));
                return;
            }
            // The candidate's paths *replace* the live gate for the
            // count — passing them through the filter that already
            // carries the old gate would gate twice (plan
            // `improved-config`).
            let probe = Filter {
                set_nodes: set.nodes.clone(),
                ..self.filter.clone()
            };
            let offered = self
                .corpus
                .entries()
                .iter()
                .filter(|e| probe.passes(e))
                .count();
            if offered == 0 {
                self.warning = Some(format!(
                    "no text of `{name}` survives the source selection — it cannot gate the pool"
                ));
                return;
            }
        }
        name.clone_into(&mut self.sets.active);
        self.sync_gate();
        self.profile_name = None;
        // The chips offer the new set's values: what the draft held for
        // the old one either still exists or would empty the pool.
        self.prune_draft_chips();
    }

    /// `←`/`→` on the set row: cycle every set — `default` first, then
    /// the user's in creation order, the same list the sets page shows.
    fn cycle_set(&mut self, forward: bool) {
        let rows = self.set_rows();
        let pos = rows
            .iter()
            .position(|n| *n == self.sets.active)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % rows.len()
        } else {
            (pos + rows.len() - 1) % rows.len()
        };
        let name = rows[next].clone();
        self.activate_set_named(&name);
    }

    // --------------------------------------------------------------
    // Profile save / load (plan `improved-config` round 2 M8): `s`
    // names the working profile into the saved list, `l` replaces the
    // working state with a saved one. Neither touches the sets
    // themselves — a profile only ever *names* its set.
    // --------------------------------------------------------------

    /// `s`: open the save dialog, pre-typed with the current name so
    /// re-saving an edit over its own profile is a single `enter`.
    fn open_profile_save(&mut self) {
        self.overlay = Overlay::ProfileSave {
            buf: self.profile_name.clone().unwrap_or_default(),
            confirm: false,
        };
    }

    /// Keys of the save dialog: text feeds the name, `enter` saves (an
    /// existing name asks first — `enter` again overwrites), `esc`
    /// cancels. `default` names the open pool, so it is refused.
    pub(crate) fn on_profile_save_key(&mut self, key: KeyEvent) {
        let (mut buf, mut confirm) = match std::mem::replace(&mut self.overlay, Overlay::None) {
            Overlay::ProfileSave { buf, confirm } => (buf, confirm),
            other => {
                self.overlay = other;
                return;
            }
        };
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Backspace => {
                buf.pop();
                confirm = false;
            }
            KeyCode::Enter => {
                let name = buf.trim().to_owned();
                if name.is_empty() {
                    self.warning =
                        Some("a profile needs a name — type one, or esc cancels".to_owned());
                } else if name == TextSets::DEFAULT {
                    self.warning = Some(format!(
                        "`{}` is the open pool, never a profile name",
                        TextSets::DEFAULT
                    ));
                } else if !confirm && self.profiles.iter().any(|p| p.name == name) {
                    confirm = true;
                } else {
                    // The save takes the panel as shown: what is on
                    // screen is the working profile.
                    self.apply_draft();
                    self.profiles.retain(|p| p.name != name);
                    self.profiles.push(Profile {
                        name: name.clone(),
                        set: self.sets.active.clone(),
                        rows: self.rows,
                        filters: self.sources.clone(),
                    });
                    self.profile_name = Some(name);
                    return;
                }
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                buf.push(c);
                confirm = false;
            }
            _ => {}
        }
        self.overlay = Overlay::ProfileSave { buf, confirm };
    }

    /// `l`: open the profile manager — or, with nothing saved, say so in
    /// the footer instead of opening an empty panel.
    fn open_profile_load(&mut self) {
        if self.profiles.is_empty() {
            self.warning = Some("nothing saved yet — `s` saves the working profile".to_owned());
            return;
        }
        self.overlay = Overlay::ProfileLoad {
            sel: 0,
            rename: None,
        };
    }

    /// Keys of the profile manager (round 3 M10): `↑`/`↓` choose,
    /// `enter` loads, `r` renames the marked profile in place, `d`
    /// deletes it at once — the footer names what went, and deleting
    /// the *working* profile turns the headline back to `unsaved`.
    /// While a rename is open the keyboard types the name: `enter`
    /// commits the trimmed text (empty and taken names are refused in
    /// the footer), `esc` cancels the rename but keeps the manager.
    /// The store is the app's own `profiles` — the main loop writes the
    /// difference to disk, so a rename or delete persists on its own.
    pub(crate) fn on_profile_load_key(&mut self, key: KeyEvent) {
        let (mut sel, rename) = match std::mem::replace(&mut self.overlay, Overlay::None) {
            Overlay::ProfileLoad { sel, rename } => (sel, rename),
            other => {
                self.overlay = other;
                return;
            }
        };
        if let Some((at, buf)) = rename {
            self.profile_rename_key(sel, at, buf, key);
            return;
        }
        let last = self.profiles.len().saturating_sub(1);
        sel = sel.min(last);
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Up => sel = sel.saturating_sub(1),
            KeyCode::Down => sel = (sel + 1).min(last),
            KeyCode::Enter => {
                self.apply_profile(sel);
                return;
            }
            KeyCode::Char('r') => {
                if let Some(name) = self.profiles.get(sel).map(|p| p.name.clone()) {
                    self.overlay = Overlay::ProfileLoad {
                        sel,
                        rename: Some((sel, name)),
                    };
                    return;
                }
            }
            KeyCode::Char('d') => {
                if let Some(p) = self.profiles.get(sel).cloned() {
                    self.profiles.remove(sel);
                    self.warning = Some(format!("`{}` deleted", p.name));
                    if self.profile_name.as_deref() == Some(p.name.as_str()) {
                        self.profile_name = None;
                    }
                }
                if self.profiles.is_empty() {
                    self.overlay = Overlay::None;
                    return;
                }
                sel = sel.min(self.profiles.len() - 1);
            }
            _ => {}
        }
        self.overlay = Overlay::ProfileLoad { sel, rename: None };
    }

    /// The rename input's keys (round 3 M10): text feeds the name,
    /// `enter` commits the trimmed text — empty and taken names are
    /// refused in the footer, the input stays open — `esc` cancels the
    /// rename but keeps the manager under the renamed row. Renaming the
    /// *working* profile moves the headline name with it.
    fn profile_rename_key(&mut self, sel: usize, at: usize, mut buf: String, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.overlay = Overlay::ProfileLoad {
                    sel: at,
                    rename: None,
                };
                return;
            }
            KeyCode::Backspace => {
                buf.pop();
            }
            KeyCode::Enter => {
                let name = buf.trim().to_owned();
                if name.is_empty() {
                    self.warning = Some(
                        "a profile needs a name — type one, or esc cancels the rename".to_owned(),
                    );
                } else if name == TextSets::DEFAULT {
                    self.warning = Some(format!(
                        "`{}` is the open pool, never a profile name",
                        TextSets::DEFAULT
                    ));
                } else if self.profiles.iter().any(|p| p.name == name) {
                    self.warning =
                        Some(format!("`{name}` is taken — a profile needs its own name"));
                } else if let Some(p) = self.profiles.get_mut(at) {
                    if self.profile_name.as_deref() == Some(p.name.as_str()) {
                        self.profile_name = Some(name.clone());
                    }
                    p.name = name;
                    self.overlay = Overlay::ProfileLoad {
                        sel: at,
                        rename: None,
                    };
                    return;
                }
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                buf.push(c);
            }
            _ => {}
        }
        self.overlay = Overlay::ProfileLoad {
            sel,
            rename: Some((at, buf)),
        };
    }

    /// Make saved profile `at` the working state: its set gates (a
    /// deleted set falls back to `default`, said out loud), its rows
    /// and filters commit straight through — the draft follows so the
    /// page shows exactly what was loaded (round 2 M8).
    fn apply_profile(&mut self, at: usize) {
        let Some(p) = self.profiles.get(at).cloned() else {
            return;
        };
        if p.set != TextSets::DEFAULT && self.sets.find(&p.set).is_none() {
            self.warning = Some(format!(
                "`{}` asked for the deleted set `{}` — the pool is open again",
                p.name, p.set
            ));
            TextSets::DEFAULT.clone_into(&mut self.sets.active);
        } else {
            self.sets.active.clone_from(&p.set);
        }
        self.sync_gate();
        self.rows = p.rows;
        self.draft.rows = p.rows;
        self.draft.sources = p.filters;
        self.prune_draft_chips();
        self.commit_sources();
        self.profile_name = Some(p.name);
        self.draft.row = Draft::SET;
        self.draft.chip = 0;
        self.draft.edit = false;
        self.draft.filters_in = false;
        self.draft.filters_col = FiltersCol::default();
    }

    /// `space` on a tree part: the whole subtree in, or out. `default`
    /// is browsed, never edited. A cut through a stored ancestor spares
    /// the branches beside the cut — the corpus's own directory names
    /// reopen them (see `TextSet::remove`).
    fn sets_toggle(&mut self) {
        if self.browsing_default() {
            self.warning = Some(
                "default is every text — press n to make a set before selecting parts".to_owned(),
            );
            return;
        }
        let Some(node) = self.set_tree().into_iter().nth(self.config_nav.tree_sel) else {
            return;
        };
        let name = self.set_cur();
        let ids: Vec<String> = self
            .corpus
            .entries()
            .iter()
            .map(|e| e.meta.id.clone())
            .collect();
        let kids = move |dir: &str| {
            let pre = format!("{dir}/");
            let mut kids: Vec<String> = ids
                .iter()
                .filter_map(|id| id.strip_prefix(&pre))
                .map(|tail| tail.split('/').next().unwrap_or(tail).to_owned())
                .collect();
            kids.sort_unstable();
            kids.dedup();
            kids
        };
        // The edit lands on a clone first: while the set is the live
        // gate it may not lose its last part, and no edit may leave the
        // gate offering nothing — the mirror in the filter has to keep
        // telling the truth (plan `improved-config`).
        let Some(set) = self.sets.find(&name) else {
            return;
        };
        let mut edited = set.clone();
        edited.toggle(&node.path, kids);
        if self.sets.active == name {
            if edited.nodes.is_empty() {
                self.warning = Some(format!(
                    "`{name}` gates the pool — press a on default to release it first"
                ));
                return;
            }
            let probe = Filter {
                set_nodes: edited.nodes.clone(),
                ..self.filter.clone()
            };
            let offered = self
                .corpus
                .entries()
                .iter()
                .filter(|e| probe.passes(e))
                .count();
            if offered == 0 {
                self.warning = Some(format!(
                    "no text of `{name}` would survive the source selection — the part stays in"
                ));
                return;
            }
        }
        if let Some(set) = self.sets.find_mut(&name) {
            *set = edited;
        }
        self.sync_gate();
    }

    /// `t` on a tree row: the Texts tab on this node — a text leaf opens
    /// its page, a directory stands the explorer on it. The jump rides
    /// above a `Link` marker, so one `Esc` returns to the sets page.
    fn sets_goto_texts(&mut self) {
        let Some(node) = self.set_tree().into_iter().nth(self.config_nav.tree_sel) else {
            return;
        };
        if node.leaf {
            self.goto_texts_text(&node.path, None);
        } else {
            self.goto_texts_dir(&node.path);
        }
    }

    /// The sets page's help window: the set under the list cursor, the
    /// tree part under the tree cursor, or the name being typed.
    fn sets_help(&self) -> Vec<String> {
        if let Some(naming) = &self.config_nav.naming {
            return vec![
                match &naming.old {
                    None => "naming a new set — type its name".to_owned(),
                    Some(old) => format!("renaming `{old}` — type the new name"),
                },
                "enter accepts · esc cancels".to_owned(),
                "`default` and names already taken are refused".to_owned(),
            ];
        }
        let gating = |name: &str| -> &'static str {
            if self.sets.active == name {
                " · ● this set gates the pool right now"
            } else {
                ""
            }
        };
        match self.config_nav.col {
            SetCol::List => {
                let name = self.set_cur();
                if name == TextSets::DEFAULT {
                    vec![
                        "default — every text at once, always available".to_owned(),
                        format!(
                            "The pool stays as the Recommender page's chips cut it{}",
                            gating(&name)
                        ),
                        "It cannot be renamed, deleted, or edited — browse it with →".to_owned(),
                        "n makes a set · a gates the pool with this row · esc leaves the page"
                            .to_owned(),
                    ]
                } else {
                    let total = self.corpus.entries().len();
                    let in_set = self
                        .corpus
                        .entries()
                        .iter()
                        .filter(|e| {
                            self.sets
                                .find(&name)
                                .is_some_and(|s| s.contains(&e.meta.id))
                        })
                        .count();
                    vec![
                        format!("`{name}` — {in_set} of {total} texts{}", gating(&name)),
                        "→ walks to the tree · space selects whole parts".to_owned(),
                        "r rename · d delete · a gates the pool with this set".to_owned(),
                    ]
                }
            }
            SetCol::Tree => {
                let Some(node) = self.set_tree().into_iter().nth(self.config_nav.tree_sel) else {
                    return vec!["the tree is empty — the corpus holds no texts".to_owned()];
                };
                let browsed = self.set_cur();
                let what = if node.leaf { "a text" } else { "a whole part" };
                let mut lines = vec![
                    format!("{}{} — {what}", "  ".repeat(node.depth), node.label),
                    format!(
                        "{} {} of {} texts are in `{browsed}`",
                        node.mark(),
                        node.chosen,
                        node.total
                    ),
                ];
                if self.browsing_default() {
                    lines.push(
                        "default reads but never changes — n makes a set you can edit".to_owned(),
                    );
                } else {
                    let keys = if node.leaf {
                        "space puts the text in or out · enter walks back · t opens it on Texts"
                    } else {
                        "space puts the whole part in or out · enter folds it · t opens it on Texts"
                    };
                    lines.push(keys.to_owned());
                }
                lines
            }
        }
    }
}
