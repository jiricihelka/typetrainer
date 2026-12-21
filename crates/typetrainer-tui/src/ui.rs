//! Rendering: one immediate-mode draw per frame, no state kept here.
//!
//! A tab shell — bar on top, footer below, one tab in between: `Practice`
//! (typing), `Config` (the run and its keys), `Texts` (the corpus explorer,
//! plan `texts-tab`), `Stats` (the year of runs behind the headline EWPM)
//! and `Help` (the manual).
//! Visual language (modern-TUI inspired): rounded panels, dim labels with
//! bold values, a progress bar and one-line key hints. The practice view
//! word-wraps the text; typed characters are correct or wrong, the cursor is
//! a bold reversed block on the first untyped character, and everything ahead
//! of it recedes.
//!
//! Nothing in here names a colour. Every style comes from [`Theme`] — the
//! palette the [`App`] resolved once at startup ([`theme`], `ui/theme.rs`) —
//! so the whole app is retuned from one file and stays legible on a terminal
//! that only has the 16 ANSI colours.

pub(crate) mod short;
pub(crate) mod theme;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Block, BorderType, Chart, Clear, Dataset, Gauge, GraphType, Paragraph, Wrap,
};
use typetrainer_core::engine::{Session, Typed};
use typetrainer_core::select::{DIFFICULTY_MAX, DIFFICULTY_MIN, LENGTH_MAX, LENGTH_MIN, Weight};
use typetrainer_core::trial::TrialMode;
use typetrainer_stats::series::{self, DEFAULT_SPAN, Order};

use crate::app::{
    App, ConfigPage, Draft, FiltersCol, Hit, Layer, MenuTarget, Overlay, Played, Replay, RunOrigin,
    Screen, SelectorRow, SetCol, SidebarTab, SliceMap, TextsRow, YEAR_SECS, run_wpm_series,
    source_label,
};
use crate::ui::short::{kind_name, lang_name, short_kind, short_lang};
use crate::ui::theme::Theme;

/// The frame every panel is drawn in: rounded corners, and a border in the
/// palette's quietest ink so content — not structure — leads the eye.
fn panel(app: &App) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(app.theme.rule())
}

/// The shell: one tab bar on top, the active tab in the middle, one footer
/// language on the bottom. The bar and the footer are painted **last** because
/// the overlays clear the area they sit on — the shell has to survive them.
/// The shell's three rows — tab bar, tab body, footer — cut once so the
/// renderer ([`draw`]) and the click handler ([`stats_hit`]) agree on where
/// the tab lives without either naming the other's business.
fn shell_rows(area: Rect) -> [Rect; 3] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area)
}

pub fn draw(frame: &mut Frame, app: &App) {
    let [bar, body, foot] = shell_rows(frame.area());
    match app.screen {
        Screen::Practice => draw_practice(frame, app, body),
        Screen::Config => draw_config(frame, app, body),
        Screen::Texts => draw_texts(frame, app, body),
        Screen::Stats => draw_stats(frame, app, body),
        Screen::Help => draw_help(frame, app, body),
    }
    if app.overlay == Overlay::Quick {
        draw_quick(frame, app, body);
    }
    match &app.overlay {
        Overlay::ProfileSave { .. } => draw_profile_save(frame, app, body),
        Overlay::ProfileLoad { .. } => draw_profile_load(frame, app, body),
        Overlay::RangePick { .. } => draw_range_pick(frame, app, body),
        _ => {}
    }
    frame.render_widget(footer(app, foot), foot);
    frame.render_widget(tab_bar(app, bar), bar);
}

/// The tab strip: the active tab is told by its accent ink and bold
/// weight alone (owner, 2026-12-19: "The arrow should not be to the
/// left of selected items if they are highlighted using color"), so the
/// cell stays label-width and the columns never move.
fn tab_bar(app: &App, area: Rect) -> Paragraph<'static> {
    let th = &app.theme;
    let mut spans = vec![Span::raw(" ")];
    for tab in Screen::TABS {
        let active = tab == app.screen;
        let style = if active {
            th.accent().add_modifier(Modifier::BOLD)
        } else {
            th.muted()
        };
        spans.push(Span::styled(format!(" {} ", tab.label()), style));
    }
    let name = format!(" typetrainer {} ", env!("CARGO_PKG_VERSION"));
    Paragraph::new(pad_line(
        spans,
        vec![Span::styled(name, th.faint())],
        usize::from(area.width).saturating_sub(1),
    ))
}

/// `left` spans, then `right` spans pushed to the right edge: the one line
/// pattern the tab bar and the footer share. `width` is the reference width the
/// line is designed for; past it the gap collapses and the line truncates.
fn pad_line(left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let used: usize = left.iter().chain(right.iter()).map(Span::width).sum();
    let gap = width.saturating_sub(used);
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right);
    Line::from(spans)
}

/// The profile dialogs' footer lines: the `s` name field, and the `l`
/// manager — while `r` has a rename open, the input owns the line
/// (round 3 M10).
fn profile_footer(overlay: &Overlay, mut hint: impl FnMut(&str, &str)) {
    match overlay {
        Overlay::ProfileSave { .. } => {
            hint("type", "the name");
            hint("enter", "save");
            hint("esc", "cancel");
        }
        Overlay::ProfileLoad {
            rename: Some(_), ..
        } => {
            hint("type", "the name");
            hint("enter", "accept");
            hint("esc", "cancel the rename");
        }
        Overlay::ProfileLoad { .. } => {
            hint("↑↓", "choose");
            hint("enter", "load");
            hint("r", "rename");
            hint("d", "delete");
            hint("esc", "cancel");
        }
        _ => {}
    }
}

/// The Config tab's footer: the focused page owns the keys (plan
/// `improved-config`), the way the top layer owns Stats' — the criteria
/// gauges, the filter lists and the sets tree each name their own cursor
/// keys, and every one of them names `p`/`alt-↑↓` and the way out.
fn config_hints(app: &App, hint: &mut impl FnMut(&str, &str)) {
    match app.config_nav.top() {
        ConfigPage::TextSets => {
            if app.config_nav.naming.is_some() {
                hint("type", "the name");
                hint("enter", "accept");
                hint("esc", "cancel the name");
            } else if app.config_nav.col == SetCol::List {
                hint("↑↓", "set");
                hint("n", "new");
                hint("r", "rename");
                hint("d", "delete");
                hint("a", "activate");
                hint("→", "tree");
            } else {
                hint("↑↓", "part");
                hint("space", "select");
                hint("enter", "fold");
                hint("t", "open on Texts");
                hint("←", "set list");
            }
        }
        ConfigPage::Recommender => {
            if app.draft.filters_in {
                hint("↑↓", "value");
                hint("space", "toggle");
                hint("a", "all");
                hint("←→", "cross");
            } else if app.draft.row == Draft::SET {
                hint("←→", "cycle set");
            } else if app.draft.row == Draft::FILTERS {
                hint(
                    "enter",
                    if app.draft.filters_open {
                        "close filters"
                    } else {
                        "open filters"
                    },
                );
            } else if app.draft.edit {
                hint("enter", "deselect");
                hint("↑↓", "relevance");
                match app.draft.row {
                    1 => hint("←→", "words"),
                    2 => hint("←→", "ch/word"),
                    _ => {}
                }
            } else {
                hint("↑↓", "row");
                hint("enter", "select");
            }
            hint("s", "save");
            hint("l", "load");
        }
    }
    hint("alt-↑↓", "pages");
    if app.config_nav.top() == ConfigPage::TextSets {
        // The sets page commits every change as it happens — `esc` only
        // walks back, there is nothing to apply.
        hint("esc", "back");
    } else {
        hint("esc", "apply · back");
    }
    hint("?", "help");
    hint("q", "quit");
}

/// The Stats tab's footer: the top stack layer owns the keys, so the top
/// layer owns the hints too (plan `improved-statistics` round 2) — one
/// branch per [`Layer`], the root last.
fn stats_hints(app: &App, hint: &mut impl FnMut(&str, &str)) {
    match app.top_layer() {
        Some(Layer::Replay(_)) => {
            hint("space", "play / pause");
            hint("-/+", "speed");
            hint("end", "to the end");
            hint("esc", "back to the menu");
        }
        Some(Layer::Viewer { meta, .. }) => {
            hint("↑/↓", "scroll");
            hint("pgup/pgdn", "page");
            hint("end", "to the end");
            if meta.as_ref().is_some_and(|m| !m.slices.is_empty()) {
                hint("v", app.texts_map.next().label());
            }
            hint("esc", "back");
        }
        Some(Layer::Menu { .. }) => {
            hint("↑/↓", "choose");
            hint("enter", "open");
            hint("esc", "back to the list");
        }
        // A Texts layer on top belongs to the other tab — Stats shows
        // its root lists under it (plan `texts-tab`).
        Some(Layer::Text { .. } | Layer::TextsPage { .. } | Layer::Link { .. }) | None => {
            // Round 12 (owner: "In the bottom bar show always only
            // hotkeys that work with the current selection"); the 2026-12-21
            // review dropped `v` and re-aimed `s`/`S` at the sidebar:
            // the run keys appear only over a run. `t` follows the
            // sidebar's highlighted slice.
            if !app.stats_runs().is_empty() {
                let over_slice = app
                    .stats_page()
                    .is_some_and(|(id, entry)| app.text_slice(id, entry).is_some());
                hint("w", "run info");
                hint("t", if over_slice { "to slice" } else { "to text" });
                hint("s", "focus text");
                hint("S", "focus slice");
                hint("r", "race it");
            }
        }
    }
}

/// Where `b` (and the enter-after-graph) leads off a run the user
/// started by hand: back to the text's page for a pick, back to the
/// Stats list for a race (plan `improved-ui` M3, M4) — the footer hint
/// and the quick menu name the same destination.
fn back_hint(app: &App) -> &'static str {
    if matches!(app.run_origin, RunOrigin::Race(_)) {
        "back to the stats"
    } else {
        "back to the text"
    }
}

/// The footer: key caps and what they do on the left, the state of the run on
/// the right — the same language on every tab (`ui-modern` M3).
fn footer(app: &App, area: Rect) -> Paragraph<'static> {
    let th = &app.theme;
    let mut left: Vec<Span<'static>> = Vec::new();
    let mut hint = |key: &str, what: &str| {
        if !left.is_empty() {
            left.push(Span::raw(" "));
        }
        left.push(Span::styled(format!("[{key}]"), th.value()));
        left.push(Span::styled(format!(" {what}"), th.muted()));
    };
    let done = app.session.is_finished();
    match (&app.overlay, app.screen) {
        // An open profile dialog owns the keyboard, so the footer
        // names its keys (round 2 M8; M10 grew `l` into a manager).
        (Overlay::ProfileSave { .. } | Overlay::ProfileLoad { .. }, _) => {
            profile_footer(&app.overlay, &mut hint);
        }
        // A picker owns the keyboard: its two cursors, its start, its
        // cancel (plan `improved-ui` M3).
        (Overlay::RangePick { .. }, _) => {
            hint("↑/↓", "start");
            hint("shift-↑/↓", "end");
            hint("enter", "run the span");
            hint("esc", "cancel");
        }
        // The quick menu owns the keyboard, so the footer names its keys.
        // A picked run (plan `improved-ui` M3) has no recommender walk:
        // the `n`/`p` pair steps aside for the way back.
        (Overlay::Quick, _) => {
            hint("esc", "type on");
            if matches!(app.run_origin, RunOrigin::Recommender) {
                hint("n", "next text");
                hint("p", "back");
            } else {
                hint("b", back_hint(app));
            }
            hint("m", "mode");
            hint("r", "restart");
            hint("tab", "tabs");
        }
        (_, Screen::Practice) if done => {
            if matches!(app.run_origin, RunOrigin::Recommender) {
                hint("enter", "next text");
            } else {
                hint("enter", back_hint(app));
            }
            hint("t", "this text");
            hint("s", "its stats");
            hint("tab", "tabs");
        }
        (_, Screen::Practice) => {
            hint("esc", "menu");
            hint("bksp", "undo a key");
            hint("tab", "tabs");
            if matches!(app.mode, TrialMode::TimeTrial { .. }) {
                hint("ctrl-d", "finish");
            }
        }
        (_, Screen::Config) => config_hints(app, &mut hint),
        (_, Screen::Texts) => texts_hints(app, &mut hint),
        (_, Screen::Stats) => stats_hints(app, &mut hint),
        (_, Screen::Help) => {
            hint("esc", "back to typing");
            hint("q", "quit");
        }
    }

    // The right half: whatever is wrong first; the run's own numbers only get
    // the space when nothing is alerting, so a warning never truncates away.
    let mut right: Vec<Span<'static>> = Vec::new();
    let left_mistakes = app.session.remaining_mistakes();
    if left_mistakes > 0 && !done {
        let plural = if left_mistakes == 1 { "" } else { "s" };
        let note = if app.session.current().is_none() {
            " · the run ends once they are fixed"
        } else {
            " · backspace to fix"
        };
        right.push(Span::styled(
            format!(" {left_mistakes} mistake{plural} left{note} "),
            th.mistake(),
        ));
    }
    if app.session.is_paused() && app.screen == Screen::Practice {
        right.push(Span::styled(" paused ", th.warn()));
    }
    if app.caps_hint {
        right.push(Span::styled(
            " CAPS LOCK? ",
            th.warn().add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(warning) = &app.warning {
        right.push(Span::styled(format!(" {warning} "), th.warn()));
    }
    if right.is_empty() {
        let clock = match app.mode {
            TrialMode::Whole => format!("{:.1}s ", app.session.elapsed_secs()),
            TrialMode::TimeTrial { secs } => format!(
                "{:.1}s left ",
                (f64::from(secs) - app.session.elapsed_secs()).max(0.0)
            ),
        };
        right.push(Span::styled(
            format!("{} · {clock}", app.mode.label()),
            th.muted(),
        ));
    }
    Paragraph::new(pad_line(left, right, usize::from(area.width)))
}

/// The typing screen: minimal keys, so the footer shows only the route out.
fn draw_practice(frame: &mut Frame, app: &App, area: Rect) {
    // Wrap once for the tab: the panel is exactly as tall as the text needs
    // (M1 finding 2 — a 30-row border around four lines is a void, not a
    // panel), and the word bar stays pinned to the bottom.
    let inner_w = usize::from(area.width.saturating_sub(2));
    // The recording's cursor for a race (plan `improved-ui` M4), held
    // still by the very pausing that holds the session clock.
    let ghost = app.race_ghost();
    let (lines, cursor_line) = wrapped_lines(&app.session, inner_w, &app.theme, ghost);
    // Heights decided arithmetically, never left to a shrinking `Layout`:
    // stats 3 + gauge 1 + word bar 3 are fixed and the panel takes what the
    // text needs. The gap below it is a flexible slot — it absorbs all slack
    // so the word bar stays pinned to the bottom of the tab, while its 0/1
    // floor keeps the panel from being squeezed on a tiny terminal.
    let room = area.height.saturating_sub(7);
    let want = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let want = want.max(3);
    let gap = u16::from(want.saturating_add(1) <= room);
    let panel_h = want.min(room.saturating_sub(gap));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(panel_h),
            Constraint::Min(gap),
            Constraint::Length(3),
        ])
        .split(area);

    frame.render_widget(stats_panel(app), chunks[0]);
    frame.render_widget(progress_bar(app), chunks[1]);
    frame.render_widget(
        practice_panel(app, lines, cursor_line, chunks[2]),
        chunks[2],
    );
    frame.render_widget(typed_bar(app, chunks[4]), chunks[4]);
    if app.session.is_finished() && app.overlay == Overlay::None {
        draw_results(frame, app, area);
    }
}

/// The end screen: covers the practice tab with the score, the text
/// provenance, a braille speed chart (5 s sliding average, zero baseline,
/// centered average-WPM line) and the (auto-sized) miss list. The footer the
/// shell draws below carries the keys (`enter` on, `t` text, `s` stats).
/// The trial's title with its named slice attached: `Song · Chorus`
/// when the run sits on a named node (plan `named-slices`), the bare
/// title otherwise — hand-made ranges stay nameless there and the
/// practice header shows their raw span.
fn trial_heading(app: &App) -> String {
    let base = match app.trial.slice_label.as_deref() {
        Some(label) => format!("{} · {label}", app.trial.title),
        None => app.trial.title.clone(),
    };
    // A race says so (plan `improved-ui` M4): the headline, the quick
    // menu and the results panel all wear it.
    if matches!(app.run_origin, RunOrigin::Race(_)) {
        format!("Race · {base}")
    } else {
        base
    }
}

