//! The Texts tab (plan `texts-tab`): the corpus as a directory tree in
//! the sidebar — corpus ▸ source ▸ category ▸ language ▸ text — beside a
//! page of metadata and a scrollable, slice-mapped preview. The rows
//! derive from the corpus itself (alphabetically, mirroring the
//! directories), never from the attempt log like Stats' chains.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::corpus::SliceNode;
use typetrainer_core::trial;
use typetrainer_stats::series;

use super::{
    App, ChainNav, Layer, Overlay, RunOrigin, Screen, SidebarTab, SliceMap, StatsScope, node_depth,
    node_has_subs,
};
use crate::ui::short::{kind_name, lang_name};

/// The id of the built-in corpus — the explorer's only source row for
/// now (`--texts` roots could join it later, plan `texts-tab`).
pub const SOURCE_BUILT_IN: &str = "built-in";

/// The source row's display name.
#[must_use]
pub fn source_label(source: &str) -> &str {
    match source {
        SOURCE_BUILT_IN => "Built in",
        other => other,
    }
}

/// Where the Texts explorer stands: the descended corpus directory with
/// each level's remembered row — the explorer's mirror of
/// [`super::ChainNav`]. A text page (a [`Layer::TextsPage`] on top of
/// the stack) overrides the deepest level with its own row.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ExplorerNav {
    /// The opened corpus root ([`SOURCE_BUILT_IN`] for now).
    pub source: Option<String>,
    /// The opened category directory.
    pub category: Option<String>,
    /// The opened language directory.
    pub lang: Option<String>,
    /// Each level's highlighted row, in level order: source, category,
    /// language, text. The text level's row only matters while the
    /// explorer (not a page) lists the texts themselves.
    pub sel: [usize; 4],
    /// The explorer previews the text its cursor rests on (owner,
    /// `texts-tab` review): which text and how far its preview is
    /// scrolled by hand — a row the cursor moved on from previews from
    /// its top again. The slice map is the tab's [`App::texts_map`].
    pub preview: Option<Peek>,
}

/// The explorer's live preview of the text under its cursor (owner,
/// `texts-tab` review round 2): the scroll the peek reader set by
/// hand. The slice map is not per-entry state — `s` sets the tab-wide
/// [`App::texts_map`] (review round 3), so it stays the same as the
/// cursor, pages and crosslinks switch entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peek {
    /// The previewed text's corpus id.
    pub id: String,
    /// The first visible line of its wrapped preview.
    pub scroll: u16,
}

/// One Texts sidebar row: a step into the corpus directory tree, or a
/// slice of the open text page. The count riding the row (see
/// [`App::texts_rows`]) reads per kind: texts inside a directory, words
/// for a text or slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextsRow {
    /// A corpus root (`Built in` for now); count = texts installed.
    Source(String),
    /// A category directory; count = texts inside.
    Category(String),
    /// A language directory; count = texts inside.
    Lang(String),
    /// A text, by corpus id; count = its words. Row `0` of a text page
    /// is this row too: the text itself beside its slices.
    Text(String),
    /// A named slice node of the open text, `(start, len)`; count = its
    /// words.
    Slice(usize, usize),
}

impl App {
    /// *Go to Text* / *Go to slice* (plan `texts-tab`): jump from Stats
    /// to this tab's page of the text, focusing the run's slice when
    /// one is given. Stats' own layers stay untouched below a [`Layer::Link`]
    /// marker, so `Esc` walks back to the menu the jump came from. Any
    /// earlier crosslink pair (marker and page) is popped first: one
    /// *Go to* never stacks on the back of another.
    pub(crate) fn goto_texts_text(&mut self, id: &str, slice: Option<(usize, usize)>) {
        let from = self.screen;
        while matches!(
            self.nav.last(),
            Some(Layer::TextsPage { .. } | Layer::Link { .. })
        ) {
            self.nav.pop();
        }
        self.nav.push(Layer::Link { from });
        self.texts_place(id);
        // Row 0 is the text, the tree rows follow: a range that names
        // no node lands there (the stats rule).
        let entry = slice
            .and_then(|(start, len)| {
                self.texts_page_rows(id)
                    .iter()
                    .position(|(row, _)| *row == TextsRow::Slice(start, len))
            })
            .unwrap_or(0);
        self.nav.push(Layer::TextsPage {
            id: id.to_owned(),
            entry,
            scroll: 0,
        });
        self.session.pause();
        self.screen = Screen::Texts;
        // The slice the run typed should head the preview it crossed
        // over to read.
        self.texts_follow();
    }

