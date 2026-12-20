//! The Texts tab (plan `texts-tab`): the corpus as a directory tree in
//! the sidebar — corpus ▸ source ▸ category ▸ language ▸ text — beside a
//! page of metadata and a scrollable, slice-mapped preview. The rows
//! derive from the corpus itself (alphabetically, mirroring the
//! directories), never from the attempt log like Stats' chains.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use typetrainer_core::corpus::SliceNode;
use typetrainer_core::trial;

use super::{App, Layer, Screen, SliceMap, node_depth};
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
            map: SliceMap::Off,
        });
        self.session.pause();
        self.screen = Screen::Texts;
        // The slice the run typed should head the preview it crossed
        // over to read.
        if let Some((start, _)) = slice {
            self.texts_focus(start);
        }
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
    /// one is open, onto the descended level's remembered row otherwise.
    fn set_texts_selected(&mut self, row: usize) {
        if let Some(Layer::TextsPage { entry, .. }) = self.nav.last_mut() {
            *entry = row;
        } else {
            let level = self.texts_level();
            self.explore.sel[level] = row;
        }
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
                        map: SliceMap::Off,
                    });
                }
            }
            // The page's own rows: `set` above moved the focus (the
            // highlight and location follow), and a slice also scrolls
            // its first line to the top of the preview.
            TextsRow::Slice(start, _) => self.texts_focus(start),
        }
    }

    /// Scroll the open page's preview so the char at `start` heads the
    /// reading pane — `Enter` on a slice row. The wrap is the
    /// renderer's own (`viewer_row_of`) at the last frame's geometry,
    /// so the line named is the line shown; before the first frame
    /// there is no geometry to ask and the scroll simply stays.
    fn texts_focus(&mut self, start: usize) {
        let rect = crate::ui::texts_preview_rect(self.viewport);
        if rect.width < 3 || rect.height < 3 {
            return;
        }
        let Some(Layer::TextsPage { id, entry, map, .. }) = self.nav.last().cloned() else {
            return;
        };
        let slice = self.texts_slice(&id, entry);
        let Some(found) = self.corpus.find(&id) else {
            return;
        };
        let width = usize::from(rect.width.saturating_sub(2)).max(1);
        let target = crate::ui::viewer_row_of(
            &found.text,
            slice,
            &found.meta.slices,
            map,
            width,
            &self.theme,
            start,
        );
        if let Some(Layer::TextsPage { scroll, .. }) = self.nav.last_mut() {
            *scroll = target;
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
    /// (like Stats); plain arrows scroll the page's preview, and on the
    /// explorer levels they do nothing — there is nothing to scroll.
    /// `Enter`/`o` open the highlighted row, `Esc` steps back, `s`
    /// cycles the preview's slice map, and the shell keys (`Tab`, `?`,
    /// `q`) work everywhere.
    pub(crate) fn on_texts_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::ALT) {
            self.on_texts_alt(key.code);
            return;
        }
        if self.shell_keys(key.code) {
            return;
        }
        let on_page = matches!(self.nav.last(), Some(Layer::TextsPage { .. }));
        let marker = match self.nav.last() {
            Some(Layer::Link { from }) => Some(*from),
            _ => None,
        };
        match key.code {
            KeyCode::Esc => {
                if on_page {
                    self.texts_back();
                } else if let Some(from) = marker {
                    // A crosslink escapes as a unit (plan `texts-tab`):
                    // once its page is closed, the marker at this tab's
                    // root is the way out — the tab *Go to* came from,
                    // its own stack still on top of it. `Alt+←` remains
                    // the one-directory-at-a-time walk.
                    self.nav.pop();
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
            _ if on_page => self.on_preview_key(key.code),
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

    /// The preview reader, live while a page is open: `↑/↓` and
    /// `PgUp/PgDn` scroll (the renderer clamps to the wrapped text),
    /// `Home/End` jump, `s` cycles the slice map over it.
    fn on_preview_key(&mut self, code: KeyCode) {
        if code == KeyCode::Char('s') {
            let has_tree = self
                .nav
                .last()
                .and_then(|layer| match layer {
                    Layer::TextsPage { id, .. } => Some(id.clone()),
                    _ => None,
                })
                .is_some_and(|id| self.tree_of(&id).is_some());
            if has_tree && let Some(Layer::TextsPage { map, .. }) = self.nav.last_mut() {
                *map = map.next();
            }
            return;
        }
        if let Some(Layer::TextsPage { scroll, .. }) = self.nav.last_mut() {
            match code {
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
                KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                KeyCode::PageDown => *scroll = scroll.saturating_add(10),
                KeyCode::Home => *scroll = 0,
                KeyCode::End => *scroll = u16::MAX,
                _ => {}
            }
        }
    }

    /// The escape-stack breadcrumbs of the Texts tab: `Texts ▸ Built in
    /// ▸ Books ▸ English ▸ title` — the shape [`App::crumbs`] takes when
    /// the tab is in view.
    #[must_use]
    pub fn texts_crumbs(&self) -> Vec<String> {
        let mut out = vec!["Texts".to_owned()];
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

    /// The location line of the Texts tab: the crumbs plus the page's
    /// focused slice, named without the sidebar's indent.
    #[must_use]
    pub fn texts_location(&self) -> Vec<String> {
        let mut parts = self.texts_crumbs();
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

    /// A Texts crumb click (plan `texts-tab`): step back until the
    /// clicked crumb is the deepest one — crumb `k` has exactly `k`
    /// descended parts, `Texts` itself none. The walk is the `Esc`
    /// walk, one step at a time, so every level in between stays
    /// consistent; the crosslink marker under the root is not this
    /// tab's way out and stays put.
    pub(crate) fn texts_goto_crumb(&mut self, i: usize) {
        let steps = self.texts_crumbs().len().saturating_sub(i + 1);
        for _ in 0..steps {
            if !self.texts_back() {
                break;
            }
        }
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