fn draw_results(frame: &mut Frame, app: &App, area: Rect) {
    frame.render_widget(Clear, area);
    let mx = area.width / 10;
    let my = area.height / 7;
    let rect = Rect {
        x: area.x + mx,
        y: area.y + my,
        width: area.width - 2 * mx,
        height: area.height - 2 * my,
    };
    let block = panel(app).title(Line::from(vec![
        Span::styled(" results ", app.theme.value()),
        Span::styled(format!("{} ", trial_heading(app)), app.theme.muted()),
    ]));
    frame.render_widget(&block, rect);
    // The miss panel grows with its wrapped content so the whole list
    // fits; the chart keeps a usable minimum (headline + provenance +
    // personal best [+ why] + chart >= 5 + hint rows reserved).
    let inner = rect.inner(Margin::new(1, 1));
    let why_rows = u16::from(app.why.is_some());
    let miss_rows = miss_height(app, usize::from(inner.width.saturating_sub(4).max(1)));
    let miss_h = miss_rows.clamp(3, inner.height.saturating_sub(8 + why_rows).max(3));
    let mut constraints = vec![
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ];
    if app.why.is_some() {
        constraints.push(Constraint::Length(1));
    }
    constraints.extend([Constraint::Min(5), Constraint::Length(miss_h)]);
    let chunks = Layout::vertical(constraints).split(inner);
    frame.render_widget(result_headline(app), chunks[0]);
    frame.render_widget(text_provenance(app, usize::from(inner.width)), chunks[1]);
    frame.render_widget(personal_best(app).unwrap_or_default(), chunks[2]);
    let base = if let Some(w) = &app.why {
        frame.render_widget(why_line(w, app.pool_mixed(), &app.theme), chunks[3]);
        4
    } else {
        3
    };
    render_speed_chart(frame, app, chunks[base]);
    frame.render_widget(miss_panel(app), chunks[base + 1]);
}

/// The recommender's one-line story for this trial: dominant factor,
/// rank among all scored candidates, and the slice's char range.
fn why_line(w: &crate::app::WhyLine, mixed: bool, th: &Theme) -> Paragraph<'static> {
    let end = w.start + w.len;
    // With both kinds in the pool, say which kind of slice did the
    // ranking — `code · weakness · rank 3/5` ranks within the code slices
    // only.
    let kind = if mixed {
        format!("{} · ", w.kind.label())
    } else {
        String::new()
    };
    Paragraph::new(Line::from(vec![
        Span::styled(" why ", th.accent().add_modifier(Modifier::BOLD)),
        Span::styled(
            format!(
                "{kind}{factor} · rank {rank}/{of} · chars {start}–{end}",
                factor = w.factor,
                rank = w.rank,
                of = w.of,
                start = w.start,
            ),
            th.muted(),
        ),
    ]))
}

/// Personal best on this text from the attempt log (the run just
/// finished is already in it): a green record line when this run set
/// the mark, otherwise the standing best and this run's delta. Blank
/// while the log has never seen this text — no "best 0.0" noise.
fn personal_best(app: &App) -> Option<Paragraph<'static>> {
    let best = app.best_wpm(&app.trial.text_id)?;
    let now = app.session.final_wpm();
    if now >= best {
        return Some(Paragraph::new(Line::from(Span::styled(
            format!(" personal best · {now:.1} wpm"),
            app.theme.ok().add_modifier(Modifier::BOLD),
        ))));
    }
    Some(Paragraph::new(Line::from(vec![
        Span::styled(format!(" best {best:.1} wpm "), app.theme.value()),
        Span::styled(format!("· {:+.1} this run", now - best), app.theme.muted()),
    ])))
}

/// Rows the miss list needs inside a panel of `width` content columns
/// (word-aware wrap, mirroring `Paragraph`'s greedy wrapping) — plus the
/// panel's two border rows.
fn miss_height(app: &App, width: usize) -> u16 {
    let missed = app.session.misspelled_words();
    let text = missed.join(" · ");
    let mut rows = 1_u16;
    let mut col = 0;
    for word in text.split_whitespace() {
        let w = word.chars().count();
        if col > 0 && col + 1 + w > width {
            rows += 1;
            col = w;
        } else {
            col += if col == 0 { w } else { 1 + w };
        }
    }
    rows.saturating_add(2)
}

/// Fit `text` into `width` columns, cutting on a **visible** edge: M1
/// finding 4 — values chopped at the panel border read as content that
/// simply ends, so an overlong value has to arrive with an ellipsis.
fn ellipsize(text: String, width: usize) -> String {
    if text.chars().count() <= width || width < 2 {
        return text;
    }
    let mut cut: String = text.chars().take(width - 1).collect();
    cut.push('…');
    cut
}

/// One dim line naming the text and its origin (corpus metadata):
/// `id · author · license · source`, skipping what the entry lacks. The
/// attribution URL is the longest thing on the results screen, so it is the
/// one that gets the ellipsis treatment.
fn text_provenance(app: &App, width: usize) -> Paragraph<'static> {
    let entry = app
        .corpus
        .entries()
        .iter()
        .find(|e| e.meta.id == app.trial.text_id);
    let mut parts = vec![app.trial.text_id.clone()];
    if let Some(entry) = entry {
        parts.extend(entry.meta.author.iter().cloned());
        parts.extend(entry.meta.license.iter().cloned());
        parts.extend(entry.meta.source.iter().cloned());
    }
    Paragraph::new(Line::from(Span::styled(
        ellipsize(parts.join(" · "), width),
        app.theme.muted(),
    )))
}

/// "done  72.3 wpm · 65.1 raw · 98.2% · 42.1s" — the headline row. A timed
/// run may end with mistakes (the clock is the mode), so whatever is still
/// wrong is named here in mistake ink — the result screen shows what the run
/// left behind (owner ruling, 2026-12-18).
fn result_headline(app: &App) -> Paragraph<'static> {
    let head = if app.session.is_early_finish() {
        "time!"
    } else {
        "done"
    };
    let mut spans = vec![
        Span::styled(
            format!("{head}  "),
            app.theme.ok().add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "{:.1} wpm · {:.1} raw · {:.1}% · {:.1}s",
            app.session.final_wpm(),
            app.session.raw_wpm(),
            app.session.accuracy() * 100.0,
            app.session.elapsed_secs(),
        )),
    ];
    let left = app.session.remaining_mistakes();
    if left > 0 {
        let plural = if left == 1 { "" } else { "s" };
        spans.push(Span::styled(
            format!(" · {left} mistake{plural} unfixed"),
            app.theme.mistake().add_modifier(Modifier::BOLD),
        ));
    }
    Paragraph::new(Line::from(spans))
}

/// The config tab (plan `improved-config`): a sidebar of config **pages**
/// on the left, the focused page's controls on the right, and a help
/// window under them naming the option the page's cursor rests on — the
/// texts/stats reading order. The clock is paused while this tab is up.
fn draw_config(frame: &mut Frame, app: &App, area: Rect) {
    let rects = config_layout(app, area);
    frame.render_widget(config_headline(app), rects.headline);
    frame.render_widget(config_pages_panel(app), rects.pages);
    let inner = (
        usize::from(rects.body.width).saturating_sub(2),
        usize::from(rects.body.height).saturating_sub(2),
    );
    // The panel says what the page *is* (round 3 M10, owner: "should say
    // just what config category it is") — the body's own name, never a
    // mood about the draft under the cursor.
    let note = match app.config_nav.top() {
        ConfigPage::Recommender => " Recommender options ",
        ConfigPage::TextSets => " Text set manager ",
    };
    frame.render_widget(
        Paragraph::new(config_body_lines(app, inner.0, inner.1))
            .block(panel(app).title(Line::from(Span::styled(note, app.theme.muted())))),
        rects.body,
    );
    frame.render_widget(config_help_panel(app), rects.help);
    frame.render_widget(
        strip_line(app, &app.escape_strip(), rects.strip.width),
        rects.strip,
    );
}

/// The set the recommender draws from, in the quick menu's words:
/// `every text` or `` `name` ``. Shared by the headline and the quick
/// menu so the two name the gate the same way.
fn gate_pool(app: &App) -> String {
    if app.sets.is_default() {
        "every text".to_owned()
    } else {
        format!("set `{}`", app.sets.active)
    }
}

/// The Config location line and its detail row: the tab and the focused
/// page, then the facts the page works on — the draft's criteria and the
/// store's gate on the Recommender, the store's size and gate on the Text
/// sets page (owner, 2026-12-20: "the config tab should also include the
/// location top bar as every other tab"). The shape of [`texts_headline`].
fn config_headline(app: &App) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let detail = match app.config_nav.top() {
        // Round 2 M8: the page works on a named profile — the headline
        // says which, and which set it gates; `unsaved` reads for a
        // working state never saved, or edited since its last save.
        ConfigPage::Recommender => format!(
            " profile {} · set {} ",
            app.profile_name.as_deref().unwrap_or("unsaved"),
            app.sets.active,
        ),
        ConfigPage::TextSets => {
            let pool = gate_pool(app);
            let sets = app.set_rows().len();
            let plural = if sets == 1 { "" } else { "s" };
            format!(" {sets} set{plural} · offers {pool} ")
        }
    };
    Paragraph::new(vec![
        Line::from(location_trail(app)),
        Line::from(Span::styled(detail, dim)),
    ])
    .block(panel(app).title(" config "))
}

/// The config tab's regions: the location bar across the top as in the
/// shell tabs, then the page sidebar at the texts/stats column's place,
/// the focused page's body on the right, its help window under the body
/// and the escape strip at the foot (plan `improved-config` M4; the
/// headline the owner asked for on 2026-12-20). Cut once so the renderer
/// and [`config_hit`] agree.
#[derive(Debug, Clone, Copy)]
struct ConfigRects {
    /// The location line and the page's own numbers, across the top.
    headline: Rect,
    /// The clickable page list, left, under the headline.
    pages: Rect,
    /// The focused page's controls, right, sized to its content.
    body: Rect,
    /// The focused option's help, under the body.
    help: Rect,
    /// The clickable escape stack, one line above the footer.
    strip: Rect,
}

/// The page sidebar's width — narrower than the trees of the shell tabs
/// (it lists two pages, not a corpus), wide enough for the longest note.
pub(crate) const PAGE_COLS: u16 = 24;

/// The config tab's geometry. The headline keeps the four rows the
/// shell tabs keep at their top and the strip the one line they keep
/// at their foot — full width, same place everywhere (round 2 M5).
/// Between them the body claims exactly the rows its own lines need at
/// its own width (the filter lists grow with the corpus) and the help
/// window keeps the rest — and at least four rows, so the body is what
/// gives on a short terminal.
fn config_layout(app: &App, area: Rect) -> ConfigRects {
    let [headline, rest, strip] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Min(4),
        Constraint::Length(1),
    ])
    .areas(area);
    let [pages, right] =
        Layout::horizontal([Constraint::Length(PAGE_COLS), Constraint::Min(20)]).areas(rest);
    let inner = usize::from(right.width).saturating_sub(2);
    // The Recommender body is exactly as tall as its gauges or lists; the
    // sets page fills the column instead — its tree is windowed, so it
    // never *needs* more room (plan `improved-config`).
    let want = match app.config_nav.top() {
        ConfigPage::TextSets => u16::MAX,
        ConfigPage::Recommender => config_body_lines(app, inner, 1).len() as u16 + 2,
    };
    let cap = right.height.saturating_sub(5).max(6);
    let [body, help] =
        Layout::vertical([Constraint::Length(want.min(cap)), Constraint::Min(4)]).areas(right);
    ConfigRects {
        headline,
        pages,
        body,
        help,
        strip,
    }
}

/// The page sidebar: one line per page (round 3 M10 — the gap lines are
/// gone, the owner asked for less space between the options), `▸` and
/// bold marking the page whose body fills the right column — the same
/// visual contract as the Stats selector and the texts tree.
fn config_pages_panel(app: &App) -> Paragraph<'static> {
    let th = &app.theme;
    let lines: Vec<Line<'static>> = ConfigPage::PAGES
        .iter()
        .map(|&page| {
            let on = app.config_nav.top() == page;
            let head = if on {
                th.value().add_modifier(Modifier::BOLD)
            } else {
                th.text()
            };
            Line::from(vec![
                Span::styled(if on { "▸" } else { " " }, th.accent()),
                Span::styled(format!(" {}", page.label()), head),
            ])
        })
        .collect();
    Paragraph::new(lines).block(panel(app).title(" pages "))
}

/// The focused option's help window (owner: "a help text window, which
/// will show help for the currently focused configuration option"): the
/// option's name, what it does, the keys that edit it. The lines come
/// from the state itself ([`App::config_help`]).
fn config_help_panel(app: &App) -> Paragraph<'static> {
    let th = &app.theme;
    let lines: Vec<Line<'static>> = app
        .config_help()
        .into_iter()
        .enumerate()
        .map(|(n, line)| {
            let style = if n == 0 { th.value() } else { th.muted() };
            Line::from(Span::styled(line, style))
        })
        .collect();
    Paragraph::new(lines).block(panel(app).title(" help "))
}

/// The focused page's body lines, `width` columns wide — built once by
/// [`config_layout`] (for the body's height) and the renderer, so they
/// agree on every row. The Recommender ignores `width`: its gauge rows and
/// vertical filter lists are fixed art that simply clip in a narrow
/// terminal; only the sets page lays out to it.
fn config_body_lines(app: &App, width: usize, height: usize) -> Vec<Line<'static>> {
    match app.config_nav.top() {
        ConfigPage::TextSets => sets_lines(app, width, height),
        ConfigPage::Recommender => reco_lines(app),
    }
}

/// The sets page's left column: one row per set (the implicit
/// `default` first) with its member count and the `●` gate mark, plus
/// the name echo while an input is open. Each row carries its own
/// visible width so the join can pad it to the column.
fn set_list_rows(app: &App) -> Vec<(Vec<Span<'static>>, usize)> {
    let th = &app.theme;
    let mut left: Vec<(Vec<Span<'static>>, usize)> = Vec::new();
    left.push((vec![Span::styled(" sets", th.muted())], " sets".len()));
    for (i, name) in app.set_rows().iter().enumerate() {
        let on = app.config_nav.col == SetCol::List && i == app.config_nav.set_sel;
        let head = if on {
            th.value().add_modifier(Modifier::BOLD)
        } else {
            th.text()
        };
        let count = if name == typetrainer_core::select::TextSets::DEFAULT {
            "all".to_owned()
        } else {
            app.corpus
                .entries()
                .iter()
                .filter(|e| app.sets.find(name).is_some_and(|s| s.contains(&e.meta.id)))
                .count()
                .to_string()
        };
        let mut used = 1 + 1 + name.len() + 2 + count.len();
        let mut spans = vec![
            Span::styled(if on { "▸" } else { " " }, th.accent()),
            Span::styled(format!(" {name}"), head),
        ];
        if &app.sets.active == name {
            spans.push(Span::styled(" ●", th.ok()));
            used += 2;
        }
        spans.push(Span::styled(format!("  {count}"), th.muted()));
        left.push((spans, used));
    }
    if let Some(naming) = &app.config_nav.naming {
        left.push((vec![Span::raw("")], 0));
        let word = match &naming.old {
            None => "new",
            Some(_) => "rename",
        };
        let shown = format!(" {word}: {}_", naming.buf);
        let used = shown.chars().count();
        left.push((
            vec![
                Span::styled(format!(" {word}: "), th.muted()),
                Span::styled(
                    format!("{}_", naming.buf),
                    th.value().add_modifier(Modifier::BOLD),
                ),
            ],
            used,
        ));
    }
    left
}

/// The Text sets page's body: the **set list** at a fixed width and,
/// beside it, the **corpus tree** of the set under the list cursor —
/// each part marked ▣ whole / ▤ some / ░ none of it in the set, counted
/// `chosen/total` so the reading never leans on colour. The tree window
/// follows its cursor the way the texts tree does; a name being typed
/// echoes under the list.
fn sets_lines(app: &App, width: usize, height: usize) -> Vec<Line<'static>> {
    let th = &app.theme;
    let left_w = (width / 3).clamp(14, 26);
    let tree = app.set_tree();
    let (first, rows) = list_window(
        tree.len(),
        height.saturating_sub(1) as u16,
        app.config_nav.tree_sel,
    );
    let left = set_list_rows(app);
    let mut right: Vec<Line<'static>> = vec![Line::from(Span::styled(
        if app.browsing_default() {
            " corpus — read only"
        } else {
            " corpus"
        },
        th.muted(),
    ))];
    for (k, node) in tree.iter().skip(first).take(rows).enumerate() {
        let at = first + k;
        let on = app.config_nav.col == SetCol::Tree && at == app.config_nav.tree_sel;
        // M5 (owner): the row's colour is its membership — red when the
        // set holds nothing of it, yellow for parts, green for whole
        // ones — through the theme's grade so ANSI terminals get the
        // same three steps.
        let ratio = if node.chosen == 0 {
            0.0
        } else if node.chosen >= node.total {
            1.0
        } else {
            0.5
        };
        let style = Style::new().fg(th.grade(ratio));
        let style = if on {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        };
        let folded = !node.leaf && app.config_nav.collapsed.iter().any(|c| c == &node.path);
        let fold = if node.leaf {
            ' '
        } else if folded {
            '▸'
        } else {
            '▾'
        };
        right.push(Line::from(vec![
            Span::styled(if on { "▸" } else { " " }, th.accent()),
            Span::styled(
                format!(" {} {fold}{} ", "  ".repeat(node.depth), node.mark()),
                style,
            ),
            Span::styled(node.label.clone(), style),
            Span::styled(format!(" {}/{}", node.chosen, node.total), style),
        ]));
    }
    let n = left.len().max(right.len());
    (0..n)
        .map(|i| {
            let mut spans = left.get(i).map_or_else(
                || vec![Span::raw(" ".repeat(left_w))],
                |(spans, used)| {
                    let mut spans = spans.clone();
                    spans.push(Span::raw(" ".repeat(left_w.saturating_sub(*used))));
                    spans
                },
            );
            spans.push(Span::styled(" │", th.faint()));
            if let Some(line) = right.get(i) {
                spans.extend(line.spans.iter().cloned());
            }
            Line::from(spans)
        })
        .collect()
}