    /// `s` on the Texts tab (plan `improved-ui` M1): jump to Stats with
    /// this row selected on the by-type chain — descended to the
    /// deepest level the row names, the row itself the highlighted one
    /// there, so its runs are the scoped list. A source row lands on
    /// the kinds root. An item no run has finished yet has no stats to
    /// show: the tab stays put and the footer says so. The nav stack
    /// rides between the pair tabs (their `Tab` is one walk), so the
    /// Texts context survives the jump whole.
    pub(crate) fn goto_stats_row(&mut self, row: &TextsRow) {
        let at =
            |list: &[(String, usize)], want: &str| list.iter().position(|(name, _)| name == want);
        let mut chain = ChainNav::default();
        match row {
            TextsRow::Source(_) => {}
            TextsRow::Category(category) => {
                let kinds = series::kinds(&self.attempts, self.sort);
                let Some(k) = at(&kinds, category) else {
                    return self.no_runs_yet(kind_name(category));
                };
                chain.sel[0] = k;
            }
            TextsRow::Lang(lang) => {
                let Some(category) = self.explore.category.clone() else {
                    return;
                };
                let langs = series::languages_in(&self.attempts, &category, self.sort);
                let Some(l) = at(&langs, lang) else {
                    return self.no_runs_yet(lang_name(lang));
                };
                let kinds = series::kinds(&self.attempts, self.sort);
                chain.sel[0] = at(&kinds, &category).unwrap_or(0);
                chain.kind = Some(category);
                chain.sel[1] = l;
            }
            TextsRow::Text(_) | TextsRow::Slice(..) => {
                // A slice row only exists on an open page: its text is
                // the page's.
                let id = match row {
                    TextsRow::Text(id) => id.clone(),
                    _ => match self.texts_page() {
                        Some((id, _)) => id.clone(),
                        None => return,
                    },
                };
                let kind = series::category_of(&id);
                let lang = series::language_of(&id);
                let texts = series::texts_by(&self.attempts, Some(kind), Some(lang), self.sort);
                let Some(t) = at(&texts, &id) else {
                    let title = self.text_title(&id);
                    return self.no_runs_yet(&title);
                };
                let kinds = series::kinds(&self.attempts, self.sort);
                let langs = series::languages_in(&self.attempts, kind, self.sort);
                chain.sel[0] = at(&kinds, kind).unwrap_or(0);
                chain.sel[1] = at(&langs, lang).unwrap_or(0);
                chain.kind = Some(kind.to_owned());
                chain.lang = Some(lang.to_owned());
                chain.sel[2] = t;
            }
        }
        // Land: the by-type tab, a row scope, the chain as descended.
        // A text page left open from an earlier visit would hide the
        // chain under it, so it closes first.
        if self.stats_page().is_some() {
            self.close_text_page();
        }
        self.sidebar_tab = SidebarTab::Type;
        self.stats_scope = StatsScope::Row;
        self.stats_selected = 0;
        self.stats_type = chain;
        self.goto(Screen::Stats);
        // A slice row lands **on its stats page** with that slice's row
        // focused (owner review 2026-12-21): the page carries the
        // slice's partial numbers, and its run list is the slice's.
        if let TextsRow::Slice(start, len) = row {
            let id = match self.texts_page() {
                Some((id, _)) => id.clone(),
                None => return,
            };
            let entry = self.page_entry_for(&id, (*start, *len));
            self.nav.push(Layer::Text { id, entry });
        }
    }

    /// The footer's refusal of a jump onto a row the log has no runs
    /// of — Stats reads the log, so there is nothing to land on (plan
    /// `improved-ui` M1).
    fn no_runs_yet(&mut self, name: &str) {
        self.warning = Some(format!("no runs for {name} yet"));
    }

    /// Stand the explorer on the Texts tab at a corpus **directory**
    /// (plan `improved-config`): the sets page's `t` on a tree part, the
    /// sibling of [`App::goto_texts_text`] for paths that name no text.
    /// The jump rides above a [`Layer::Link`] marker, so one `Esc`
    /// returns to the sets page. A directory deeper than the explorer's
    /// two levels stops at its language half.
    pub(crate) fn goto_texts_dir(&mut self, path: &str) {
        while matches!(
            self.nav.last(),
            Some(Layer::TextsPage { .. } | Layer::Link { .. })
        ) {
            self.nav.pop();
        }
        let from = self.screen;
        self.nav.push(Layer::Link { from });
        self.explore = ExplorerNav::default();
        self.explore.source = Some(SOURCE_BUILT_IN.to_owned());
        let mut parts = path.split('/');
        if let Some(cat) = parts.next() {
            let categories = self.corpus_categories();
            self.explore.sel[1] = categories.iter().position(|c| c == cat).unwrap_or(0);
            self.explore.category = Some(cat.to_owned());
        }
        if let Some(lang) = parts.next() {
            let langs = self.corpus_langs(path.split('/').next().unwrap_or(path));
            self.explore.sel[2] = langs.iter().position(|l| l == lang).unwrap_or(0);
            self.explore.lang = Some(lang.to_owned());
        }
        self.session.pause();
        self.screen = Screen::Texts;
    }

