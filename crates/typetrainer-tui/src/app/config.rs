//! The Config tab (plan `improved-config`): a sidebar of config **pages**
//! beside the focused page's controls, with a help window under them
//! naming the option the cursor is on. Two pages: the *Recommender* —
//! the trial window, the per-kind criteria and the source chips, the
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
    DIFFICULTY_MAX, DIFFICULTY_MIN, Filter, LENGTH_MAX, LENGTH_MIN, TextSets, WINDOW_MAX,
    WINDOW_MIN, Weight,
};

use super::{App, Draft, DraftPanel, Screen, SourceChips};

/// One page of the Config tab's sidebar.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ConfigPage {
    /// The recommender's draft: window, per-kind profiles, source chips.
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
            // The shell's friendly crosslinks keep working here: the
            // draft applies silently on the way out, the run survives.
            KeyCode::Char('s') => self.goto(Screen::Stats),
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
        let kind = self.draft.kind;
        self.window_words != self.draft.window_words
            || self.config.for_kind(kind) != self.draft.rows
            || self.config.for_kind(kind.other()) != self.draft.other
            || self.sources != self.draft.sources
    }

    /// The Recommender page's keys — the `f` overlay's language without
    /// its `Tab` (the tab bar owns that key on a tab): `↑`/`↓` walk the
    /// cursor, `enter` selects the row under it, and on a selected row
    /// the arrows change meaning (`↑`/`↓` the five relevance stops,
    /// `←`/`→` the slider); `k` flips the prose · code profile, `p`
    /// walks criteria ⇄ sources. `Esc` is the tab's.
    fn on_recommender_key(&mut self, key: KeyEvent) {
        match key.code {
            // The prose · code switch and the panel walk answer on both
            // halves, so neither key can trap the cursor.
            KeyCode::Char('k') => self.switch_kind(),
            KeyCode::Char('p') => self.switch_panel(true),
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
            _ => {}
        }
    }

    /// Re-cut the draft from the committed configuration, aimed at the
    /// kind of the text the run is on: every fresh visit to the Config
    /// tab starts the Recommender page showing what is actually in
    /// force, so looking around never implies an edit (plan
    /// `improved-config`).
    pub(crate) fn seed_draft(&mut self) {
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
    }

    /// `k`: switch which kind's profile the criteria panel is tuning. The
    /// two drafts swap — edits made on either side survive the flip, and
    /// the row cursor and selection ride along (both panels have the same
    /// rows), so tuning prose then code then walking back loses nothing.
    fn switch_kind(&mut self) {
        self.draft.kind = self.draft.kind.other();
        std::mem::swap(&mut self.draft.rows, &mut self.draft.other);
    }

    /// `p`: criteria gauges ⇄ source chips. (The tab *bar* owns `Tab`
    /// while a page is up.)
    fn switch_panel(&mut self, forward: bool) {
        self.draft.panel = self.draft.panel.shifted(forward);
    }

    /// Keys of the sources panel — everything but the tab-wide ones:
    /// the arrows walk the chip cursor, `space`/`enter` toggle the chip
    /// under it, and `a` lights every chip or clears them (`a` on a
    /// full board is the way back to *all*).
    fn on_sources_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Left => self.walk_chip(false),
            KeyCode::Down | KeyCode::Right => self.walk_chip(true),
            KeyCode::Enter | KeyCode::Char(' ') => self.toggle_chip(),
            KeyCode::Char('a') => self.select_all_chips(),
            _ => {}
        }
    }

    /// The chip board for the *draft's* selection: every language and
    /// category the corpus offers, with the texts each one holds, plus
    /// any chosen value the corpus no longer has (lit at `0`, so a stale
    /// choice stays visible and togglable instead of silently dropped).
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
            self.draft.sources = typetrainer_core::select::Sources::default();
        } else {
            self.draft.sources.languages = chips.languages.iter().map(|(v, _)| v.clone()).collect();
            self.draft.sources.categories =
                chips.categories.iter().map(|(v, _)| v.clone()).collect();
        }
        self.draft.chip %= total;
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
            ConfigPage::Recommender => {
                if self.draft.panel == DraftPanel::Sources {
                    let chips = self.source_chips();
                    let total = chips.languages.len() + chips.categories.len();
                    let on_languages = total > 0 && self.draft.chip % total < chips.languages.len();
                    let dim = if on_languages {
                        "languages"
                    } else {
                        "categories"
                    };
                    let chip = if total == 0 {
                        "The corpus offers no chips at all — every text may be picked.".to_owned()
                    } else {
                        let (value, count) = if on_languages {
                            chips.languages[self.draft.chip % total].clone()
                        } else {
                            chips.categories[self.draft.chip % total - chips.languages.len()]
                                .clone()
                        };
                        format!("The {dim} chip under the cursor: `{value}` ({count} texts).")
                    };
                    vec![
                        format!("{} — which texts the pool may offer", dim),
                        chip,
                        "space toggles the chip · a lights all, or clears back to all".to_owned(),
                        "an empty group offers all · p walks back to the criteria · esc applies"
                            .to_owned(),
                    ]
                } else {
                    let mut lines = match self.draft.row {
                        0 => vec![
                            "window — how many words one run shows".to_owned(),
                            format!(
                                "The recommender cuts slices about {} words long from what it picks.",
                                self.draft.window_words
                            ),
                        ],
                        1 => vec![
                            "length — the slice length the pick reaches for".to_owned(),
                            format!("Target: {:.0} words.", self.draft.rows.length.target),
                        ],
                        2 => vec![
                            "difficulty — characters per word the run should average".to_owned(),
                            format!("Target: {:.1} ch/word.", self.draft.rows.difficulty.target),
                        ],
                        3 => vec![
                            "weakness — leans picks toward text where your typing breaks"
                                .to_owned(),
                            "The keyboard model measures it; the row only carries a relevance."
                                .to_owned(),
                        ],
                        4 => vec![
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
                        "↑/↓ walk the rows · enter selects for editing · k prose · code · p sources"
                            .to_owned()
                    });
                    lines
                }
            }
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
        if name != TextSets::DEFAULT {
            let Some(set) = self.sets.find(&name) else {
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
        self.sets.active = name;
        self.sync_gate();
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