/// The help tab: the app's one manual (`?` from config, or `Tab` to it).
fn draw_help(frame: &mut Frame, app: &App, area: Rect) {
    // 56 rows: 54 content lines since the run-keys note joined the
    // manual (plan `improved-ui` review, 2026-12-21), plus the border.
    // Smaller terminals get what fits.
    frame.render_widget(help_panel(app), centered_rect(72, 56, area));
}

/// The Practice tab's `Esc` menu (plan `improved-config` M3): what the
/// run is, which set gates its pool, and the four run keys the Config
/// tab used to own. It pauses the clock like any detour and floats over
/// the typing screen, which stays visible behind it.
fn draw_quick(frame: &mut Frame, app: &App, area: Rect) {
    let rect = centered_rect(56, 8, area);
    frame.render_widget(Clear, rect);
    frame.render_widget(quick_panel(app), rect);
}

fn quick_panel(app: &App) -> Paragraph<'static> {
    let th = &app.theme;
    let row = |label: &str, value: String| {
        Line::from(vec![
            Span::styled(format!(" {label:<5}"), th.muted()),
            Span::styled(value, th.value()),
        ])
    };
    let pool = gate_pool(app);
    // A picked run (plan `improved-ui` M3) answers `b` where the
    // recommender's walk keeps `n`/`p`; a raced one (M4) names the
    // stats list it came from.
    let keys = if matches!(app.run_origin, RunOrigin::Recommender) {
        " n next text · p back · m mode · r restart"
    } else if matches!(app.run_origin, RunOrigin::Race(_)) {
        " b back to the stats · m mode · r restart"
    } else {
        " b back to the text · m mode · r restart"
    };
    Paragraph::new(vec![
        row("text", trial_heading(app)),
        row("pool", pool),
        row("mode", app.mode.label()),
        Line::from(""),
        Line::from(Span::styled(keys, th.muted())),
        Line::from(Span::styled(
            " tab walks tabs · esc or enter types on",
            th.muted(),
        )),
    ])
    .block(panel(app).title(" menu — esc or enter to type on "))
}

/// The `s` dialog (round 2 M8): the typed name, the overwrite question
/// when the name is taken, and the keys. Saving takes the panel exactly
/// as shown — the working profile with its set, sliders and filters.
fn draw_profile_save(frame: &mut Frame, app: &App, area: Rect) {
    let th = &app.theme;
    let (buf, confirm) = match &app.overlay {
        Overlay::ProfileSave { buf, confirm } => (buf.clone(), *confirm),
        _ => return,
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled(" name: ", th.muted()),
            Span::styled(format!("{buf}_"), th.value().add_modifier(Modifier::BOLD)),
        ]),
        Line::from(""),
    ];
    if confirm {
        lines.push(Line::from(Span::styled(
            format!(" `{buf}` is saved already — enter overwrites it"),
            th.warn(),
        )));
    }
    lines.push(Line::from(Span::styled(
        " enter saves set · sliders · filters · esc cancels",
        th.muted(),
    )));
    let height = u16::try_from(lines.len()).unwrap_or(6).saturating_add(2);
    let rect = centered_rect(56, height.min(area.height), area);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(panel(app).title(" save profile ")),
        rect,
    );
}

/// The `l` profile manager (round 2 M8, grown in round 3 M10): every
/// saved profile with the set it gates and a `●` on the working one;
/// `↑`/`↓` choose, `enter` loads, `r` opens the inline rename under the
/// list, `d` deletes at once. The list windows like every other list
/// when the profiles outnumber the panel.
fn draw_profile_load(frame: &mut Frame, app: &App, area: Rect) {
    let th = &app.theme;
    let (sel, rename) = match &app.overlay {
        Overlay::ProfileLoad { sel, rename } => (*sel, rename.clone()),
        _ => return,
    };
    let room = area
        .height
        .saturating_sub(if rename.is_some() { 7 } else { 6 });
    let (first, shown) = list_window(app.profiles.len(), room, sel);
    let mut lines: Vec<Line<'static>> = app.profiles[first..first + shown]
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let on = first + n == sel;
            let name = if on {
                th.value().add_modifier(Modifier::BOLD)
            } else {
                th.text()
            };
            let mut spans = vec![
                Span::styled(if on { "▸" } else { " " }, th.accent()),
                Span::styled(format!(" {}", p.name), name),
                Span::styled(format!(" · set {}", p.set), th.muted()),
            ];
            if app.profile_name.as_deref() == Some(p.name.as_str()) {
                spans.push(Span::styled(" ●", th.ok()));
            }
            Line::from(spans)
        })
        .collect();
    if first + shown < app.profiles.len() {
        lines.push(Line::from(Span::styled(
            format!("   … {} more", app.profiles.len() - first - shown),
            th.faint(),
        )));
    }
    if let Some((_, buf)) = &rename {
        lines.push(Line::from(Span::styled(
            format!(" rename: {buf}_"),
            th.value().add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            " enter accepts the name · esc cancels the rename",
            th.muted(),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            " ↑↓ choose · enter loads · r renames · d deletes",
            th.muted(),
        )));
    }
    let height = u16::try_from(lines.len()).unwrap_or(4).saturating_add(2);
    let rect = centered_rect(56, height.min(area.height), area);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(panel(app).title(" profiles ")),
        rect,
    );
}

/// The range picker `r` opens on a text page (plan `improved-ui` M3):
/// the named nodes as one vertical list — the page sidebar's rows minus
/// the text row — `▸` the start cursor, `▪` the end, the inclusive span
/// between them wearing the accent ink; its foot counts what `enter`
/// would run. A text without a tree offers the whole text as one row.
fn draw_range_pick(frame: &mut Frame, app: &App, area: Rect) {
    let th = &app.theme;
    let Overlay::RangePick { id, start, end } = &app.overlay else {
        return;
    };
    let rows = app.range_pick_rows(id);
    if rows.is_empty() {
        return;
    }
    let last = rows.len() - 1;
    let (start, end) = ((*start).min(last), (*end).min(last));
    let list_h = u16::try_from(rows.len()).unwrap_or(u16::MAX).clamp(5, 14);
    let height = (list_h + 4).min(area.height);
    let rect = centered_rect(58, height, area);
    frame.render_widget(Clear, rect);
    // What the panel's border and the summary line leave for the list.
    let (first, shown) = list_window(
        rows.len(),
        height.saturating_sub(4),
        usize::midpoint(start, end),
    );
    let mut lines: Vec<Line<'static>> = (0..shown)
        .map(|i| first + i)
        .map(|idx| {
            let row = &rows[idx];
            let inside = idx >= start && idx <= end;
            let marker = if idx == start {
                "▸"
            } else if idx == end {
                "▪"
            } else if inside {
                "·"
            } else {
                " "
            };
            Line::from(vec![
                Span::styled(
                    format!(" {marker} "),
                    if idx == start || idx == end {
                        th.accent().add_modifier(Modifier::BOLD)
                    } else {
                        th.faint()
                    },
                ),
                Span::styled(
                    row.label.clone(),
                    if inside { th.value() } else { th.muted() },
                ),
                Span::styled(format!(" · {} w", row.words), th.faint()),
            ])
        })
        .collect();
    let span = &rows[start..=end];
    let words: usize = span.iter().map(|r| r.words).sum();
    let lo = span.iter().map(|r| r.start).min().unwrap_or(0);
    let hi = span.iter().map(|r| r.start + r.len).max().unwrap_or(0);
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!(
            " enter runs {} slice{} · {words} words · {} chars ",
            span.len(),
            if span.len() == 1 { "" } else { "s" },
            hi.saturating_sub(lo)
        ),
        th.muted(),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel(app).title(format!(" pick a range · {} ", app.text_title(id)))),
        rect,
    );
}

fn stats_panel(app: &App) -> Paragraph<'static> {
    let s = &app.session;
    let wpm = if s.is_finished() {
        s.final_wpm()
    } else {
        s.wpm()
    };
    let clock = match app.mode {
        TrialMode::Whole => format!("{:.1}s", s.elapsed_secs()),
        TrialMode::TimeTrial { secs } => {
            format!("{:.1}s left", (f64::from(secs) - s.elapsed_secs()).max(0.0))
        }
    };
    let label = |text: &str| Span::styled(text.to_owned(), app.theme.muted());
    let value = |text: String| Span::styled(text, app.theme.value());
    let stats = Line::from(vec![
        Span::raw(" "),
        label("wpm "),
        value(format!("{wpm:.1}")),
        label("  ·  raw "),
        value(format!("{:.1}", s.raw_wpm())),
        label("  ·  acc "),
        value(format!("{:.1}%", s.accuracy() * 100.0)),
        label("  ·  "),
        value(clock),
    ]);
    Paragraph::new(stats).block(
        panel(app)
            .title(Line::from(vec![
                Span::styled(format!(" {} ", trial_heading(app)), app.theme.value()),
                Span::styled(app.trial.text_id.clone(), app.theme.muted()),
                // Unnamed ranges name themselves by span; a named node
                // already carries its label in the heading (plan
                // `named-slices`).
                Span::styled(
                    if app.trial.start > 0 && app.trial.slice_label.is_none() {
                        let end = app.trial.start + app.trial.text.chars().count();
                        format!(" ·{}–{} ", app.trial.start, end)
                    } else {
                        String::new()
                    },
                    app.theme.accent(),
                ),
            ]))
            .title(
                Line::from(format!(" {} ", app.mode.label()))
                    .style(app.theme.muted())
                    .alignment(Alignment::Right),
            ),
    )
}

/// The run's progress as a bar: the filled part in the gauge ink, the label
/// and the unfilled remainder in the palette's quiet ink. The percentage
/// rides inside the bar so the strip answers "how far" without a second
/// read-out next to it.
fn progress_bar(app: &App) -> Gauge<'static> {
    let ratio = app.session.progress();
    Gauge::default()
        .use_unicode(true)
        .gauge_style(app.theme.gauge_fill())
        .style(app.theme.muted())
        .label(format!("{:.0}%", ratio * 100.0))
        .ratio(ratio)
}

/// Style of one character: the cursor is the bold reversed block on the
/// first untyped character; behind it [`typed_style`] per keystroke outcome,
/// ahead of it the ink for text that is still ahead.
fn char_style(session: &Session, abs: usize, th: &Theme, ghost: Option<usize>) -> Style {
    if abs == session.pos() && !session.is_finished() {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    } else if let Some(g) = ghost {
        race_style(session, abs, g, th)
    } else {
        typed_style(session, abs, th)
    }
}

/// The race's per-char reading (plan `improved-ui` M4), where `g` is
/// the char the recording faces right now (trial-relative): text the
/// recording **reached but the hands have not** (`abs < g`, still
/// pending) wears the ghost yellow — the gap to close; text **typed
/// ahead of the recording** (`abs >= g`, hit) darkens and bolds — the
/// lead. The recorded cursor itself shows as a yellow block at `g`
/// whenever it sits more than three chars from the live one; nearer,
/// it merges with the hands and the block would only be noise. The
/// live cursor outranks all of it.
fn race_style(session: &Session, abs: usize, g: usize, th: &Theme) -> Style {
    if abs == g && session.pos().abs_diff(g) > 3 {
        th.race_cursor()
    } else if session.typed_at(abs) == Some(Typed::Correct) && abs >= g {
        th.race_ahead()
    } else if session.typed_at(abs).is_none() && abs < g {
        th.race_ghost()
    } else {
        typed_style(session, abs, th)
    }
}

/// The mark for a wrong keystroke on whitespace. A wrong letter is coloured
/// and still shows the expected character; a wrong *space* has nothing to
/// show — so it wears [`Theme::wrong_block`]: this glyph on a filled
/// background.
const WRONG_GAP_MARK: &str = "×";

/// The style of one character *behind* the cursor: correct and wrong inks per
/// keystroke outcome, and the block for a mistake on whitespace, which no
/// foreground colour could make visible.
fn typed_style(session: &Session, abs: usize, th: &Theme) -> Style {
    match session.typed_at(abs) {
        Some(Typed::Correct) => th.ok(),
        Some(Typed::Wrong) => {
            if session
                .text()
                .chars()
                .nth(abs)
                .is_some_and(char::is_whitespace)
            {
                th.wrong_block()
            } else {
                th.mistake()
            }
        }
        None => th.faint(),
    }
}

/// Word-wrap the text into styled lines at `width`; also report which
/// wrapped line holds the cursor. A line that overflows breaks after its
/// last space (the tail moves whole to the next line, the space stays at
/// the old line's end); a word longer than the line breaks mid-word.
fn wrapped_lines(
    session: &Session,
    width: usize,
    th: &Theme,
    ghost: Option<usize>,
) -> (Vec<Line<'static>>, usize) {
    let width = width.max(1);
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut cursor_line = 0usize;
    let pos = session.pos();

    for (abs, c) in session.text().chars().enumerate() {
        if abs == pos {
            cursor_line = rows.len() - 1;
        }
        let wrong_gap = c.is_whitespace() && session.typed_at(abs) == Some(Typed::Wrong);
        if c == '\n' {
            // A mistake at a line break marks the end of the line it broke.
            if wrong_gap && rows.last().is_some_and(|row| row.len() < width) {
                rows.last_mut()
                    .expect("one open row")
                    .push(Span::styled(WRONG_GAP_MARK, th.wrong_block()));
            }
            rows.push(Vec::new());
            continue;
        }
        if rows.last().is_some_and(|row| row.len() >= width) {
            // Keep the last whole word when possible.
            let row = rows.last_mut().expect("one open row");
            let split_at = row
                .iter()
                .rposition(|s| s.content.as_ref() == " ")
                .filter(|&i| i + 1 < row.len())
                .map_or(row.len(), |i| i + 1);
            let tail = row.split_off(split_at);
            rows.push(tail);
        }
        // The cursor leads as the reversed block even over a wrong space.
        let span = if wrong_gap && abs != pos {
            Span::styled(WRONG_GAP_MARK, th.wrong_block())
        } else {
            Span::styled(c.to_string(), char_style(session, abs, th, ghost))
        };
        rows.last_mut().expect("one open row").push(span);
    }
    // An empty trailing row (from a final '\n') is noise.
    if rows.len() > 1 && rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    (rows.into_iter().map(Line::from).collect(), cursor_line)
}

fn practice_panel(
    app: &App,
    lines: Vec<Line<'static>>,
    cursor_line: usize,
    area: Rect,
) -> Paragraph<'static> {
    let inner_h = usize::from(area.height.saturating_sub(2)).max(1);
    // A run that does not fit scrolls with the cursor line *centred* in the
    // panel — the way a modern typing view holds the line being typed —
    // instead of pinned to its bottom edge.
    let first = cursor_line
        .saturating_sub(inner_h / 2)
        .min(lines.len().saturating_sub(inner_h));
    let visible: Vec<Line<'static>> = lines.into_iter().skip(first).take(inner_h).collect();
    // A mistake shouts (owner review 2026-12-21): while any typed cell
    // behind the cursor is still wrong, the panel's whole border wears
    // the error hue — it cannot be missed the way a single red glyph
    // could. Correcting the key (or deleting it) drops the border back.
    let block = if app.session.first_mistake().is_some() {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(app.theme.error())
    } else {
        panel(app)
    };
    Paragraph::new(visible).block(block.title(" practice "))
}

/// Draw the run's WPM as a braille chart: 5 s sliding average drawn as an
/// area over the zero baseline, plus a flat yellow average-WPM line.
fn render_speed_chart(frame: &mut Frame, app: &App, area: Rect) {
    let elapsed = app.session.elapsed_secs();
    let step = (elapsed / 200.0).clamp(0.05, 0.25);
    let series = app.session.speed_series(5.0, step);
    let mut t = 0.0;
    let points: Vec<(f64, f64)> = series
        .iter()
        .map(|&v| {
            t += step;
            (t.min(elapsed), v)
        })
        .collect();
    let avg = app.session.final_wpm();
    let x_max = elapsed.max(step);
    let y_max = (series.iter().copied().fold(avg, f64::max) * 1.1).max(10.0);
    let dim = app.theme.muted();
    let avg_line = app.theme.chart_avg();
    // Fixed-width labels: the plot's left edge must not creep sideways
    // while the run's peak grows from two digits to three. (`{:>4.0}` —
    // a float under plain `{:>4}` keeps its decimals and outgrows four.)
    let y_labels = vec![
        Span::raw(format!("{:>4.0}", 0.0)),
        Span::raw(format!("{:>4.0}", y_max / 2.0)),
        Span::raw(format!("{y_max:>4.0}")),
    ];
    // No dataset is named, so ratatui draws no legend (only named datasets
    // get a legend row) — and nothing floats over the plot, M1 finding 5.
    // Everything the chart says about itself rides the title.
    let datasets = vec![
        Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Area)
            .fill_to_y(0.0)
            .style(app.theme.chart_speed())
            .data(&points),
    ];
    let chart = Chart::new(datasets)
        .block(Block::default().title(Line::from(vec![
            Span::raw(" speed "),
            Span::styled(format!("· avg {avg:.0} wpm "), dim),
        ])))
        .x_axis(
            Axis::default()
                .style(dim)
                .bounds([0.0, x_max])
                .labels(vec![Span::raw("0"), Span::raw(format!("{elapsed:.0}s"))]),
        )
        .y_axis(
            Axis::default()
                .style(dim)
                .bounds([0.0, y_max])
                .labels(y_labels.clone()),
        );
    frame.render_widget(chart, area);
    paint_avg_line(frame.buffer_mut(), area, &y_labels, y_max, avg, avg_line);
}