    /// Steer the explorer to a text's place in the corpus: descend to
    /// its category and language directories and stand each level's
    /// cursor on it — the *Go to* version of walking the tree by hand.
    /// A text the corpus lost leaves the explorer at its root.
    fn texts_place(&mut self, id: &str) {
        self.explore = ExplorerNav::default();
        let Some(found) = self.corpus.find(id) else {
            return;
        };
        let category = found.meta.category.clone();
        let lang = found.meta.language.clone();
        let categories = self.corpus_categories();
        let langs = self.corpus_langs(&category);
        // The same alphabetical-by-title order the text level lists.
        let mut titles: Vec<(&str, &str)> = self
            .corpus
            .entries()
            .iter()
            .filter(|e| e.meta.category == category && e.meta.language == lang)
            .map(|e| (e.meta.title.as_str(), e.meta.id.as_str()))
            .collect();
        titles.sort_unstable();
        let e = &mut self.explore;
        e.source = Some(SOURCE_BUILT_IN.to_owned());
        e.sel[1] = categories.iter().position(|c| *c == category).unwrap_or(0);
        e.category = Some(category);
        e.sel[2] = langs.iter().position(|l| *l == lang).unwrap_or(0);
        e.lang = Some(lang);
        e.sel[3] = titles.iter().position(|(_, at)| *at == id).unwrap_or(0);
    }

    /// The open text page of the Texts tab, with its focused row — the
    /// mirror of [`App::stats_page`] on the shared stack.
    #[must_use]
    pub fn texts_page(&self) -> Option<(&String, usize)> {
        self.nav.iter().rev().find_map(|layer| match layer {
            Layer::TextsPage { id, entry, .. } => Some((id, *entry)),
            _ => None,
        })
    }

    /// What the right column previews: the open page shows its text
    /// with the focused row and the scroll — and since the owner's
    /// review (plan `texts-tab`) the explorer previews whatever **text
    /// its cursor rests on**, with the peek's own scroll (review round
    /// 2: *the slice preview should also work on selection*), so a
    /// selection needs no `Enter` to be readable. Both halves ride the
    /// tab's [`App::texts_map`] (review round 3): one map, kept across
    /// entries. `None` on a directory row, where the placeholder note
    /// shows instead.
    #[must_use]
    pub fn texts_preview(&self) -> Option<(String, usize, u16, SliceMap)> {
        if let Some(Layer::TextsPage { id, entry, scroll }) = self.nav.last() {
            return Some((id.clone(), *entry, *scroll, self.texts_map));
        }
        let id = match self.texts_rows().get(self.texts_selected()) {
            Some((TextsRow::Text(id), _)) => id.clone(),
            _ => return None,
        };
        let scroll = self
            .explore
            .preview
            .as_ref()
            .filter(|peek| peek.id == id)
            .map_or(0, |peek| peek.scroll);
        Some((id, 0, scroll, self.texts_map))
    }

    /// How deep the explorer has descended: `0` lists the sources, `1`
    /// a source's categories, `2` a category's languages, `3` a pair's
    /// texts.
    #[must_use]
    pub fn texts_level(&self) -> usize {
        let e = &self.explore;
        usize::from(e.source.is_some())
            + usize::from(e.category.is_some())
            + usize::from(e.lang.is_some())
    }