/// Paint the average-WPM line by hand: one row of `⠶` (braille dots
/// 2356 — the two middle sub-rows, so the glyph sits centred in its
/// cell). Drawn over the finished chart at the row its canvas maps
/// `avg` to; the legend box at the graph's top-right is left intact.
fn paint_avg_line(
    buf: &mut Buffer,
    area: Rect,
    y_labels: &[Span],
    y_max: f64,
    avg: f64,
    style: Style,
) {
    // Replicates `Chart`'s internal layout: the block title takes the
    // top row, the x labels and x axis the bottom two, the y labels and
    // y axis `label_w + 1` columns on the left.
    let label_w = y_labels.iter().map(Span::width).max().unwrap_or(0);
    let label_w = u16::try_from(label_w).unwrap_or(u16::MAX);
    let graph_x = area.x.saturating_add(label_w).saturating_add(1);
    let graph_y = area.y.saturating_add(1);
    let graph_w = area.width.saturating_sub(label_w).saturating_sub(1);
    let graph_h = area.height.saturating_sub(3);
    if graph_w == 0 || graph_h == 0 || y_max <= 0.0 {
        return;
    }
    // The canvas transform (`Painter::get_point`): rounded braille rows
    // from the top over `4 · rows` sub-rows; the char row is that ÷ 4.
    let sub = ((y_max - avg) * (f64::from(graph_h) * 4.0 - 1.0) / y_max)
        .round()
        .clamp(0.0, f64::from(graph_h) * 4.0 - 1.0);
    let row = (0..graph_h)
        .filter(|&r| f64::from(r) <= sub / 4.0)
        .count()
        .saturating_sub(1);
    let row = graph_y + u16::try_from(row).unwrap_or(graph_h - 1);
    for x in graph_x..area.x.saturating_add(area.width) {
        buf[(x, row)].set_symbol("⠶").set_style(style);
    }
}

/// "words you missed" panel — every word that took at least one wrong
/// keystroke during the run, even one later fixed with backspace. The
/// full list; `draw_results` sizes the panel to fit it.
fn miss_panel(app: &App) -> Paragraph<'static> {
    let missed = app.session.misspelled_words();
    let content = if missed.is_empty() {
        Line::from(Span::styled(" clean run ", app.theme.ok()))
    } else {
        let text = missed.join(" · ");
        Line::from(Span::styled(text, app.theme.error()))
    };
    Paragraph::new(content)
        .wrap(Wrap { trim: true })
        .block(panel(app).title(" words you missed "))
}

/// The Stats tab (`Tab` to it, or `s` on a Texts row): a location bar over
/// the drill-down — every number and list follows the scope (the deepest tree
/// layer, or the root's language), the top stack layer decides what the
/// body shows: the lists, the run menu, a run's info page or a plain text
/// view.
/// Every number is computed from the stored log as it is drawn
/// ([`App::stats_runs`]), so a finished run shows up here on the next frame
/// with no snapshot to invalidate.
fn draw_stats(frame: &mut Frame, app: &App, area: Rect) {
    let rects = stats_layout(area);
    // The two full-body views (round 4, owner: "the show text page should
    // be a separate page … the old page should not peek through"): while
    // one is on top the stats page is not drawn at all. Round 5 stretched
    // them over the headline too — "the replay and view window should
    // cover the whole empty part of the screen", with only the escape
    // strip (the navbar) left under them, because it is how you leave.
    let view = Rect {
        y: rects.headline.y,
        height: rects.headline.height + rects.body.height,
        ..rects.body
    };
    match app.top_layer() {
        Some(Layer::Replay(replay)) => {
            frame.render_widget(Clear, view);
            draw_run_info(frame, app, replay, view);
        }
        Some(Layer::Viewer {
            text_id,
            text,
            meta,
            slice,
            scroll,
        }) => {
            frame.render_widget(Clear, view);
            draw_viewer(
                frame,
                app,
                text_id,
                text.as_ref(),
                meta.as_ref(),
                *slice,
                app.texts_map,
                *scroll,
                view,
            );
        }
        _ => {
            frame.render_widget(headline_panel(app), rects.headline);
            frame.render_widget(selector_panel(app, rects.languages.height), rects.languages);
            render_year_chart(frame, app, rects.chart);
            frame.render_widget(
                runs_panel(app, rects.runs.height, rects.runs.width),
                rects.runs,
            );
            // The run menu is the one dialog that dims (round 3, owner:
            // "the dialog darkens the rest of the screen"). The popup is
            // drawn after the dim pass and keeps its full brightness, and
            // its border is one shade brighter than the rules elsewhere
            // so it separates from the darkened page (round 4).
            if let Some(Layer::Menu { target, item }) = app.top_layer() {
                let faint = app.theme.faint().fg.unwrap_or(Color::DarkGray);
                dim_region(frame.buffer_mut(), rects.body, faint);
                draw_run_menu(frame, app, rects.right, target, *item);
            }
        }
    }
    frame.render_widget(
        strip_line(app, &app.escape_strip(), rects.strip.width),
        rects.strip,
    );
}

/// Darken everything already drawn inside `area`: each painted cell keeps
/// its glyph but wears the theme's quietest ink, so the page reads as a
/// backdrop under a dialog. Blank cells stay blank — the modal's own
/// `Clear` decides what is paper.
fn dim_region(buf: &mut Buffer, area: Rect, ink: Color) {
    for x in area.left()..area.right() {
        for y in area.top()..area.bottom() {
            if let Some(cell) = buf.cell_mut(ratatui::layout::Position::new(x, y)) {
                let glyph = cell.symbol();
                if !glyph.is_empty() && glyph != " " {
                    cell.set_fg(ink);
                }
            }
        }
    }
}

/// The Texts tab (plan `texts-tab`): the corpus as a directory tree on
/// the left and one text's metadata and preview on the right — where
/// Stats puts its chart and runs. The same location bar above and
/// escape strip below; the tab shares its navigation stack with Stats,
/// so `Esc` walks back along a crosslink.
fn draw_texts(frame: &mut Frame, app: &App, area: Rect) {
    let rects = texts_layout(area);
    frame.render_widget(texts_headline(app), rects.headline);
    frame.render_widget(texts_tree_panel(app, rects.tree.height), rects.tree);
    texts_body(frame, app, &rects);
    frame.render_widget(
        strip_line(app, &app.escape_strip(), rects.strip.width),
        rects.strip,
    );
}

/// The Texts tab's regions: [`stats_layout`]'s geometry — the location
/// line, the 40-column tree beside the body, the escape strip at the
/// foot — but the body is one pane where Stats splits chart over runs.
#[derive(Debug, Clone, Copy)]
struct TextsRects {
    /// The location line and the corpus counts, across the top.
    headline: Rect,
    /// The clickable escape strip, one line above the footer.
    strip: Rect,
    /// The corpus tree, left.
    tree: Rect,
    /// The identity card, right column top — inside `right`.
    meta: Rect,
    /// The preview, right column bottom — inside `right`.
    preview: Rect,
}

/// The tree column beside one body pane, cut in one place so the M3
/// click handler will mean exactly what the renderer drew.
fn texts_layout(area: Rect) -> TextsRects {
    let [headline, rest] =
        Layout::vertical([Constraint::Length(4), Constraint::Min(4)]).areas(area);
    let [body, strip] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(rest);
    let [tree, right] =
        Layout::horizontal([Constraint::Length(TREE_COLS), Constraint::Min(16)]).areas(body);
    let [meta, preview] =
        Layout::vertical([Constraint::Length(META_ROWS), Constraint::Min(4)]).areas(right);
    TextsRects {
        headline,
        strip,
        tree,
        meta,
        preview,
    }
}

/// The tree column's width — the same 40 columns the Stats selector
/// claims, so the pair of tabs line up.
pub(crate) const TREE_COLS: u16 = 40;

/// The identity card's height: two borders and the sidecar's three
/// lines — author, kind, tags.
const META_ROWS: u16 = 5;

/// The preview rectangle for a whole frame's area: the key handler
/// scrolls a focused slice into view at exactly the width and height
/// the renderer will wrap it at.
pub(crate) fn texts_preview_rect(frame: Rect) -> Rect {
    texts_layout(shell_rows(frame)[1]).preview
}

/// The Texts location line and its detail row: the path in the corpus,
/// then the open text's own numbers or the corpus's totals — the shape
/// of [`headline_panel`], with the corpus where Stats shows the runs.
fn texts_headline(app: &App) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let trail = location_trail(app);
    let detail = if let Some((id, _)) = app.texts_page() {
        let rows = app.texts_page_rows(id);
        let words = rows.first().map_or(0, |(_, words)| *words);
        let slices = rows.len().saturating_sub(1);
        let plural = if slices == 1 { "" } else { "s" };
        format!(" {words} words · {slices} slice{plural} ")
    } else {
        let texts = app.corpus.entries().len();
        let categories = app.corpus_categories().len();
        format!(" {texts} texts · {categories} categories ")
    };
    Paragraph::new(vec![
        Line::from(trail),
        Line::from(Span::styled(detail, dim)),
    ])
    .block(panel(app).title(" texts "))
}

/// The corpus tree: the sources, directories and texts of the explorer
/// — or the open page's own list, the text then its slice nodes. The
/// count column reads per kind: texts inside a directory, words for a
/// text or slice. `▸` marks the highlighted row, as in the Stats
/// selector.
fn texts_tree_panel(app: &App, height: u16) -> Paragraph<'static> {
    // Same geometry as the Stats selector: 38 inner columns — mark,
    // space, label, four for the count.
    const LABEL: usize = 32;
    let rows = app.texts_rows();
    let selected = app.texts_selected();
    let th = &app.theme;
    let dim = th.muted();
    let (first, count) = list_window(rows.len(), height.saturating_sub(2), selected);
    let lines: Vec<Line<'static>> = rows[first..first + count]
        .iter()
        .enumerate()
        .map(|(i, (row, n))| {
            let active = first + i == selected;
            let glyph = if active { "▸" } else { " " };
            let base = match row {
                TextsRow::Source(_) => th.value().fg.unwrap_or(Color::Reset),
                TextsRow::Category(category) => th.tint(category),
                TextsRow::Lang(lang) => th.tint(lang),
                TextsRow::Text(id) => th.tint(id),
                TextsRow::Slice(..) => th.table_slice().fg.unwrap_or(Color::Reset),
            };
            let ink = if active {
                Style::from(base).add_modifier(Modifier::BOLD)
            } else {
                Style::from(base)
            };
            let label = match row {
                TextsRow::Source(source) => source_label(source).to_owned(),
                TextsRow::Category(category) => kind_name(category).to_owned(),
                TextsRow::Lang(lang) => short_lang(lang).to_owned(),
                TextsRow::Text(id) => ellipsize(app.text_title(id), LABEL),
                TextsRow::Slice(start, len) => {
                    ellipsize(app.texts_slice_label_at(*start, *len), LABEL)
                }
            };
            Line::from(vec![
                Span::styled(format!("{glyph} {label:<LABEL$}"), ink),
                Span::styled(format!("{n:>4}"), dim),
            ])
        })
        .collect();
    Paragraph::new(lines).block(panel(app).title(" tree "))
}

/// The Texts body pane: the right column previews whatever
/// `App::texts_preview` names — the open page (its wrapped text with
/// the slice map over it, plan `named-slices` M7/M8, and the focused
/// slice marked) or, per the owner's `texts-tab` review, the text the
/// explorer's cursor merely rests on. Only a directory row leaves the
/// column as the way-in note.
fn texts_body(frame: &mut Frame, app: &App, rects: &TextsRects) {
    let th = &app.theme;
    let Some((id, entry, scroll, map)) = app.texts_preview() else {
        // No text under the cursor: the whole right column is the way in.
        let whole = Rect {
            x: rects.meta.x,
            y: rects.meta.y,
            width: rects.meta.width,
            height: rects.meta.height + rects.preview.height,
        };
        let note = Paragraph::new(Line::from(Span::styled(
            " the corpus — alt+↑/↓ walks the tree, enter opens a text ",
            th.muted(),
        )))
        .block(panel(app).title(" preview "));
        frame.render_widget(note, whole);
        return;
    };
    let title = format!(" preview · {} ", app.text_title(&id));
    let Some(found) = app.corpus.find(&id) else {
        let note = Paragraph::new(Line::from(Span::styled(
            " this text is not in the corpus any more, so there is nothing to show ",
            th.warn(),
        )))
        .wrap(Wrap { trim: false })
        .block(panel(app).title(title));
        frame.render_widget(note, rects.preview);
        return;
    };
    // Metadata above the reading pane: the sidecar's identity, then the
    // text itself with the slice map and the focused slice marked.
    frame.render_widget(texts_meta_panel(app, found), rects.meta);
    let slice = app.texts_slice(&id, entry);
    let width = usize::from(rects.preview.width.saturating_sub(2)).max(1);
    let lines = viewer_lines(&found.text, slice, &found.meta.slices, map, width, th);
    let visible = usize::from(rects.preview.height.saturating_sub(2)).max(1);
    let first = usize::from(scroll).min(lines.len().saturating_sub(visible));
    frame.render_widget(
        Paragraph::new(lines)
            .scroll((u16::try_from(first).unwrap_or(0), 0))
            .block(panel(app).title(title)),
        rects.preview,
    );
}

/// The page's identity card: who wrote it and when, what kind of text
/// it is and in what tongue, and what it carries as tags — the fields
/// the sidecar holds, absent ones simply omitted (plan `texts-tab`).
fn texts_meta_panel(app: &App, found: &typetrainer_core::corpus::TextEntry) -> Paragraph<'static> {
    let th = &app.theme;
    let meta = &found.meta;
    let mut who: Vec<String> = Vec::new();
    if let Some(author) = &meta.author {
        who.push(author.clone());
    }
    if let Some(year) = meta.year {
        who.push(year.to_string());
    }
    let who_line = if who.is_empty() {
        "—".to_owned()
    } else {
        who.join(" · ")
    };
    let kind = kind_name(&meta.category).to_owned();
    let lang = lang_name(&meta.language).to_owned();
    let licence = meta.license.clone().unwrap_or_else(|| "—".to_owned());
    let tags = if meta.tags.is_empty() {
        "no tags".to_owned()
    } else {
        meta.tags
            .iter()
            .map(|tag| format!("#{tag}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    Paragraph::new(vec![
        Line::from(Span::styled(format!(" {who_line} "), th.value())),
        Line::from(Span::styled(
            format!(" {kind} · {lang} · {licence} "),
            th.muted(),
        )),
        Line::from(Span::styled(format!(" {tags} "), th.faint())),
    ])
    .block(panel(app).title(" meta "))
}

/// The Texts key language: `Alt` chords steer the tree everywhere;
/// plain arrows scroll whatever preview shows — a page's text or the
/// explorer's selected one (owner, `texts-tab`: "normal arrows will
/// scroll the text preview").
fn texts_hints(app: &App, hint: &mut impl FnMut(&str, &str)) {
    if let Some(Layer::TextsPage { id, .. }) = app.top_layer() {
        hint("↑/↓", "scroll");
        if app
            .corpus
            .find(id)
            .is_some_and(|entry| !entry.meta.slices.is_empty())
        {
            hint("v", app.texts_map.next().label());
        }
        hint("alt-↑/↓", "slices");
        hint("enter", "show slice");
        hint("esc", "close");
    } else {
        hint("alt-↑/↓", "browse");
        hint("enter", "open");
        if let Some((id, ..)) = app.texts_preview() {
            // The selected text previews, so its arrows scroll it and
            // `v` maps its slices (owner's review round 2).
            hint("↑/↓", "scroll");
            if app
                .corpus
                .find(&id)
                .is_some_and(|entry| !entry.meta.slices.is_empty())
            {
                hint("v", app.texts_map.next().label());
            }
        }
        hint("alt-←", "back");
        hint("esc", "leave");
    }
}

/// The Stats tab's regions, computed in one place so a mouse press means
/// exactly the row the renderer drew ([`stats_hit`]).
#[derive(Debug, Clone, Copy)]
struct StatsRects {
    /// The location line and the scope's EWPM, across the top.
    headline: Rect,
    /// Everything a dialog dims: selector, chart, runs — between the
    /// headline and the escape strip.
    body: Rect,
    /// The clickable escape strip, one line above the footer.
    strip: Rect,
    /// The selector column, left: languages at the root, the level below
    /// in the drill-down.
    languages: Rect,
    /// The year chart, top right.
    chart: Rect,
    /// The run list, bottom right.
    runs: Rect,
    /// Chart-over-runs: the column the run menu floats in.
    right: Rect,
}

/// The headline over the body; the body splits into the selector column
/// beside chart-over-runs, and one line at its foot carries the escape
/// stack (round 3) above the footer.
fn stats_layout(area: Rect) -> StatsRects {
    let [headline, rest] =
        Layout::vertical([Constraint::Length(4), Constraint::Min(4)]).areas(area);
    let [body, strip] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(rest);
    let [languages, right] =
        Layout::horizontal([Constraint::Length(40), Constraint::Min(16)]).areas(body);
    let [chart, runs] =
        Layout::vertical([Constraint::Percentage(55), Constraint::Min(3)]).areas(right);
    StatsRects {
        headline,
        body,
        strip,
        languages,
        chart,
        runs,
        right,
    }
}

/// The slice of a list a panel `rows` rows tall shows: `(first, count)`,
/// with the highlight centred the way the practice view centres the cursor.
/// The renderer and the click handler both ask, so a click lands on the row
/// the eye is on.
fn list_window(len: usize, rows: u16, selected: usize) -> (usize, usize) {
    let rows = usize::from(rows);
    if rows == 0 || len == 0 {
        return (0, 0);
    }
    let count = rows.min(len);
    let first = selected
        .min(len - 1)
        .saturating_sub(rows / 2)
        .min(len - count);
    (first, count)
}

/// One row per finished run of the current scope, newest first, under a
/// column heading: when it happened, its language and kind, what text was
/// typed and in what mode, which slice, how fast and how clean. The count
/// rides the border so the list never loses a row to it.
///
/// The fixed columns keep their widths (the constants below, shared by
/// heading and rows); the text column takes everything `width` still has
/// to give, so on a wide terminal a long title shows in full (round 4).
/// The columns are colour-coded with the theme's quiet accents — blue
/// dates, sage tags, rose slices — while mode and accuracy stay grey and
/// the wpm keeps the value ink.
/// Widths of the runs table's measured columns — the heading, the rows
/// and [`metric_spans`] share them.
const WPM: usize = 5;
const ACC: usize = 5;

/// The wpm and acc cells of a runs row: the scope's own metric where it
/// measures the run, a pair of em-dashes where a named slice cannot
/// (plan `named-slices`). `at` maps a value onto the scope's gradient.
fn metric_spans(
    shown: Option<(f64, f64)>,
    th: &Theme,
    at: impl Fn(f64, f64, f64) -> f64,
    wpm_bounds: (f64, f64),
    acc_bounds: (f64, f64),
) -> Vec<Span<'static>> {
    if let Some((wpm, acc)) = shown {
        let (wpm_lo, wpm_hi) = wpm_bounds;
        let (acc_lo, acc_hi) = acc_bounds;
        vec![
            Span::styled(format!("{wpm:>WPM$.1} "), th.grade(at(wpm, wpm_lo, wpm_hi))),
            Span::styled(
                format!("{:>ACC$.1}%", acc * 100.0),
                th.grade(at(acc, acc_lo, acc_hi)),
            ),
        ]
    } else {
        // A run that grazed the slice: listed, but not measurable
        // inside it — an em-dash, not a zero.
        vec![
            Span::styled(format!("{:>WPM$} ", "—"), th.muted()),
            Span::styled(format!("{:>ACC$}", "—"), th.muted()),
        ]
    }
}

fn runs_panel(app: &App, height: u16, width: u16) -> Paragraph<'static> {
    // Column widths, shared by the heading and the rows so they stay in
    // one grid. 70 is what the fixed columns, their separators, the text
    // column's own separator and the two panel borders cost. The slice
    // column is wide enough to read a sibling join's name (plan
    // `named-slices`); longer labels keep their ellipsis.
    const LANG: usize = 4;
    const KIND: usize = 10;
    const MODE: usize = 6;
    const SLICE: usize = 12;
    const OVERHEAD: u16 = 70;
    let th = &app.theme;
    let runs = app.stats_runs();
    if runs.is_empty() {
        return Paragraph::new(Line::from(Span::styled(
            " no attempts recorded yet — finish a run and it lands here",
            th.muted(),
        )))
        .block(panel(app).title(" runs "));
    }
    let text = usize::from(width.saturating_sub(OVERHEAD)).max(8);
    // The heading and the rows share these columns exactly.
    let heading = Line::from(vec![
        Span::raw("  "),
        Span::styled(format!("{:<16} ", "date"), th.faint()),
        Span::styled(format!("{:<LANG$} ", "lang"), th.faint()),
        Span::styled(format!("{:<KIND$} ", "kind"), th.faint()),
        Span::styled(format!("{:<text$} ", "text"), th.faint()),
        Span::styled(format!("{:<MODE$} ", "mode"), th.faint()),
        Span::styled(format!("{:<SLICE$} ", "slice"), th.faint()),
        Span::styled(format!("{:>WPM$} ", "wpm"), th.faint()),
        Span::styled(format!("{:>ACC$}", "acc"), th.faint()),
    ]);
    let (first, count) = list_window(runs.len(), height.saturating_sub(3), app.stats_selected);
    // What each row shows as wpm/acc: the in-slice part on a named slice
    // scope, the stored values everywhere else (plan `named-slices`).
    let shown: Vec<Option<(f64, f64)>> = runs.iter().map(|a| app.run_metrics(a)).collect();
    // The wpm and accuracy gradients span the *whole* scope, not just the
    // rows on screen (owner-confirmed, round 10): scrolling cannot change
    // what green means. A scope whose rows all agree grades everything at
    // the good end instead of dividing by a zero spread. Runs the slice
    // cannot measure stay out of the gradient.
    let spread = |pick: fn((f64, f64)) -> f64| {
        let lo = shown
            .iter()
            .flatten()
            .map(|m| pick(*m))
            .fold(f64::INFINITY, f64::min);
        let hi = shown
            .iter()
            .flatten()
            .map(|m| pick(*m))
            .fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    let (wpm_lo, wpm_hi) = spread(|m| m.0);
    let (acc_lo, acc_hi) = spread(|m| m.1);
    let at = |v: f64, lo: f64, hi: f64| {
        if hi > lo { (v - lo) / (hi - lo) } else { 1.0 }
    };
    let mut lines = vec![heading];
    lines.extend((first..first + count).map(|idx| {
        let attempt = runs[idx];
        let active = idx == app.stats_selected;
        let lang = series::language_of(&attempt.text_id);
        let kind = series::category_of(&attempt.text_id);
        let mut spans = vec![
            // The selected run wears the same `▸` as every
            // other row selector (round 11, owner: "Anywhere
            // you select rows should have the arrow").
            Span::styled(
                format!(
                    "{} {} ",
                    if active { "▸" } else { " " },
                    crate::stamp::stamp(attempt.finished_at)
                ),
                if active { th.accent() } else { th.table_date() },
            ),
            // Round 10 (owner: "Text languages and types should
            // also have their respective color" and "the WPM and
            // accuracy stats in the rows should be colorcoded
            // (green to red gradient)"): each identifier wears
            // its stable tint, the two measured columns ride
            // the scope's gradient — the active row all in bold.
            Span::styled(format!("{:<LANG$} ", short_lang(lang)), th.tint(lang)),
            Span::styled(format!("{:<KIND$} ", short_kind(kind)), th.tint(kind)),
            Span::styled(
                format!(
                    "{:<text$} ",
                    ellipsize(app.text_title(&attempt.text_id), text)
                ),
                th.tint(&attempt.text_id),
            ),
            Span::styled(format!("{:<MODE$} ", attempt.mode), th.muted()),
            // The slice column names the run's range when its text's
            // tree knows it (plan `named-slices`).
            Span::styled(
                format!("{:<SLICE$} ", ellipsize(app.slice_cell(attempt), SLICE)),
                th.table_slice(),
            ),
        ];
        spans.extend(metric_spans(
            shown[idx],
            th,
            at,
            (wpm_lo, wpm_hi),
            (acc_lo, acc_hi),
        ));
        Line::from(spans).style(if active {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        })
    }));
    Paragraph::new(lines).block(
        panel(app).title(" runs ").title(
            Line::from(format!(
                " {} run{} ",
                runs.len(),
                if runs.len() == 1 { "" } else { "s" }
            ))
            .style(th.muted())
            .alignment(Alignment::Right),
        ),
    )
}

/// The run-info page (plan `improved-ui` M2): the practiced slice on the
/// left with the keystrokes unrolled over it, the run's own speed chart
/// top-right and its summary bottom-right, the clock and the rate in the
/// border. A slice longer than the panel scrolls with the cursor; a run
/// whose text left the corpus says which.
fn draw_run_info(frame: &mut Frame, app: &App, replay: &Replay, area: Rect) {
    let th = &app.theme;
    let rate = if replay.speed % 1.0 == 0.0 {
        format!("{:.0}", replay.speed)
    } else {
        format!("{:.1}", replay.speed)
    };
    let title = Line::from(vec![
        Span::raw(" run info · "),
        Span::styled(app.text_title(&replay.text_id), th.muted()),
        // Where the run came from, so the own-page view (round 4) says
        // more than its title once the stats page is gone behind it.
        Span::styled(
            format!(
                " · {} · {} ",
                short_lang(series::language_of(&replay.text_id)),
                series::category_of(&replay.text_id)
            ),
            th.muted(),
        ),
    ]);
    // The clock and the rate ride the panel's **bottom** border: the
    // text column is two fifths of the page (2026-12-21 review), too
    // narrow on a small terminal for the whole line to fit in the title.
    let clockline = Line::from(vec![Span::styled(
        format!(
            " {} / {} · {rate}×{} ",
            crate::stamp::clock(replay.at()),
            crate::stamp::clock(replay.duration()),
            if replay.playing { "" } else { " · paused" }
        ),
        th.muted(),
    )]);
    let Some(text) = &replay.text else {
        let note = Paragraph::new(Line::from(Span::styled(
            format!(
                " this run was typed in {} — that text is not in the corpus any more, \
                 so there is nothing to replay",
                replay.text_id
            ),
            th.warn(),
        )))
        .wrap(Wrap { trim: false });
        frame.render_widget(
            note.block(panel(app).title(title).title_bottom(clockline)),
            area,
        );
        return;
    };
    // Text left, chart and summary right (plan `improved-ui` M2, two
    // fifths to the text since the 2026-12-21 review); a terminal too
    // narrow to hold both keeps the text whole — the side column is
    // what steps aside, every panel guarding its own floor.
    let [text_area, side] =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Min(30)]).areas(area);
    let width = usize::from(text_area.width.saturating_sub(2)).max(1);
    let (lines, cursor_row) = replay_lines(text, &replay.played(), replay.cursor(), width, th);
    let visible = usize::from(text_area.height.saturating_sub(2)).max(1);
    let first = cursor_row.map_or(0, |row| {
        row.saturating_sub(visible / 2)
            .min(lines.len().saturating_sub(visible))
    });
    let body = Paragraph::new(lines)
        .scroll((u16::try_from(first).unwrap_or(0), 0))
        .block(panel(app).title(title).title_bottom(clockline));
    frame.render_widget(body, text_area);
    if side.width < 20 {
        return;
    }
    let [chart_area, summary_area] =
        Layout::vertical([Constraint::Percentage(60), Constraint::Length(7)]).areas(side);
    draw_run_chart(frame, app, replay, chart_area);
    frame.render_widget(summary_panel(app, replay), summary_area);
}

/// The run's speed chart: its recorded keystrokes through the practice
/// chart's 5 s sliding average, drawn **filled** like the end screen's
/// graph (owner review 2026-12-21) — the whole trace stands from the
/// first frame in the one speed colour. The replay's mark recolours the
/// graph's own dots in the column at the clock and nowhere else. A run
/// recorded before keystrokes were kept says so instead of charting
/// nothing.
fn draw_run_chart(frame: &mut Frame, app: &App, replay: &Replay, area: Rect) {
    let th = &app.theme;
    let dur = replay.duration().max(replay.attempt.dur_s);
    let points = run_wpm_series(&replay.attempt.keys, dur);
    if points.is_empty() {
        let note = Paragraph::new(Line::from(Span::styled(
            " this run left no keystrokes — there is no speed to chart",
            th.muted(),
        )))
        .wrap(Wrap { trim: false });
        frame.render_widget(note.block(panel(app).title(" speed ")), area);
        return;
    }
    let x_max = dur.max(0.1);
    let now = replay.at().clamp(0.0, x_max);
    let y_max = (points.iter().map(|&(_, w)| w).fold(0.0, f64::max) * 1.1).max(10.0);
    let dim = th.muted();
    // The end screen's shape (practice chart's own recipe): one filled
    // `Area` over the whole trace, and it stays the one colour all the
    // way. Nothing is drawn over it: the replay's mark is applied to the
    // buffer once the chart stands, so it mirrors the graph exactly — the
    // dots in the clock's column never move, they only change hue (owner
    // hot fix 2026-12-22).
    let ticks = [
        format!("{:>4.0}", 0.0),
        format!("{:>4.0}", y_max / 2.0),
        format!("{y_max:>4.0}"),
    ];
    let datasets = vec![
        Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Area)
            .fill_to_y(0.0)
            .style(th.chart_speed())
            .data(&points),
    ];
    let chart = Chart::new(datasets)
        .block(Block::default().title(Line::from(vec![
            Span::raw(" speed "),
            Span::styled(format!("· net {:.0} wpm ", replay.attempt.wpm), dim),
        ])))
        .x_axis(
            Axis::default()
                .style(dim)
                .bounds([0.0, x_max])
                .labels(vec![Span::raw("0"), Span::raw(format!("{dur:.0}s"))]),
        )
        .y_axis(
            Axis::default().style(dim).bounds([0.0, y_max]).labels(
                ticks
                    .iter()
                    .map(|t| Span::raw(t.clone()))
                    .collect::<Vec<_>>(),
            ),
        );
    frame.render_widget(chart, area);
    mark_the_clock(frame.buffer_mut(), area, &ticks, x_max, now, th);
}

/// The replay's mark: the graph's **own dots** in the braille cell the clock
/// stands in, recoloured and otherwise left alone.
///
/// The mark used to be a second dataset, which painted *new* dots: a canvas
/// layer replaces the symbols of the cells it touches, so the trace itself
/// moved under the cursor. Tinting the finished buffer instead mirrors the
/// graph one for one; since a cell is two dots wide, the whole column at the
/// clock changes at once and holds there for the cell's full width (owner
/// hot fixes 2026-12-21, 2026-12-22).
///
/// Nothing is ever coloured over empty plot: the trace stands above the axis,
/// so the cell at the clock can be bare — the run's very first keystroke, for
/// one — and the mark then waits on the nearest cell the graph did paint.
fn mark_the_clock(
    buf: &mut Buffer,
    area: Rect,
    ticks: &[String],
    x_max: f64,
    now: f64,
    th: &Theme,
) {
    let Some(at) = mark_cell(area, ticks, x_max, now) else {
        return;
    };
    let Some(accent) = th.chart_avg().fg else {
        return;
    };
    // The plot's rows: the x axis and its labels take the last two.
    let rows = area.top()..area.bottom().saturating_sub(2);
    let painted = |x: u16| rows.clone().any(|y| dotted(buf, x, y));
    let end = area.left() + area.width;
    let Some(x) = (at..end)
        .find(|&x| painted(x))
        .or_else(|| (area.left()..=at).rev().find(|&x| painted(x)))
    else {
        return;
    };
    for y in rows {
        if dotted(buf, x, y) {
            buf[(x, y)].set_fg(accent);
        }
    }
}

/// Whether the cell carries one of the graph's dots: a braille pattern with
/// at least one of its eight dots lit.
fn dotted(buf: &Buffer, x: u16, y: u16) -> bool {
    buf[(x, y)]
        .symbol()
        .chars()
        .next()
        .is_some_and(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
}

/// The terminal cell the clock stands in, as its column, or `None` when the
/// plot is too narrow to hold one.
///
/// A `Marker::Braille` graph paints on a grid of **two dots per cell** whose
/// first and last columns sit exactly on the axis bounds, over the plot the
/// axis labels leave of `area`: it starts after the widest y label and the
/// axis itself.
fn mark_cell(area: Rect, ticks: &[String], x_max: f64, now: f64) -> Option<u16> {
    let labels = ticks
        .iter()
        .map(|tick| tick.chars().count())
        .max()?
        .min(area.width as usize / 3);
    let labels = u16::try_from(labels).unwrap_or(u16::MAX);
    let width = area.width.checked_sub(labels + 1)?;
    let last = f64::from(width) * 2.0 - 1.0; // the grid's last dot column
    let dot = (now / x_max * last).clamp(0.0, last);
    let cell = (dot / 2.0).floor() as u16;
    Some(area.left() + labels + 1 + cell.min(width - 1))
}

/// The summary panel (plan `improved-ui` M2): the run told in five
/// numbers — words, chars, time to finish, incorrect keystrokes and
/// accuracy — all read off the stored attempt.
fn summary_panel(app: &App, replay: &Replay) -> Paragraph<'static> {
    let th = &app.theme;
    let row = |label: &str, value: String| {
        Line::from(vec![
            Span::styled(format!("  {label:<10}"), th.muted()),
            Span::styled(value, th.value()),
        ])
    };
    let attempt = &replay.attempt;
    Paragraph::new(vec![
        row("words", replay.words().to_string()),
        row("chars", attempt.len.to_string()),
        row("time", format!("{:.1} s", attempt.dur_s)),
        row("incorrect", replay.incorrect().to_string()),
        row("accuracy", format!("{:.1}%", attempt.acc * 100.0)),
    ])
    .block(panel(app).title(" run "))
}