    /// The Texts sidebar's rows with their counts: the open page lists
    /// the text and its **whole** named tree in document order (every
    /// node, practiced or not — Stats' page lists only what was run,
    /// the explorer shows what exists); the explorer levels walk the
    /// corpus alphabetically, the way the directories sort on disk.
    #[must_use]
    pub fn texts_rows(&self) -> Vec<(TextsRow, usize)> {
        if let Some((id, _)) = self.texts_page() {
            return self.texts_page_rows(id);
        }
        let entries = self.corpus.entries();
        match self.texts_level() {
            0 => vec![(TextsRow::Source(SOURCE_BUILT_IN.to_owned()), entries.len())],
            1 => self
                .corpus_categories()
                .into_iter()
                .map(|category| {
                    let inside = entries
                        .iter()
                        .filter(|e| e.meta.category == category)
                        .count();
                    (TextsRow::Category(category), inside)
                })
                .collect(),
            2 => {
                let Some(category) = self.explore.category.clone() else {
                    return Vec::new();
                };
                self.corpus_langs(&category)
                    .into_iter()
                    .map(|lang| {
                        let inside = entries
                            .iter()
                            .filter(|e| e.meta.category == category && e.meta.language == lang)
                            .count();
                        (TextsRow::Lang(lang), inside)
                    })
                    .collect()
            }
            3 => {
                let (Some(cat), Some(lang)) =
                    (self.explore.category.clone(), self.explore.lang.clone())
                else {
                    return Vec::new();
                };
                let mut texts: Vec<(&str, &str, usize)> = entries
                    .iter()
                    .filter(|e| e.meta.category == cat && e.meta.language == lang)
                    .map(|e| (e.meta.title.as_str(), e.meta.id.as_str(), e.word_count))
                    .collect();
                texts.sort_unstable();
                texts
                    .into_iter()
                    .map(|(_, id, words)| (TextsRow::Text(id.to_owned()), words))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The rows of one text's page: the text itself, then its named
    /// tree flattened depth-first in document order (parents before
    /// children, like the viewer's markers). A tree-less text has no
    /// slice rows: the whole text is its own implicit slice.
    #[must_use]
    pub fn texts_page_rows(&self, id: &str) -> Vec<(TextsRow, usize)> {
        let Some(entry) = self.corpus.find(id) else {
            return vec![(TextsRow::Text(id.to_owned()), 0)];
        };
        let mut rows = vec![(TextsRow::Text(id.to_owned()), entry.word_count)];
        walk_nodes(&entry.meta.slices, &entry.text, &mut rows);
        rows
    }

    /// The focused slice of page row `entry` (`None` on row `0`, the
    /// text itself).
    #[must_use]
    pub fn texts_slice(&self, id: &str, entry: usize) -> Option<(usize, usize)> {
        match self.texts_page_rows(id).get(entry) {
            Some((TextsRow::Slice(start, len), _)) => Some((*start, *len)),
            _ => None,
        }
    }

    /// The sidebar label of a slice row: the named node's name indented
    /// two columns per level (the [`App::slice_label_at`] of the Texts
    /// tab), its raw range when the tree lost it.
    #[must_use]
    pub fn texts_slice_label_at(&self, start: usize, len: usize) -> String {
        let raw = || format!("{start}-{}", start + len);
        let Some((id, _)) = self.texts_page() else {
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

    /// The highlighted Texts sidebar row: the open page's focused row,
    /// else the explorer's remembered row for the descended level.
    #[must_use]
    pub fn texts_selected(&self) -> usize {
        match self.nav.last() {
            Some(Layer::TextsPage { entry, .. }) => *entry,
            _ => self.explore.sel[self.texts_level()],
        }
    }

    /// Move the highlighted Texts row — onto the page's own row while
    /// one is open, onto the descended level's remembered row otherwise
    /// — and let the preview follow it ([`App::texts_follow`], owner:
    /// "scrolling through the parts, the preview should autoscroll so
    /// the selected slice is always in focus").
    fn set_texts_selected(&mut self, row: usize) {
        if let Some(Layer::TextsPage { entry, .. }) = self.nav.last_mut() {
            *entry = row;
        } else {
            let level = self.texts_level();
            self.explore.sel[level] = row;
        }
        self.texts_follow();
    }

    /// `Alt+↑/↓` (and `PgUp/PgDn`, `Home/End`): move the highlighted
    /// row, clamped to the rows on screen.
    pub(crate) fn move_texts_row(&mut self, steps: usize, forward: bool) {
        let last = self.texts_rows().len().saturating_sub(1);
        let current = self.texts_selected().min(last);
        let next = if forward {
            (current + steps).min(last)
        } else {
            current.saturating_sub(steps)
        };
        self.set_texts_selected(next);
    }

    /// Open (Enter / `o` / `Alt+→` / `Alt+Enter`) Texts sidebar row
    /// `row`: a source, category or language descends one level, a text
    /// opens its page, a slice row is already what highlighting does.
    /// Selecting is part of opening — the row is highlighted first.
    pub(crate) fn texts_open_row(&mut self, row: usize) {
        let Some((kind, _)) = self.texts_rows().get(row).cloned() else {
            return;
        };
        self.set_texts_selected(row);
        match kind {
            TextsRow::Source(source) => {
                self.explore.source = Some(source);
                self.explore.sel[1] = 0;
            }
            TextsRow::Category(category) => {
                self.explore.category = Some(category);
                self.explore.sel[2] = 0;
            }
            TextsRow::Lang(lang) => {
                self.explore.lang = Some(lang);
                self.explore.sel[3] = 0;
            }
            TextsRow::Text(id) => {
                if self.texts_page().is_none() {
                    self.nav.push(Layer::TextsPage {
                        id,
                        entry: 0,
                        scroll: 0,
                    });
                }
            }
            // The page's own rows: `set` above moved the focus — the
            // highlight, the location and the preview's scroll all
            // follow the row it names (`texts_follow`).
            TextsRow::Slice(..) => {}
        }
    }

    /// Make the preview show what the cursor rests on (owner, plan
    /// `texts-tab` review): a slice row scrolls its first line to the
    /// top of the reading pane, the text's own row and an explorer
    /// selection go back to the top — the selection is *always in
    /// focus*, keys or clicks alike. The wrap is the renderer's own
    /// (`viewer_row_of`) at the last frame's geometry, so the line
    /// named is the line shown; before the first frame there is no
    /// geometry to ask and the scroll simply stays.
    fn texts_follow(&mut self) {
        let Some((id, entry, _, map)) = self.texts_preview() else {
            return;
        };
        let rect = crate::ui::texts_preview_rect(self.viewport);
        if rect.width < 3 || rect.height < 3 {
            return;
        }
        let Some(found) = self.corpus.find(&id) else {
            return;
        };
        let slice = self.texts_slice(&id, entry);
        let width = usize::from(rect.width.saturating_sub(2)).max(1);
        let target = crate::ui::viewer_row_of(
            &found.text,
            slice,
            &found.meta.slices,
            map,
            width,
            &self.theme,
            slice.unwrap_or_default().0,
        );
        if let Some(Layer::TextsPage { scroll, .. }) = self.nav.last_mut() {
            *scroll = target;
        } else {
            self.explore.preview = Some(Peek { id, scroll: target });
        }
    }

    /// `Alt+←` / `Esc`: one step back — close the text page, or step
    /// the explorer up one directory. `false` at the corpus root, where
    /// `Esc` leaves the tab instead (M3 turns that into the crosslink's
    /// way back to Stats).
    fn texts_back(&mut self) -> bool {
        if let Some(at) = self
            .nav
            .iter()
            .rposition(|layer| matches!(layer, Layer::TextsPage { .. }))
        {
            self.nav.truncate(at);
            return true;
        }
        let e = &mut self.explore;
        if e.lang.take().is_some() {
            e.sel[3] = 0;
        } else if e.category.take().is_some() {
            e.sel[2] = 0;
        } else if e.source.take().is_some() {
            e.sel[1] = 0;
        } else {
            return false;
        }
        true
    }

    /// `Alt+→`: forward — opens the highlighted row. On a page the
    /// sidebar *is* the slice list, so there is nothing deeper.
    fn texts_forward(&mut self) {
        if self.texts_page().is_some() {
            return;
        }
        let row = self.texts_selected();
        self.texts_open_row(row);
    }

    /// The Texts tab's keyboard. `Alt` chords always steer the sidebar
    /// (like Stats); plain arrows scroll whatever preview shows — the
    /// open page or the text the explorer's cursor rests on. `Enter`/`o`
    /// open the highlighted row, `Esc` steps back, `v` cycles the
    /// app-wide slice map over the preview, `s` jumps to Stats scoped
    /// to the row (plan `improved-ui` M1), and the shell keys (`Tab`,
    /// `?`, `q`) work everywhere.
    pub(crate) fn on_texts_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::ALT) {
            self.on_texts_alt(key.code);
            return;
        }
        if self.shell_keys(key.code) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                // A crosslink escapes as one unit (owner, plan
                // `texts-tab` review): the page sits directly above the
                // marker, and the explorer under both was never walked
                // to — the jump only *placed* it — so one `Esc` closes
                // the page and pops the marker together, back on the
                // tab the jump came from. A page opened by browsing
                // still closes onto the explorer one layer at a time,
                // and `Alt+←` stays the walk one directory at a time
                // even above a marker.
                let linked = match self.nav.as_slice() {
                    [.., Layer::Link { from }, Layer::TextsPage { .. }]
                    | [.., Layer::Link { from }] => Some(*from),
                    _ => None,
                };
                if let Some(from) = linked {
                    while matches!(
                        self.nav.last(),
                        Some(Layer::TextsPage { .. } | Layer::Link { .. })
                    ) {
                        self.nav.pop();
                    }
                    self.session.pause();
                    self.screen = from;
                } else if !self.texts_back() {
                    self.goto_practice();
                }
            }
            KeyCode::Enter | KeyCode::Char('o') => {
                let row = self.texts_selected();
                self.texts_open_row(row);
            }
            // `s` jumps to Stats with this row selected as the by-type
            // chain row (plan `improved-ui` M1). A row nothing has been
            // typed in has no stats to land on — stay and say so.
            KeyCode::Char('s') => {
                if let Some((row, _)) = self.texts_rows().get(self.texts_selected()).cloned() {
                    self.goto_stats_row(&row);
                }
            }
            // `r` practises what the page highlights (plan
            // `improved-ui` M3): a slice row starts that slice at once,
            // the text row opens the range picker over the nodes.
            KeyCode::Char('r') => self.texts_practice(),
            _ if self.texts_preview().is_some() => self.on_preview_key(key.code),
            _ => {}
        }
    }

    /// The sidebar's `Alt` chords — the same language as Stats'
    /// [`App::on_sidebar_alt`], aimed at the corpus tree.
    fn on_texts_alt(&mut self, code: KeyCode) {
        match code {
            KeyCode::Left => {
                self.texts_back();
            }
            KeyCode::Right => self.texts_forward(),
            KeyCode::Up => self.move_texts_row(1, false),
            KeyCode::Down => self.move_texts_row(1, true),
            KeyCode::PageUp => self.move_texts_row(10, false),
            KeyCode::PageDown => self.move_texts_row(10, true),
            KeyCode::Home => self.set_texts_selected(0),
            KeyCode::End => {
                let last = self.texts_rows().len().saturating_sub(1);
                self.set_texts_selected(last);
            }
            KeyCode::Enter => {
                let row = self.texts_selected();
                self.texts_open_row(row);
            }
            _ => {}
        }
    }

    /// The preview reader, live wherever a preview shows — an open page
    /// or the explorer's selected text: `↑/↓` and `PgUp/PgDn` scroll
    /// (the renderer clamps to the wrapped text), `Home/End` jump, `v`
    /// cycles the tab's slice map — one mode kept across entries
    /// (review round 3) and across the app (plan `improved-ui` M1) —
    /// and re-focuses the selected row under the
    /// rows the map adds or takes away.
    fn on_preview_key(&mut self, code: KeyCode) {
        if code == KeyCode::Char('v') {
            // One map for the whole app (plan `improved-ui` M1): the
            // cycle rides to the next entry, page or peek alike — and
            // only a text with slices has anything to show.
            let id = match self.nav.last() {
                Some(Layer::TextsPage { id, .. }) => Some(id.clone()),
                _ => self.texts_preview().map(|(id, ..)| id),
            };
            if let Some(id) = id
                && self.tree_of(&id).is_some()
            {
                self.texts_map = self.texts_map.next();
                self.texts_follow();
            }
            return;
        }
        if let Some(Layer::TextsPage { scroll, .. }) = self.nav.last_mut() {
            if let Some(next) = preview_scroll_for(code, *scroll) {
                *scroll = next;
            }
            return;
        }
        let Some((id, ..)) = self.texts_preview() else {
            return;
        };
        let current = self
            .explore
            .preview
            .as_ref()
            .filter(|peek| peek.id == id)
            .map_or(0, |peek| peek.scroll);
        if let Some(next) = preview_scroll_for(code, current) {
            self.explore.preview = Some(Peek { id, scroll: next });
        }
    }

    /// The descended path of the Texts tab: `Built in ▸ Books ▸ English
    /// ▸ title` — the shape [`App::location`] takes when the tab is in
    /// view.
    #[must_use]
    pub fn texts_path(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(source) = &self.explore.source {
            out.push(source_label(source).to_owned());
        }
        if let Some(category) = &self.explore.category {
            out.push(kind_name(category).to_owned());
        }
        if let Some(lang) = &self.explore.lang {
            out.push(lang_name(lang).to_owned());
        }
        if let Some((id, _)) = self.texts_page() {
            out.push(self.text_title(id));
        }
        out
    }

    /// The Texts tab's items in [`App::escape_strip`] (plan
    /// `improved-config` M4): the explorer's descended parts and the
    /// open page — one item per `Esc`, bottom of the stack first, the
    /// way [`App::texts_back`] walks them. A crosslink marker tops the
    /// walk with a single item naming the tab it leads back to: one
    /// `Esc` pops the marker (and the page resting on it) as the unit
    /// the tab's `Esc` treats them as, and the explorer the jump only
    /// *placed* below is not this tab's way out — it never shows.
    #[must_use]
    pub(crate) fn texts_escape_steps(&self) -> Vec<String> {
        let linked = match self.nav.as_slice() {
            [.., Layer::Link { from }, Layer::TextsPage { .. }] | [.., Layer::Link { from }] => {
                Some(*from)
            }
            _ => None,
        };
        if let Some(from) = linked {
            return vec![format!("back to {}", from.label())];
        }
        self.texts_path()
    }

    /// The location line of the Texts tab: the tab's own `Texts` word,
    /// then the descended path plus the page's focused slice, named
    /// without the sidebar's indent.
    #[must_use]
    pub fn texts_location(&self) -> Vec<String> {
        let mut parts = vec!["Texts".to_owned()];
        parts.extend(self.texts_path());
        if let Some((id, entry)) = self.texts_page()
            && let Some((start, len)) = self.texts_slice(id, entry)
        {
            let label = self
                .tree_of(id)
                .and_then(|tree| trial::resolve_slice_label(tree, start, len))
                .unwrap_or_else(|| format!("{start}-{}", start + len));
            parts.push(label);
        }
        parts
    }

    /// The corpus's category directories, alphabetical — the tree the
    /// files were loaded from, read off the metadata.
    #[must_use]
    pub fn corpus_categories(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .corpus
            .entries()
            .iter()
            .map(|e| e.meta.category.clone())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// One category's language directories, alphabetical.
    #[must_use]
    pub fn corpus_langs(&self, category: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .corpus
            .entries()
            .iter()
            .filter(|e| e.meta.category == category)
            .map(|e| e.meta.language.clone())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    // — pick-to-practice (plan `improved-ui` M3) —

    /// The range picker's rows: the text's named nodes flattened in
    /// document order — the page sidebar's rows minus the text row —
    /// each one an endpoint of the picked span. A text without a tree
    /// offers the whole text as its one row.
    #[must_use]
    pub(crate) fn range_pick_rows(&self, id: &str) -> Vec<RangePickRow> {
        let Some(entry) = self.corpus.find(id) else {
            return Vec::new();
        };
        let mut nodes = Vec::new();
        walk_nodes(&entry.meta.slices, &entry.text, &mut nodes);
        let mut rows: Vec<RangePickRow> = nodes
            .iter()
            .filter_map(|(row, words)| match row {
                TextsRow::Slice(s, l) => Some(RangePickRow {
                    label: self.range_pick_label(id, *s, *l),
                    start: *s,
                    len: *l,
                    words: *words,
                }),
                _ => None,
            })
            .collect();
        if rows.is_empty() {
            rows.push(RangePickRow {
                label: "whole text".to_owned(),
                start: 0,
                len: entry.text.chars().count(),
                words: entry.word_count,
            });
        }
        rows
    }

    /// A picker row's label: the named node's name indented per level,
    /// its raw range when the tree lost it — [`App::texts_slice_label_at`]
    /// with an explicit id, since the picker names rows for any text.
    fn range_pick_label(&self, id: &str, start: usize, len: usize) -> String {
        let raw = || format!("{start}-{}", start + len);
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

    /// The char span `start..=` end picker rows cover. Document order
    /// makes it continuous; nesting is guarded by the min/max of the
    /// covered rows (a parent runs past the child its cursor reached).
    #[must_use]
    fn range_pick_span(&self, id: &str, start: usize, end: usize) -> Option<(usize, usize)> {
        let rows = self.range_pick_rows(id);
        let end = end.min(rows.len().saturating_sub(1));
        let (a, b) = (start.min(end), start.max(end));
        let lo = rows.get(a..=b)?.iter().map(|r| r.start).min()?;
        let hi = rows[a..=b].iter().map(|r| r.start + r.len).max()?;
        Some((lo, hi))
    }

    /// `r` on the text page (plan `improved-ui` M3): a slice row starts
    /// that slice at once, the text row opens the range picker over the
    /// nodes. A slice **with subslices** opens that same picker too,
    /// its cursor standing on the slice's own row (owner review
    /// 2026-12-21) — plain `enter` still runs the whole slice, while
    /// the endpoints now reach any of its parts. Anywhere else — the
    /// explorer, a directory — nothing can be practised here.
    fn texts_practice(&mut self) {
        let Some((id, entry)) = self.texts_page().map(|(id, entry)| (id.clone(), entry)) else {
            return;
        };
        match self
            .texts_page_rows(&id)
            .get(entry)
            .map(|(row, _)| row.clone())
        {
            Some(TextsRow::Slice(s, l)) if self.slice_has_subs(&id, s, l) => {
                let start = self
                    .range_pick_rows(&id)
                    .iter()
                    .position(|r| r.start == s && r.len == l)
                    .unwrap_or(0);
                self.overlay = Overlay::RangePick {
                    id,
                    start,
                    end: start,
                };
            }
            Some(TextsRow::Slice(s, l)) => self.start_pick_run(&id, s, s + l),
            Some(TextsRow::Text(_)) if entry == 0 => {
                self.overlay = Overlay::RangePick {
                    id,
                    start: 0,
                    end: 0,
                };
            }
            _ => {}
        }
    }

    /// Whether the slice node `(start, len)` has subslices of its own —
    /// the question that decides whether `r` runs it outright or offers
    /// the picker (owner review 2026-12-21).
    fn slice_has_subs(&self, id: &str, start: usize, len: usize) -> bool {
        self.tree_of(id)
            .is_some_and(|tree| node_has_subs(tree, start, len))
    }

    /// The picker's keys (plan `improved-ui` M3): `↑↓` move the start
    /// cursor, `Shift+↑↓` the end — the span is inclusive and dragging
    /// one endpoint across the other carries it along; `enter` starts
    /// the run over the span, `esc` cancels back onto the page.
    pub(crate) fn on_range_pick_key(&mut self, key: KeyEvent) {
        let Overlay::RangePick { id, start, end } = self.overlay.clone() else {
            return;
        };
        let last = self.range_pick_rows(&id).len().saturating_sub(1);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let (start, end) = match key.code {
            KeyCode::Esc => {
                self.overlay = Overlay::None;
                return;
            }
            KeyCode::Enter => {
                if let Some((lo, hi)) = self.range_pick_span(&id, start, end) {
                    self.start_pick_run(&id, lo, hi);
                }
                return;
            }
            KeyCode::Up if shift => (start.min(end.saturating_sub(1)), end.saturating_sub(1)),
            KeyCode::Down if shift => (start, (end + 1).min(last)),
            KeyCode::Up => {
                let s = start.saturating_sub(1);
                (s, end.max(s))
            }
            KeyCode::Down => {
                let s = (start + 1).min(last);
                (s, end.max(s))
            }
            _ => return,
        };
        self.overlay = Overlay::RangePick { id, start, end };
    }

    /// Start practising chars `lo..hi` of the text (plan
    /// `improved-ui` M3): the trial carries the span — labelled by the
    /// existing resolver when it names one node — the origin remembers
    /// the pick for the quick menu's `b`, and the keyboard returns to
    /// practice, where the clock waits for the first keystroke.
    pub(crate) fn start_pick_run(&mut self, id: &str, lo: usize, hi: usize) {
        let Some(entry) = self.corpus.find(id) else {
            return;
        };
        if hi <= lo {
            return;
        }
        let slice = trial::Slice {
            start: lo,
            len: hi - lo,
            words: span_words(&entry.text, lo, hi),
        };
        self.trial = trial::build_slice(entry, self.mode, slice);
        self.why = None;
        self.run_origin = RunOrigin::Pick;
        self.restart_trial();
        self.overlay = Overlay::None;
        self.run_nav_return = self.nav.clone();
        self.goto(Screen::Practice);
    }
}

/// One selectable row of the range picker (plan `improved-ui` M3): a
/// named slice node (or, for a tree-less text, the whole text) wearing
/// its sidebar label and word count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RangePickRow {
    /// The node's indented name, its raw range when the tree lost it.
    pub label: String,
    /// First char of the node's range.
    pub start: usize,
    /// Char length of the node's range.
    pub len: usize,
    /// Words inside the range.
    pub words: usize,
}

/// The scroll one preview key asks for, `None` when the code is not a
/// scroll key.
fn preview_scroll_for(code: KeyCode, current: u16) -> Option<u16> {
    Some(match code {
        KeyCode::Up | KeyCode::Char('k') => current.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => current.saturating_add(1),
        KeyCode::PageUp => current.saturating_sub(10),
        KeyCode::PageDown => current.saturating_add(10),
        KeyCode::Home => 0,
        KeyCode::End => u16::MAX,
        _ => return None,
    })
}

/// Depth-first flatten for the page rows: every node in document order,
/// each counted by its own words.
fn walk_nodes(list: &[SliceNode], text: &str, rows: &mut Vec<(TextsRow, usize)>) {
    for node in list {
        rows.push((
            TextsRow::Slice(node.start, node.len),
            node_words(text, node),
        ));
        walk_nodes(&node.subs, text, rows);
    }
}

/// Words inside chars `lo..hi` of `text` — a whitespace-transition scan
/// shared by the range picker's runs and the race's (`improved-ui`
/// M3/M4), so a hand-picked span and a raced slice count alike.
#[must_use]
pub(crate) fn span_words(text: &str, lo: usize, hi: usize) -> usize {
    text.chars()
        .skip(lo)
        .take(hi - lo)
        .fold((0_usize, false), |(n, inside), c| {
            if c.is_whitespace() {
                (n, false)
            } else {
                (n + usize::from(!inside), true)
            }
        })
        .0
}

/// The words inside one node's char range — a whitespace-transition
/// scan, no substring materialised (rows are counted every frame).
fn node_words(text: &str, node: &SliceNode) -> usize {
    let mut words = 0_usize;
    let mut inside = false;
    for c in text.chars().skip(node.start).take(node.len) {
        if c.is_whitespace() {
            inside = false;
        } else if !inside {
            inside = true;
            words += 1;
        }
    }
    words
}