/// The replayed slice wrapped at `width`, every character wearing what the
/// hands had done to it, whole words kept as in the practice view. Returns
/// the lines and the line the cursor sits on (`None` once the recording has
/// ended), which is what the view scrolls by.
fn replay_lines(
    text: &str,
    played: &[Played],
    cursor: Option<usize>,
    width: usize,
    th: &Theme,
) -> (Vec<Line<'static>>, Option<usize>) {
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut cursor_row = None;
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            if cursor == Some(i) {
                cursor_row = Some(rows.len() - 1);
            }
            rows.push(Vec::new());
            continue;
        }
        if rows.last().is_some_and(|row| row.len() >= width) {
            let row = rows.last_mut().expect("one open row");
            let split_at = row
                .iter()
                .rposition(|s| s.content.as_ref() == " ")
                .filter(|&i| i + 1 < row.len())
                .map_or(row.len(), |i| i + 1);
            let tail = row.split_off(split_at);
            rows.push(tail);
        }
        if cursor == Some(i) {
            cursor_row = Some(rows.len() - 1);
        }
        let state = played.get(i).copied().unwrap_or(Played::Pending);
        let glyph = match state {
            Played::Wrong(typed) if !c.is_whitespace() => typed.to_string(),
            Played::Wrong(_) => WRONG_GAP_MARK.to_owned(),
            _ => c.to_string(),
        };
        let style = if cursor == Some(i) {
            th.text().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else if c.is_whitespace() && matches!(state, Played::Wrong(_)) {
            // A wrong space cannot be coloured ink on empty paper.
            th.wrong_block()
        } else {
            match state {
                Played::Right => th.ok(),
                Played::Wrong(_) => th.mistake(),
                Played::Pending => th.faint(),
            }
        };
        rows.last_mut()
            .expect("one open row")
            .push(Span::styled(glyph, style));
    }
    if rows.len() > 1 && rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    (rows.into_iter().map(Line::from).collect(), cursor_row)
}

/// What a mouse press at terminal coordinates `at` was aimed at on the Stats
/// tab. `area` is the frame the last frame was drawn into, so the geometry is
/// the one on screen; the active layer decides what answers — the escape
/// strip at the bottom always, then menu items, selector rows and run rows.
pub(crate) fn stats_hit(app: &App, area: Rect, at: (u16, u16)) -> Hit {
    if app.screen != Screen::Stats {
        return Hit::Nothing;
    }
    let rects = stats_layout(shell_rows(area)[1]);
    // The escape strip at the foot always answers first — even with a
    // dialog floating, it is how you get out.
    let strip = rects.strip;
    if strip.width > 0
        && at.1 == strip.y
        && usize::from(at.0).wrapping_sub(usize::from(strip.x)) < usize::from(strip.width)
    {
        let items = app.escape_strip();
        let shown = visible_strip(&items, usize::from(strip.width));
        return strip_at(&items, &shown, usize::from(at.0 - strip.x))
            .map_or(Hit::Nothing, Hit::Strip);
    }
    match app.top_layer() {
        Some(Layer::Menu { target, .. }) => {
            let menu = menu_rect(rects.right, target.items().len()).inner(Margin::new(1, 1));
            if menu.width > 0 && menu.contains(ratatui::layout::Position::new(at.0, at.1)) {
                let row = usize::from(at.1 - menu.y);
                if row < target.items().len() {
                    return Hit::MenuItem(row);
                }
            }
            Hit::MenuOutside
        }
        Some(Layer::Replay(_) | Layer::Viewer { .. }) => Hit::Nothing,
        // Foreign (Texts) layers read as the Stats root (plan
        // `texts-tab`): the lists below answer.
        Some(Layer::Text { .. } | Layer::TextsPage { .. } | Layer::Link { .. }) | None => {
            // The panel's top border carries the tabs: a press on its
            // first columns belongs to the tab whose cell it lands on,
            // one anywhere else on the line answers to nothing.
            if at.1 == rects.languages.y {
                let col = usize::from(at.0).wrapping_sub(usize::from(rects.languages.x) + 1);
                return strip_tab_at(col);
            }
            if let Some(row) = row_in(rects.languages, at) {
                // The rows are the list's window, so the hit adds the
                // window's offset the same way the renderer does.
                let (first, count) = list_window(
                    app.selector_rows().len(),
                    rects.languages.height.saturating_sub(2),
                    app.selector_selected(),
                );
                if row < count {
                    return Hit::Selector(first + row);
                }
                return Hit::Nothing;
            }
            if let Some(row) = row_in(rects.runs, at) {
                // The panel's first inner line is the column heading, not a run.
                let Some(row) = row.checked_sub(1) else {
                    return Hit::Nothing;
                };
                let runs = app.stats_runs();
                let (first, count) = list_window(
                    runs.len(),
                    // one less again for the heading line the panel draws.
                    rects.runs.height.saturating_sub(3),
                    app.stats_selected,
                );
                if row < count {
                    return Hit::Run(first + row);
                }
            }
            Hit::Nothing
        }
    }
}

/// Which tab the top-border column `col` (relative to the panel's first
/// inner column, where its title begins) names: the lang cell — a blank
/// plus its seven-letter label —, a three-column ` │ ` separator, and
/// the type label's own seven columns (round 10 tightened the cells to
/// one padding column: "the text and lang tabs should be closer
/// together") — the bare border beyond them answers to nothing.
fn strip_tab_at(col: usize) -> Hit {
    if col < TAB_COLS {
        Hit::Tab(SidebarTab::Lang)
    } else if (TAB_COLS + 3..TAB_COLS + 3 + 7).contains(&col) {
        Hit::Tab(SidebarTab::Type)
    } else {
        Hit::Nothing
    }
}

/// The wheel over the Stats tab at `at` (round 6, owner: "Scrolling past
/// the end should scroll the bar just like the row"): over the sidebar's
/// list rows it moves the sidebar's highlighted row one step — the row's
/// window follows it, centring the highlight like the run list's does.
/// Everywhere else the wheel does what it did before ([`App::on_scroll`]:
/// menu item, viewer lines, run list); a floating menu or viewer covers
/// the sidebar, so there it always falls back.
pub(crate) fn stats_wheel(app: &mut App, area: Rect, at: (u16, u16), up: bool) {
    let over_sidebar = app.screen == Screen::Stats
        && matches!(app.top_layer(), Some(Layer::Text { .. }) | None)
        && row_in(stats_layout(shell_rows(area)[1]).languages, at).is_some();
    if over_sidebar {
        app.move_selector_row(1, !up);
    } else {
        app.on_scroll(up);
    }
}

/// A press on the Texts tab (plan `texts-tab`): the escape strip pops
/// the explorer to the item clicked and a press on the tree opens its
/// row like `Enter` — the same cheap pair the Stats tab answers with,
/// off [`texts_layout`]'s own geometry. Anywhere else answers nothing.
pub(crate) fn texts_hit(app: &App, area: Rect, at: (u16, u16)) -> Hit {
    if app.screen != Screen::Texts {
        return Hit::Nothing;
    }
    let rects = texts_layout(shell_rows(area)[1]);
    let strip = rects.strip;
    if strip.width > 0
        && at.1 == strip.y
        && usize::from(at.0).wrapping_sub(usize::from(strip.x)) < usize::from(strip.width)
    {
        let items = app.escape_strip();
        let shown = visible_strip(&items, usize::from(strip.width));
        return strip_at(&items, &shown, usize::from(at.0 - strip.x))
            .map_or(Hit::Nothing, Hit::Strip);
    }
    if let Some(row) = row_in(rects.tree, at) {
        // The tree's rows are its window, so the hit adds the window's
        // offset the same way the renderer does.
        let (first, count) = list_window(
            app.texts_rows().len(),
            rects.tree.height.saturating_sub(2),
            app.texts_selected(),
        );
        if row < count {
            return Hit::TextsRow(first + row);
        }
    }
    Hit::Nothing
}

/// Route a mouse press to the tab in view (plan `texts-tab`): the two
/// shell tabs each read their own geometry, the config tab answers only
/// from its page sidebar, everything else takes no clicks. The event
/// loop calls this one entry.
pub fn hit(app: &App, area: Rect, at: (u16, u16)) -> Hit {
    // The picker floats over the page it belongs to (plan
    // `improved-ui` M3): clicks never reach the lists behind it.
    if matches!(app.overlay, Overlay::RangePick { .. }) {
        return Hit::Nothing;
    }
    match app.screen {
        Screen::Stats => stats_hit(app, area, at),
        Screen::Texts => texts_hit(app, area, at),
        Screen::Config => config_hit(app, area, at),
        _ => Hit::Nothing,
    }
}

/// What a mouse press on the Config tab was aimed at (plan
/// `improved-config`): a page name or its note in the sidebar opens
/// that page, a strip item pops to that level (M4); anywhere else —
/// body, help window, border — answers nothing.
pub(crate) fn config_hit(app: &App, area: Rect, at: (u16, u16)) -> Hit {
    if app.screen != Screen::Config {
        return Hit::Nothing;
    }
    let rects = config_layout(app, shell_rows(area)[1]);
    let strip = rects.strip;
    if strip.width > 0
        && at.1 == strip.y
        && usize::from(at.0).wrapping_sub(usize::from(strip.x)) < usize::from(strip.width)
    {
        let items = app.escape_strip();
        let shown = visible_strip(&items, usize::from(strip.width));
        return strip_at(&items, &shown, usize::from(at.0 - strip.x))
            .map_or(Hit::Nothing, Hit::Strip);
    }
    if let Some(row) = row_in(rects.pages, at) {
        // The sidebar writes one line per page (round 3 M10) — the row
        // *is* the page.
        if row < ConfigPage::PAGES.len() {
            return Hit::ConfigPage(row);
        }
    }
    Hit::Nothing
}

/// The strip items that fit a bar `width` columns wide, as indices into
/// `items`: when the stack is too long, the front drops off — an IDE
/// keeps the tail — and a leading ellipsis says so.
fn visible_strip(items: &[String], width: usize) -> Vec<usize> {
    let fits = |from: usize| {
        let labels: usize = items[from..].iter().map(|c| c.chars().count()).sum();
        3 + usize::from(from > 0) * 2 + labels + 3 * (items.len() - from - 1) <= width
    };
    let mut from = 0;
    while from + 1 < items.len() && !fits(from) {
        from += 1;
    }
    (from..items.len()).collect()
}

/// Which strip item the column `col` (relative to the strip's left
/// edge) lands on, walking the same widths [`strip_line`] drew;
/// separators and the leading arrow hit nothing.
fn strip_at(items: &[String], shown: &[usize], col: usize) -> Option<usize> {
    let mut pos = 3 + usize::from(shown.first().is_some_and(|&i| i > 0)) * 2;
    for &i in shown {
        let w = items[i].chars().count();
        if (pos..pos + w).contains(&col) {
            return Some(i);
        }
        pos += w + 3;
    }
    None
}

/// The zero-based list row a point lands on inside `area` (its border
/// excluded), `None` when the point is outside the panel.
fn row_in(area: Rect, at: (u16, u16)) -> Option<usize> {
    let inner = area.inner(Margin::new(1, 1));
    if inner.width == 0 || !inner.contains(ratatui::layout::Position::new(at.0, at.1)) {
        return None;
    }
    Some(usize::from(at.1 - inner.y))
}

/// The location line's trail spans: the parts of [`App::location`]
/// joined by ` > ` under a leading ` » `, the deepest part bold — the
/// shape every tab's headline draws.
fn location_trail(app: &App) -> Vec<Span<'static>> {
    let dim = app.theme.muted();
    let parts = app.location();
    let last = parts.len().saturating_sub(1);
    let mut trail = vec![Span::styled(" » ", dim)];
    for (n, part) in parts.iter().enumerate() {
        if n > 0 {
            trail.push(Span::styled(" > ", dim));
        }
        let style = if n == last {
            app.theme.value().add_modifier(Modifier::BOLD)
        } else {
            app.theme.text()
        };
        trail.push(Span::styled(part.clone(), style));
    }
    trail
}

/// The location bar (round 3, owner: the top is the location, the escape
/// stack the bottom): the path in the menu tree in dictionary human
/// names — ` » Statistics > By Type > Poetry > English > The Tyger >
/// Slice 0-11` — and the scope's **EWPM** under it. A plain label; the
/// layers you can pop through are the clickable strip at the bottom
/// ([`strip_line`]).
fn headline_panel(app: &App) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let trail = location_trail(app);
    let runs = app.stats_runs().len();
    let plural = if runs == 1 { "" } else { "s" };
    let speed = match app.stats_ewpm() {
        Some(wpm) => format!("{wpm:.0}"),
        None => "—".to_owned(),
    };
    let window = if runs > DEFAULT_SPAN {
        format!(" · {runs} runs · last {DEFAULT_SPAN}")
    } else {
        format!(" · {runs} run{plural}")
    };
    Paragraph::new(vec![
        Line::from(trail),
        Line::from(vec![
            Span::styled(" EWPM ", dim),
            Span::styled(speed, app.theme.value()),
            Span::styled(window, dim),
        ]),
    ])
    .block(panel(app).title(" stats "))
}

/// The escape strip at the foot of a stacking tab (plan
/// `improved-config` M4): the items of [`App::escape_strip`] — one per
/// `Esc` still pressed, the stack read bottom-up, ` » Books │ English │
/// alice` — separated by pipes, so it reads apart from the arrowed
/// location line above (owner, 2026-12-19: "should not be separate by
/// arrows, but with pipes to differentiate it from the logical navbar").
/// Drawn in quiet ink so it reads as chrome, with the deepest step — the
/// one the next `Esc` takes — in normal ink. Still a button row: the
/// tab's `*_hit` maps a press on this line to [`Hit::Strip`] with the
/// very widths drawn here.
fn strip_line(app: &App, items: &[String], width: u16) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let shown = visible_strip(items, usize::from(width));
    let last = shown.last().copied();
    let mut trail = Vec::new();
    if !shown.is_empty() {
        trail.push(Span::styled(" » ", dim));
    }
    if shown.first().is_some_and(|&i| i > 0) {
        trail.push(Span::styled("… ", dim));
    }
    for (n, &i) in shown.iter().enumerate() {
        if n > 0 {
            trail.push(Span::styled(" │ ", dim));
        }
        let style = if Some(i) == last {
            app.theme.text()
        } else {
            dim
        };
        trail.push(Span::styled(items[i].clone(), style));
    }
    Paragraph::new(Line::from(trail))
}

/// One sidebar tab's hit cell: one blank padding column plus the
/// seven-column label — both tab labels are exactly seven letters, which
/// is what lets [`strip_tab_at`] hardcode this geometry.
const TAB_COLS: usize = 8;

/// The sidebar's tabs, set into the panel's top border (owner, round 7
/// revision: "Just put it inside the top border and highligh the used
/// one with color/bold"; round 9: colour alone marks it; round 10: "The
/// text and lang tabs should be closer together, there is too much empty
/// space now"): ` by lang │ by type`, the active tab the accent colour
/// in bold, the quiet one grey. A `│` separates them on the border line
/// itself — the panel needs no row of its own for the tabs. The border
/// is clickable: [`stats_hit`] resolves a press to a [`Hit::Tab`].
fn tab_strip(app: &App) -> Line<'static> {
    let th = &app.theme;
    let active = app.tab_in_view();
    let mut spans = Vec::new();
    for (i, tab) in [SidebarTab::Lang, SidebarTab::Type].into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" │ ", th.muted()));
        }
        let ink = if tab == active {
            th.accent().add_modifier(Modifier::BOLD)
        } else {
            th.muted()
        };
        // One leading space leads the strip; the separator carries the
        // gap between the two labels, so nothing widens it further.
        let lead = if i == 0 { " " } else { "" };
        spans.push(Span::styled(format!("{lead}{}", tab.label()), ink));
    }
    Line::from(spans)
}

/// The sidebar column: the open tab's rows — the two chains' facets and
/// their texts, or the text and its slices on a text page. `▸` marks the
/// active row (round 10, owner: "The row enteries should get their arrow
/// back, it just looks ugly on column enteries") and it is its colour in
/// bold besides. The label is padded to a fixed width and the
/// run count sits flush with the panel's right edge, so the counts form
/// one right-aligned column. Each row wears the hue of its own
/// identifier (round 10, `Theme::tint`: "Text languages and types should
/// also have their respective color") — `en` and `songs` are the same
/// colour here and in the runs table; slices keep the rose. More rows
/// than the panel can show scroll their window like the run list
/// (round 6, owner: "Scrolling past the end should scroll the bar just
/// like the row") — the window is computed here and re-computed by
/// [`stats_hit`], which slices instead of scrolling a `Paragraph` so the
/// two can never drift. The tabs that switch the list are set into the
/// panel's top border (round 7, [`tab_strip`]); the level title rides
/// its bottom border, where the tabs can never crowd it out.
fn selector_panel(app: &App, height: u16) -> Paragraph<'static> {
    // The 40-column panel has 38 inner columns: one for the mark, one
    // space, this label width, four for the count.
    const LABEL: usize = 32;
    let rows = app.selector_rows();
    let selected = app.selector_selected();
    let th = &app.theme;
    let dim = th.muted();
    // The border costs two rows; what is left shows the list through
    // its window.
    let (first, count) = list_window(rows.len(), height.saturating_sub(2), selected);
    let lines: Vec<Line<'static>> = rows[first..first + count]
        .iter()
        .enumerate()
        .map(|(i, (row, runs))| {
            let active = first + i == selected;
            let glyph = if active { "▸" } else { " " };
            let base = match row {
                SelectorRow::Kind(kind) => th.tint(kind),
                SelectorRow::Lang(lang) => th.tint(lang),
                SelectorRow::Text(id) => th.tint(id),
                SelectorRow::Slice(..) => th.table_slice().fg.unwrap_or(Color::Reset),
                SelectorRow::All => th.value().fg.unwrap_or(Color::Reset),
            };
            let ink = if active {
                Style::from(base).add_modifier(Modifier::BOLD)
            } else {
                Style::from(base)
            };
            let label = match row {
                SelectorRow::Kind(k) => k.clone(),
                SelectorRow::Lang(l) => short_lang(l).to_owned(),
                SelectorRow::Text(id) => ellipsize(app.text_title(id), LABEL),
                SelectorRow::Slice(s, l) => ellipsize(app.slice_label_at(*s, *l), LABEL),
                SelectorRow::All => "all runs".to_owned(),
            };
            Line::from(vec![
                Span::styled(format!("{glyph} {label:<LABEL$}"), ink),
                Span::styled(format!("{runs:>4}"), dim),
            ])
        })
        .collect();
    Paragraph::new(lines).block(
        panel(app)
            .title(tab_strip(app))
            .title_bottom(order_strip(app)),
    )
}

/// The sidebar panel's bottom border (round 14, owner: "The current
/// ordering should be described at the bottom of the left bar (where now
/// the redundant location is)"): the orders `o` / `Shift+O` cycle
/// through — ` runs ▸ name ▸ recent `, the current one bold in the
/// accent and the quiet ones grey, exactly like the tabs on the top
/// border. The location is the strip at the foot's job; this border
/// names only how the rows are ordered.
fn order_strip(app: &App) -> Line<'static> {
    let th = &app.theme;
    let mut spans = Vec::new();
    for (i, order) in Order::CYCLE.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" ▸ ", th.muted()));
        }
        let ink = if order == app.sort {
            th.accent().add_modifier(Modifier::BOLD)
        } else {
            th.muted()
        };
        let lead = if i == 0 { " " } else { "" };
        spans.push(Span::styled(format!("{lead}{}", order.label()), ink));
    }
    Line::from(spans)
}

/// The menu's geometry: a small popup centred in the chart-and-runs
/// column. The renderer and the click handler share it, so a click lands
/// on the item it was drawn over. Since round 10 the menus differ in
/// size — each carries its own actions ([`MenuTarget::items`]).
fn menu_rect(right: Rect, items: usize) -> Rect {
    let w = 26;
    let h = 2 + u16::try_from(items).unwrap_or(2);
    Rect {
        x: right.x + right.width.saturating_sub(w) / 2,
        y: right.y + right.height.saturating_sub(h) / 2,
        width: w.min(right.width),
        height: h.min(right.height),
    }
}

/// The interaction menu (round 2; round 10, owner: "The row interaction
/// menu should have just options - Go to Text and Replay"): one run
/// offers those two, one sidebar row offers *Open*, *View Text* or
/// *View Slice*. It floats above the list it belongs to; `enter` pushes
/// a layer, `esc` is the way back.
fn draw_run_menu(frame: &mut Frame, app: &App, right: Rect, target: &MenuTarget, item: usize) {
    let area = menu_rect(right, target.items().len());
    frame.render_widget(Clear, area);
    let lines: Vec<Line<'static>> = target
        .items()
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let active = i == item;
            // The menu is colour-coded like the table its subject came
            // from (round 5); the chosen line is the colour in bold and
            // wears the row's `▸` — every row selector marks its
            // selection with the arrow (round 11, owner: "Anywhere you
            // select rows should have the arrow").
            let ink = if active {
                app.theme.table_tag().add_modifier(Modifier::BOLD)
            } else {
                app.theme.table_tag()
            };
            let glyph = if active { "▸" } else { " " };
            Line::from(Span::styled(format!(" {glyph} {label}"), ink))
        })
        .collect();
    let title = format!(" {} · enter ", menu_subject(app, target));
    frame.render_widget(
        Paragraph::new(lines).block(
            panel(app)
                .title(title)
                // One shade above the rules: the page behind is dimmed to
                // `faint`, and a `rule` border would sit right in it.
                .border_style(app.theme.muted()),
        ),
        area,
    );
}

/// The menu's subject, named on its border: the run's time for a run,
/// the row's label for a sidebar row.
fn menu_subject(app: &App, target: &MenuTarget) -> String {
    match target {
        MenuTarget::Run { finished_at, .. } => format!("run {}", crate::stamp::stamp(*finished_at)),
        MenuTarget::Selector(SelectorRow::Kind(kind)) => kind.clone(),
        MenuTarget::Selector(SelectorRow::Lang(lang)) => short_lang(lang).to_owned(),
        MenuTarget::Selector(SelectorRow::Text(id)) => app.text_title(id),
        MenuTarget::Selector(SelectorRow::Slice(start, len)) => {
            format!("slice {start}-{}", start + len)
        }
        MenuTarget::Selector(SelectorRow::All) => "all runs".to_owned(),
    }
}

/// The plain text view (owner round 2: "Show text" and "Show slice" just
/// show the text — the slice merely wears highlight ink). `scroll` is the
/// first visible line; the render clamps it to the wrapped text. When the
/// text is still installed its metadata rides a header line inside the
/// panel (round 3: author, year, licence, kind, tags).
#[allow(
    clippy::too_many_arguments,
    reason = "one render call per viewer layer"
)]
fn draw_viewer(
    frame: &mut Frame,
    app: &App,
    text_id: &str,
    text: Option<&String>,
    meta: Option<&typetrainer_core::corpus::Metadata>,
    slice: Option<(usize, usize)>,
    map: SliceMap,
    scroll: u16,
    area: Rect,
) {
    let th = &app.theme;
    let slice_note = slice.map_or_else(String::new, |(s, l)| format!(" · slice {}-{}", s, s + l));
    let title = format!(" text · {}{slice_note} ", app.text_title(text_id));
    let Some(text) = text else {
        let note = Paragraph::new(Line::from(Span::styled(
            format!(
                " this run was typed in {text_id} — that text is not in the corpus any more, \
                 so there is nothing to show",
            ),
            th.warn(),
        )))
        .wrap(Wrap { trim: false });
        frame.render_widget(note.block(panel(app).title(title)), area);
        return;
    };
    let head = meta.map(|meta| metadata_line(meta, th));
    let [head_row, text_area] = Layout::vertical([
        if head.is_some() {
            Constraint::Length(1)
        } else {
            Constraint::Length(0)
        },
        Constraint::Min(1),
    ])
    .areas(area);
    if let Some(head) = head {
        frame.render_widget(head, head_row);
    }
    let width = usize::from(text_area.width.saturating_sub(2)).max(1);
    let tree = meta.map_or(&[][..], |m| m.slices.as_slice());
    let lines = viewer_lines(text, slice, tree, map, width, th);
    let visible = usize::from(text_area.height.saturating_sub(2)).max(1);
    let first = usize::from(scroll).min(lines.len().saturating_sub(visible));
    frame.render_widget(
        Paragraph::new(lines)
            .scroll((u16::try_from(first).unwrap_or(0), 0))
            .block(panel(app).title(title)),
        text_area,
    );
}

/// The viewer's metadata line: the fields the text carries, missing ones
/// simply absent — ` William Blake · 1794 · public-domain · poetry ·
/// #poem #romantic `. The `source` url is left out; it rarely fits.
fn metadata_line(meta: &typetrainer_core::corpus::Metadata, th: &Theme) -> Paragraph<'static> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(author) = &meta.author {
        parts.push(author.clone());
    }
    if let Some(year) = meta.year {
        parts.push(year.to_string());
    }
    if let Some(license) = &meta.license {
        parts.push(license.clone());
    }
    parts.push(meta.category.clone());
    if !meta.tags.is_empty() {
        parts.push(
            meta.tags
                .iter()
                .map(|tag| format!("#{tag}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    Paragraph::new(Line::from(Span::styled(
        format!(" {} ", parts.join(" · ")),
        th.faint(),
    )))
}

/// The text wrapped to `width` with whole words kept as in the practice
/// view; inside the slice the ink is the reading colour, outside it dims,
/// and with no slice everything reads normally.
///
/// The [`SliceMap`] (plan `named-slices` M7/M8) draws the tree over
/// that: `marks()` adds a `── Verse 1 ──…` rule before each node
/// (children indented two columns per level, the viewed node's marker
/// accented); `colours()` dresses each node's text in the recursive
/// family palette (a hue per top-level sibling, each child a lighter
/// or darker variant of its parent's, [`Theme::slice_ink`]) with the
/// viewed slice's chars **bold**. A node
/// starting mid-line breaks the line.
fn viewer_lines(
    text: &str,
    slice: Option<(usize, usize)>,
    tree: &[typetrainer_core::corpus::SliceNode],
    map: SliceMap,
    width: usize,
    th: &Theme,
) -> Vec<Line<'static>> {
    viewer_rows(text, slice, tree, map, width, th)
        .into_iter()
        .map(|row| row.line)
        .collect()
}

/// One rendered line of the reader: the spans, the **char index** the
/// row's text starts at (marker rows start where their node starts),
/// and whether the row is a marker rule rather than text. [`viewer_
/// lines`] is this without the bookkeeping; `viewer_row_of` needs it.
struct ViewRow {
    line: Line<'static>,
    start: usize,
    marker: bool,
}

/// Wrap the text once, tracking what row each new line began at — the
/// single source of truth every reader view draws and scrolls by.
fn viewer_rows(
    text: &str,
    slice: Option<(usize, usize)>,
    tree: &[typetrainer_core::corpus::SliceNode],
    map: SliceMap,
    width: usize,
    th: &Theme,
) -> Vec<ViewRow> {
    let range = slice.map(|(s, l)| s..s + l);
    let marks = if map.marks() {
        marker_rules(tree, 0, slice, width, th)
    } else {
        Vec::new()
    };
    // The palette lookup: the deepest node containing a char wins, so
    // a child repaints its parent's text. Document order (a parent
    // before its children, containment nested) lets one running stack
    // answer it per char.
    let ranges = if map.colours() {
        colour_ranges(tree, &[])
    } else {
        Vec::new()
    };
    let mut open: Vec<&NodeSpan> = Vec::new();
    let mut ri = 0;
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut starts: Vec<usize> = vec![0];
    let mut marker_rows: Vec<usize> = Vec::new();
    let mut mi = 0;
    for (i, c) in text.chars().enumerate() {
        while mi < marks.len() && marks[mi].0 == i {
            let spans = marks[mi].1.spans.clone();
            if rows.len() == 1 && rows[0].is_empty() {
                rows[0] = spans;
                starts[0] = i;
                marker_rows.push(0);
            } else {
                rows.push(spans);
                starts.push(i);
                marker_rows.push(rows.len() - 1);
            }
            rows.push(Vec::new());
            starts.push(i);
            mi += 1;
        }
        while ri < ranges.len() && ranges[ri].start <= i {
            open.push(&ranges[ri]);
            ri += 1;
        }
        while open.last().is_some_and(|span| span.end <= i) {
            open.pop();
        }
        if c == '\n' {
            rows.push(Vec::new());
            starts.push(i + 1);
            continue;
        }
        if rows.last().is_some_and(|row| row.len() >= width) {
            let row = rows.last_mut().expect("one open row");
            let split_at = row
                .iter()
                .rposition(|s| s.content.as_ref() == " ")
                .filter(|&i| i + 1 < row.len())
                .map_or(row.len(), |i| i + 1);
            let tail = row.split_off(split_at);
            rows.push(tail);
            starts.push(i);
        }
        // "Inside" only ever means *inside the viewed slice* — with no
        // slice nothing is inside, so the map applies to the whole
        // plain reader too (`is_none_or` would say the opposite and
        // quietly kill every hue outside a slice view).
        let inside = range.as_ref().is_some_and(|r| r.contains(&i));
        let style = match open.last() {
            // The deepest containing node sits on top of the stack.
            Some(span) => {
                let ink = Style::new().fg(th.slice_ink(&span.path));
                if inside {
                    ink.add_modifier(Modifier::BOLD)
                } else {
                    ink
                }
            }
            None => match range.is_some() {
                false => th.text(),
                true if inside => th.value(),
                true => th.muted(),
            },
        };
        rows.last_mut()
            .expect("one open row")
            .push(Span::styled(c.to_string(), style));
    }
    if rows.len() > 1 && rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
        starts.pop();
    }
    rows.into_iter()
        .enumerate()
        .map(|(idx, spans)| ViewRow {
            line: Line::from(spans),
            start: starts[idx],
            marker: marker_rows.contains(&idx),
        })
        .collect()
}

/// The line a wrapped reader of this exact text/map/width shows for
/// the char at `target`: the last row that started at or before it (a
/// word wrap carries a tail whose row *starts* at the break — the
/// answer can name the row above, one line off, which is honest for a
/// scroll target). Not clamped for visibility: every reader clamps
/// the stored scroll to its own window as it draws.
pub(crate) fn viewer_row_of(
    text: &str,
    slice: Option<(usize, usize)>,
    tree: &[typetrainer_core::corpus::SliceNode],
    map: SliceMap,
    width: usize,
    th: &Theme,
    target: usize,
) -> u16 {
    let rows = viewer_rows(text, slice, tree, map, width, th);
    let at = rows
        .iter()
        .rposition(|row| !row.marker && row.start <= target)
        .or_else(|| rows.iter().rposition(|row| row.start <= target))
        .unwrap_or(0);
    u16::try_from(at).unwrap_or(u16::MAX)
}

/// One node's span with its palette address (plan `named-slices` M8):
/// the `[start, end)` range plus the node's index trail from the root,
/// which the recursive family palette reads — the root's position
/// picks the hue, each child below it splits its parent's.
struct NodeSpan {
    start: usize,
    end: usize,
    path: Vec<usize>,
}

/// Every node's span in document order — parents before children,
/// siblings ascending, the tree's own order.
fn colour_ranges(list: &[typetrainer_core::corpus::SliceNode], path: &[usize]) -> Vec<NodeSpan> {
    let mut out = Vec::new();
    for (sibling, node) in list.iter().enumerate() {
        let mut path = path.to_vec();
        path.push(sibling);
        out.push(NodeSpan {
            start: node.start,
            end: node.start.saturating_add(node.len).max(node.start),
            path: path.clone(),
        });
        out.extend(colour_ranges(&node.subs, &path));
    }
    out
}

/// One marker rule per node, in document order (parents before their
/// children, siblings ascending — the tree's own order): `(start char,
/// line)`. The line reads `──── Verse 1 ────…`, children indented
/// under a `· `, the viewed slice's marker in the accent ink.
fn marker_rules(
    list: &[typetrainer_core::corpus::SliceNode],
    depth: usize,
    view: Option<(usize, usize)>,
    width: usize,
    th: &Theme,
) -> Vec<(usize, Line<'static>)> {
    let mut out = Vec::new();
    for node in list {
        let viewed = view == Some((node.start, node.len));
        let indent = "  ".repeat(depth);
        let glyph = if depth == 0 { "── " } else { "· " };
        let label = format!("{indent}{glyph}{} ", node.name);
        let filler = "─".repeat(width.saturating_sub(label.chars().count()).max(1));
        out.push((
            node.start,
            Line::from(vec![
                Span::styled(label, if viewed { th.accent() } else { th.muted() }),
                Span::styled(filler, th.rule()),
            ]),
        ));
        out.extend(marker_rules(&node.subs, depth + 1, view, width, th));
    }
    out
}

/// One day, in the seconds the attempt log stores (the chart's x unit).
const DAY_SECS: f64 = 86_400.0;

/// The chart panel: the current scope's runs inside the window
/// ([`App::stats_window`] — a year at most, stretched to the data's span
/// while it is young) as `·` dots on a time × speed field, painted
/// cell-by-cell instead of through ratatui's `Chart` (round 10):
///
/// - the caption names what the dots are — the scope, the run count,
///   the window (owner: "on the top of the graph there should be a text
///   that describes what runs are included — for example *English
///   Songs*"); the `dots are runs` legend is gone with it;
/// - the speed axis uses [`series::robust_bounds`], so one fluke run
///   cannot over-expand it; the outliers clamp to the top edge and are
///   still drawn (owner-confirmed);
/// - runs that land in the same cell stack into one dot, brighter the
///   fuller the stack ([`Theme::chart_stack`] — owner: "brightness
///   should be utilized to show stacked dots").
///
/// The y labels keep their fixed width, so the plot's left edge sits in
/// the same column whatever the axis reads; the x axis is just its two
/// edge dates on the row below the plot.
fn render_year_chart(frame: &mut Frame, app: &App, area: Rect) {
    let th = &app.theme;
    let dim = th.muted();
    let (visible, (from, until)) = app.stats_window();
    let secs = until - from;
    let window = if secs >= YEAR_SECS {
        "year".to_owned()
    } else if secs <= DAY_SECS as i64 {
        "day".to_owned()
    } else {
        format!("{}d", secs / DAY_SECS as i64)
    };
    let plural = if visible.len() == 1 { "" } else { "s" };
    let title = Line::from(vec![
        Span::raw(format!(" {} ", app.chart_scope())),
        Span::styled(format!("· {} run{plural} · {window} ", visible.len()), dim),
    ]);
    let [title_row, body, axis_row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(title), title_row);
    if visible.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(" no runs in this window", dim))),
            body,
        );
        return;
    }
    let dots = app.chart_dots(&visible, from, until);
    let values: Vec<f64> = dots.iter().map(|p| p.1).collect();
    let lo_data = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi_data = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // A field of one speed has no IQR to fence: centre the dots with a
    // run's worth of air, rounded out to whole numbers so the three
    // labels still read as an axis and not one speed three times over.
    let (y_lo, y_hi) = if (lo_data - hi_data).abs() < 1e-9 {
        ((lo_data - 0.5).floor().max(0.0), (hi_data + 0.5).ceil())
    } else {
        series::robust_bounds(&values)
    };
    let [labels, cells] =
        Layout::horizontal([Constraint::Length(5), Constraint::Min(1)]).areas(body);
    // Fixed-width labels, so the plot's left edge sits in the same column
    // whatever the axis reads (round 5, owner: "the graph should always
    // show in the same place, not dependant if the WPM is 2 or 3 digit").
    let label = |value: f64, y: u16, frame: &mut Frame| {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(format!("{value:>4.0}"), dim))),
            Rect {
                x: labels.x,
                y,
                width: labels.width,
                height: 1,
            },
        );
    };
    label(y_hi, body.y, frame);
    label(
        f64::midpoint(y_lo, y_hi),
        body.y + body.height.saturating_sub(1) / 2,
        frame,
    );
    label(y_lo, body.y + body.height.saturating_sub(1), frame);
    if cells.width == 0 || cells.height == 0 {
        return;
    }
    // Bucket the runs into cells and count how many stacked in each.
    let cols = usize::from(cells.width);
    let rows = usize::from(cells.height);
    let days = (secs as f64 / DAY_SECS).max(f64::EPSILON);
    let mut stacks = vec![0_usize; cols * rows];
    for (day, wpm) in &dots {
        let col = ((day / days).clamp(0.0, 1.0) * cols as f64) as usize;
        let col = col.min(cols - 1);
        let frac = (wpm - y_lo) / (y_hi - y_lo);
        // Outliers run past the fence; clamping draws them on the top
        // (or bottom) edge instead of losing them (owner-confirmed).
        let row = ((1.0 - frac.clamp(0.0, 1.0)) * (rows - 1) as f64).round() as usize;
        stacks[row * cols + col] += 1;
    }
    let buf = frame.buffer_mut();
    for (i, &count) in stacks.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let (col, row) = (
            u16::try_from(i % cols).unwrap_or(u16::MAX),
            u16::try_from(i / cols).unwrap_or(0),
        );
        buf[ratatui::layout::Position::new(cells.x + col, cells.y + row)]
            .set_symbol("·")
            .set_style(Style::new().fg(th.chart_stack(count)));
    }
    // The edge dates always carry the year; a window of a day or two
    // would repeat the same date twice, so it shows the clock too.
    let (left, right) = if secs <= 2 * DAY_SECS as i64 {
        (crate::stamp::stamp(from), crate::stamp::stamp(until))
    } else {
        (crate::stamp::day(from), crate::stamp::day(until))
    };
    frame.render_widget(
        Paragraph::new(pad_line(
            vec![Span::styled(left, dim)],
            vec![Span::styled(right, dim)],
            usize::from(area.width),
        )),
        axis_row,
    );
}

/// The Recommender page's body, **one panel** (round 2 M8): the set row,
/// the five weighted gauges, and the filters header behind which the two
/// **vertical filter lists** fold (round 3 M10/M11) — one cursor walks
/// the seven rows whether the fold is open or shut, and inside the fold
/// the lists read like the sets page: `↑`/`↓` step the value, `←`/`→`
/// cross and step out. The gauges never exclude a text: a weight only
/// decides how much that criterion pulls the next pick towards its
/// slider, and the length row's target is also what the run is cut to.
/// The lists do exclude: they filter within what the active set admits,
/// and an empty list offers all.
///
/// Each gauge reads as a gauge — `▸ name  ────┼──────   90 words  ▰▰▱▱
/// preference`: the needle marks the target on its slider axis, the blocks
/// are the four relevance segments (`off` empty, `requirement` full). `▸`
/// is the cursor; `enter` selects the row it is on, which underlines it —
/// the help window under the body then names the row's meaning and the
/// keys that edit it. Every value is *also* a word or a number, so the row
/// survives a terminal without the block glyphs, and the `▸` carries focus
/// without relying on colour.
fn reco_lines(app: &App) -> Vec<Line<'static>> {
    let th = &app.theme;
    let d = &app.draft;
    let mut lines = Vec::new();
    // The gate row: the named subset the pool is cut through right now;
    // `←`/`→` cycle every set.
    lines.push(gauge_line(
        RowCursor {
            focused: d.row == Draft::SET,
            selected: false,
        },
        "set",
        None,
        &app.sets.active,
        None,
        th,
    ));
    for (i, (name, dial)) in d.rows.rows().into_iter().enumerate() {
        let (target, value) = match i {
            0 => (
                Some((d.rows.length.target, LENGTH_MIN, LENGTH_MAX)),
                format!("{:.0} words", d.rows.length.target),
            ),
            1 => (
                Some((d.rows.difficulty.target, DIFFICULTY_MIN, DIFFICULTY_MAX)),
                format!("{:.1} ch/word", d.rows.difficulty.target),
            ),
            _ => (None, "measured".to_owned()),
        };
        lines.push(gauge_line(
            RowCursor {
                focused: d.row == i + 1,
                selected: d.edit,
            },
            name,
            target,
            &value,
            Some(dial.weight),
            th,
        ));
    }
    // The filters header (round 3 M10): one row summarising the two
    // filter lists folded behind it — `enter` or `→` opens the fold and
    // steps *into* the lists (round 3 M11), and `▸` sits on the header
    // only while the keyboard is not inside them. Lists only over what
    // the active set offers; the languages list counts only the texts
    // the types let through.
    lines.push(Line::from(vec![
        Span::styled(
            if d.row == Draft::FILTERS && !d.filters_in {
                "▸"
            } else {
                " "
            },
            th.accent(),
        ),
        Span::styled(" filters", th.muted()),
        Span::styled(if d.filters_open { " ▾" } else { " ▸" }, th.faint()),
        Span::styled(format!(" {}", d.filters_summary()), th.value()),
    ]));
    if d.filters_open {
        let chips = app.source_chips();
        lines.extend(filter_list(
            "types",
            &chips.categories,
            &d.sources.categories,
            list_cursor(d, FiltersCol::Types, chips.categories.len()),
            th,
        ));
        lines.extend(filter_list(
            "languages",
            &chips.languages,
            &d.sources.languages,
            list_cursor(d, FiltersCol::Languages, chips.languages.len()),
            th,
        ));
    }
    let (offered, total) = app.draft_pool();
    let count = if offered == 0 {
        th.mistake().add_modifier(Modifier::BOLD)
    } else {
        th.value()
    };
    lines.push(Line::from(vec![
        Span::styled(format!(" {offered} of {total} texts"), count),
        Span::styled("   an empty list offers all", th.muted()),
    ]));
    lines
}

/// The value cursor of one filter list: shown only while the keyboard is
/// inside that list, wrapped onto its length.
fn list_cursor(d: &Draft, col: FiltersCol, len: usize) -> Option<usize> {
    (d.filters_in && d.filters_col == col && len > 0).then(|| d.chip % len)
}

/// One open filter list (round 3 M11): a muted heading, then **one value
/// per line** — `[songs 3]` for a chosen value, plain text for an open
/// one, `▸` on the cursor while the keyboard is in this list, and the
/// entry count on every row. Busiest first is the order [`Corpus`]
/// tallies, so the biggest pools sit at the top — the shape of the sets
/// page's list, stacked rather than flowed.
fn filter_list(
    name: &str,
    values: &[(String, usize)],
    chosen: &[String],
    cursor: Option<usize>,
    th: &Theme,
) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> =
        vec![Line::from(Span::styled(format!(" {name}"), th.muted()))];
    for (i, (value, count)) in values.iter().enumerate() {
        let on = chosen.iter().any(|c| c == value);
        let focused = cursor == Some(i);
        let body = if on { th.ok() } else { th.faint() };
        let body = if focused {
            body.add_modifier(Modifier::BOLD)
        } else {
            body
        };
        lines.push(Line::from(vec![
            Span::styled(if focused { "▸ " } else { "  " }, th.accent()),
            Span::styled(if on { "[" } else { "" }, body),
            Span::styled(value.clone(), body),
            Span::styled(format!(" {count}"), th.muted()),
            Span::styled(if on { "]" } else { "" }, body),
        ]));
    }
    if values.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (nothing in the corpus)",
            th.faint(),
        )));
    }
    lines
}

/// Where the configuration cursor is: the row it marks, and whether `enter`
/// has selected it for editing.
#[derive(Debug, Clone, Copy)]
struct RowCursor {
    focused: bool,
    selected: bool,
}

/// One gauge row: focus marker, name, target needle (or a blank track where
/// the criterion has no target), numeric read-out, relevance segments,
/// relevance word. The focused row is bold, and underlined while selected.
fn gauge_line(
    cursor: RowCursor,
    name: &str,
    target: Option<(f64, f64, f64)>,
    value: &str,
    weight: Option<Weight>,
    th: &Theme,
) -> Line<'static> {
    let mut head = if cursor.focused {
        th.accent().add_modifier(Modifier::BOLD)
    } else {
        th.muted()
    };
    if cursor.focused && cursor.selected {
        head = head.add_modifier(Modifier::UNDERLINED);
    }
    let mut spans = vec![
        Span::styled(if cursor.focused { "▸ " } else { "  " }, head),
        Span::styled(format!("{name:<11}"), head),
    ];
    if let Some((t, min, max)) = target {
        spans.extend(needle(t, min, max, 15, th));
    } else {
        spans.push(Span::styled(" ".repeat(15), th.gauge_track()));
    }
    spans.push(Span::styled(format!(" {value:>11}"), th.value()));
    if let Some(w) = weight {
        // One segment per contributing stop: `off` is empty, `requirement`
        // full — there is no cell on the bar that no word can reach.
        let filled = w.stop();
        spans.push(Span::raw(" "));
        if filled > 0 {
            spans.push(Span::styled("▰".repeat(filled), th.gauge_fill()));
        }
        if filled < Weight::SEGMENTS {
            spans.push(Span::styled(
                "▱".repeat(Weight::SEGMENTS - filled),
                th.gauge_track(),
            ));
        }
        spans.push(Span::styled(format!(" {}", w.label()), head));
    }
    Line::from(spans)
}

/// The target on its slider axis: the track fills in the gauge ink up to the
/// mark, and the mark itself is a glyph (`┼`), so the needle reads as a
/// position even where two inks look the same.
fn needle(target: f64, min: f64, max: f64, width: usize, th: &Theme) -> Vec<Span<'static>> {
    let at = (((target - min) / (max - min)).clamp(0.0, 1.0) * (width - 1) as f64).round() as usize;
    vec![
        Span::styled("─".repeat(at), th.gauge_fill()),
        Span::styled("┼", th.accent().add_modifier(Modifier::BOLD)),
        Span::styled("─".repeat(width - 1 - at), th.gauge_track()),
    ]
}

/// The word bar: a bottom strip echoing the keystrokes the user can still
/// reach — everything typed since the gap keystroke that sealed the previous
/// word ([`Session::current_word`]). Each character carries its own outcome:
/// correct keys stay default-colored, wrong ones are red and stay red until
/// deleted, because under free editing they are *not* refused at the space.
///
/// Purely informative: the bar never bounds what can be edited. Backspacing
/// here walks into the previous word and the strip grows to show it.
fn typed_bar(app: &App, area: Rect) -> Paragraph<'static> {
    let word = app.session.current_word();
    let width = usize::from(area.width).saturating_sub(2).max(1);
    let shown_from = word.len().saturating_sub(width);

    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut cur_wrong: Option<bool> = None;
    for (c, outcome) in word.iter().skip(shown_from) {
        let wrong = *outcome == Typed::Wrong;
        if wrong && c.is_whitespace() {
            // A wrong space has no ink that would show it: same block the
            // practice panel uses, so the slip is visible here too.
            spans.push(Span::styled(WRONG_GAP_MARK, app.theme.wrong_block()));
            cur_wrong = None;
            continue;
        }
        if cur_wrong == Some(wrong)
            && let Some(last) = spans.last_mut()
        {
            last.content.to_mut().push(*c);
            continue;
        }
        let style = if wrong {
            app.theme.mistake()
        } else {
            app.theme.text()
        };
        spans.push(Span::styled(c.to_string(), style));
        cur_wrong = Some(wrong);
    }
    Paragraph::new(Line::from(spans)).block(panel(app).title(" typed · bksp undoes a key "))
}

/// The help panel (`Screen::Help`): the app's only manual. Sections in the
/// tab's own order of reading — how to read the screen, the keys, where texts
/// come from, then which palette the terminal actually got.
fn help_panel(app: &App) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let head = |text: &str| Line::from(Span::styled(format!(" {text}"), app.theme.value()));
    let note = |text: &str| Line::from(Span::styled(format!("  {text}"), dim));
    let mut lines = vec![
        head("reading the screen"),
        note("green correct · red wrong · reversed block = cursor"),
        note("race (stats `r`): yellow where the recording leads, bold green where you do"),
        note("a wrong space shows as a solid block — it is a mistake too"),
        note("free editing: wrong keys stay until you delete them"),
        note("finish: a run ends only when nothing is wrong"),
        Line::from(""),
        head("keys"),
        note("type keystroke · bksp undo · ctrl-d finish (timed runs)"),
        note("tab switch tabs · esc menu · ? help · q quit"),
        note("f recommender · finished: enter next · t its text · s its stats"),
        Line::from(""),
        head("the escape strip"),
        note("the line above the footer lists what esc still unwinds"),
        note("one item per esc left · esc peels the right end first"),
        note("click an item to walk back to that level · deepest = here"),
        note("the top line says where you are · the strip says how out"),
        Line::from(""),
        head("config tab"),
        note("pages down the left · alt-↑↓ or pagedown walks them · alt-← peels"),
        note("esc pops one page · from the first page it applies and types on"),
        note("recommender: ↑↓ cursor · enter selects · then ↑↓ relevance, ←→ slider"),
        note("  arrows step a bar char — shift finer, ctrl wider · esc applies"),
        note("recommender: ←→ on the set row cycles every text set"),
        note("recommender: filters row — enter opens the type & language lists"),
        note("  lists follow the set · ↑↓ pick · ←→ cross · space · a all"),
        note("recommender: s saves the working profile · l manages saved ones"),
        note("  in the list: enter loads · r renames · d deletes"),
        note("sets: n new · r rename · d delete · a gates the pool with the set"),
        note("  → the tree · space selects whole parts · t opens a part on Texts"),
        note("  default is every text together — browsable, never editable"),
        Line::from(""),
        head("stats tab"),
        note("ewpm = mean of your last 100 runs, longer runs count more"),
        note("chart: stacked dots glow brighter · flukes clamp · a year wide"),
        note("runs table: wpm/acc grade red▸green over the scope · ids tinted"),
        note("tabs in the panel's border · click · wheel scrolls"),
        // Round 12 (owner: "The current help should be simplified -
        // just write enter - menu, alt - sidebar"): the keys are the
        // footer's job now — it names only what works.
        note("enter — menu · alt — sidebar"),
        note("runs: w info · r race · t to text · s focus text · S focus slice"),
        note("viewer: v — cycle the slice map · marks · colours · both · off"),
        Line::from(""),
        head("texts tab"),
        note("the corpus as a tree · a selected text previews · enter opens"),
        note("alt — tree · arrows scroll · v slice map · s stats of the row"),
        note("r runs the row — a slice with subslices picks a range first"),
        note("stats' go to text / go to slice land here · esc goes back"),
        Line::from(""),
        head("adding texts"),
        note("n picks a fresh slice; f tunes what it reaches for"),
        note("--texts <dir> / $TYPETRAINER_TEXTS add your own .txt files"),
    ];
    if let Some(path) = persist_path_note(&app.profile) {
        lines.push(Line::from(Span::styled(
            format!(
                "  history: {} attempts · {}{}",
                app.attempts.len(),
                profile_note(&app.profile),
                ellipsize(path, 34)
            ),
            dim,
        )));
    }
    lines.push(Line::from(""));
    lines.push(head("colours"));
    lines.push(Line::from(Span::styled(
        format!(
            "  {} — COLORTERM=truecolor gets the full palette",
            app.theme.depth().label()
        ),
        dim,
    )));
    Paragraph::new(lines).block(panel(app).title(" help — esc or enter to type "))
}

/// Where the attempt store lives, for the help panel (the directory is
/// what users need — the day files inside it are an implementation
/// detail).
fn persist_path_note(profile: &str) -> Option<String> {
    crate::persist::history_dir_for(profile).map(|p| p.display().to_string())
}

/// `profile <name> · ` when the run is not on the default profile (plan
/// `profiles`) — one word makes clear which dataset the numbers and the
/// path belong to. The default profile renders exactly as before.
fn profile_note(profile: &str) -> String {
    if profile == crate::persist::DEFAULT_PROFILE {
        String::new()
    } else {
        format!("profile {profile} · ")
    }
}

/// A `w`x`h` rectangle centered inside `area`.
fn centered_rect(w: u16, h: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(h.min(area.height)),
        Constraint::Fill(1),
    ])
    .split(area);
    let horizontal = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(w.min(area.width)),
        Constraint::Fill(1),
    ])
    .split(vertical[1]);
    horizontal[1]
}

#[cfg(test)]
mod tests;
