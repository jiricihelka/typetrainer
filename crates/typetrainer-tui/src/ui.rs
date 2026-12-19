//! Rendering: one immediate-mode draw per frame, no state kept here.
//!
//! A tab shell — bar on top, footer below, one tab in between: `Practice`
//! (typing), `Config` (the run and its keys), `Stats` (the year of runs
//! behind the headline EWPM) and `Help` (the manual).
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
use typetrainer_core::select::{
    DIFFICULTY_MAX, DIFFICULTY_MIN, LENGTH_MAX, LENGTH_MIN, WINDOW_MAX, WINDOW_MIN, Weight,
};
use typetrainer_core::trial::TrialMode;
use typetrainer_stats::series::{self, DEFAULT_SPAN};

use crate::app::{
    ALL_LANG, App, DraftPanel, Hit, Layer, MENU_ITEMS, Overlay, Played, Replay, Screen,
    SelectorRow, SidebarTab, YEAR_SECS,
};
use crate::ui::short::{short_kind, short_lang};
use crate::ui::theme::Theme;

/// Usable columns inside the 66-wide config panel (`centered_rect(66, ..)`
/// minus its two border columns): a line this long is shown in full.
const PANEL_INNER_WIDTH: usize = 64;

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
        Screen::Stats => draw_stats(frame, app, body),
        Screen::Help => draw_help(frame, app, body),
    }
    frame.render_widget(footer(app, foot), foot);
    frame.render_widget(tab_bar(app, bar), bar);
}

/// The tab strip: the active tab carries a `▸` as well as the accent ink, so it
/// is still the active tab on a terminal that renders every colour the same.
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
        spans.push(Span::styled(
            format!("{}{} ", if active { "▸" } else { " " }, tab.label()),
            style,
        ));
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

/// The configuration overlay's key language: the sources panel names the
/// chip keys, the criteria panel the row cursor and selection — and both
/// name the way onto the other half.
fn reco_hints(app: &App, hint: &mut impl FnMut(&str, &str)) {
    if app.draft.panel == DraftPanel::Sources {
        hint("↑↓←→", "chip");
        hint("space", "toggle");
        hint("a", "all");
        hint("tab", "criteria");
    } else if app.draft.edit {
        hint("enter", "deselect");
        if app.draft.row != 0 && app.draft.row <= 2 {
            hint("↑↓", "relevance");
        }
        match app.draft.row {
            0 | 1 => hint("←→", "words"),
            2 => hint("←→", "ch/word"),
            3..=5 => hint("↑↓", "relevance"),
            _ => {}
        }
        hint("k", "profile");
        hint("tab", "sources");
    } else {
        hint("↑↓", "row");
        hint("enter", "select");
        hint("k", "profile");
        hint("tab", "sources");
    }
    hint("esc", "apply");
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
        Some(Layer::Viewer { .. }) => {
            hint("↑/↓", "scroll");
            hint("pgup/pgdn", "page");
            hint("end", "to the end");
            hint("esc", "back");
        }
        Some(Layer::Menu { .. }) => {
            hint("↑/↓", "choose");
            hint("enter", "open");
            hint("esc", "back to the list");
        }
        Some(Layer::Text { .. }) | None => {
            // The two lists answer the same keys whether a text page is
            // open or a sidebar tab is (round 5).
            hint("esc", "back");
            hint("alt←/→", "tabs");
            hint("alt↑/↓", "rows");
            hint("enter", "menu");
            hint("o", "open row");
            hint("?", "help");
        }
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
    match (app.overlay, app.screen) {
        // The configuration overlay owns the keyboard, so it owns the footer
        // too — the keys that matter are never hidden behind the tab's.
        (Overlay::Reco, _) => reco_hints(app, &mut hint),
        (_, Screen::Practice) if done => {
            hint("enter", "next text");
            hint("s", "stats");
            hint("tab", "tabs");
        }
        (_, Screen::Practice) => {
            hint("esc", "config");
            hint("bksp", "undo a key");
            hint("tab", "tabs");
            if matches!(app.mode, TrialMode::TimeTrial { .. }) {
                hint("ctrl-d", "finish");
            }
        }
        (_, Screen::Config) => {
            hint("esc", "back to typing");
            hint("f", "criteria");
            hint("s", "stats");
            hint("?", "help");
            hint("q", "quit");
        }
        (_, Screen::Stats) => stats_hints(app, &mut hint),
        (_, Screen::Help) => {
            hint("esc", "back to typing");
            hint("s", "stats");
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
    let (lines, cursor_line) = wrapped_lines(&app.session, inner_w, &app.theme);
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
/// shell draws below carries the keys (`enter` on, `s` stats).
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
        Span::styled(format!("{} ", app.trial.title), app.theme.muted()),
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
    // With both kinds in the pool, say which profile did the ranking —
    // `code · weakness · rank 3/5` ranks within the code slices only.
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

/// The config tab: the current run at a glance and the keys that change it. The
/// clock is paused while this tab is up.
fn draw_config(frame: &mut Frame, app: &App, area: Rect) {
    frame.render_widget(config_panel(app), centered_rect(66, 20, area));
    if app.overlay == Overlay::Reco {
        frame.render_widget(Clear, area);
        if app.draft.panel == DraftPanel::Sources {
            // The chip board is as tall as its content — a corpus with more
            // languages grows the panel, never hides a chip.
            let height = sources_lines(app).len() as u16 + 2;
            frame.render_widget(sources_panel(app), centered_rect(66, height, area));
        } else {
            frame.render_widget(reco_panel(app), centered_rect(66, 10, area));
        }
    }
}

/// The help tab: the app's one manual (`?` from config, or `Tab` to it).
fn draw_help(frame: &mut Frame, app: &App, area: Rect) {
    // 36 rows: 34 content lines since the sidebar-tab keys joined the
    // manual (round 5), plus the border. Smaller terminals get what fits.
    frame.render_widget(help_panel(app), centered_rect(72, 36, area));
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
                Span::styled(format!(" {} ", app.trial.title), app.theme.value()),
                Span::styled(app.trial.text_id.clone(), app.theme.muted()),
                // Sliced trials (recommender picks) name their char range.
                Span::styled(
                    if app.trial.start > 0 {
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
fn char_style(session: &Session, abs: usize, th: &Theme) -> Style {
    if abs == session.pos() && !session.is_finished() {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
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
fn wrapped_lines(session: &Session, width: usize, th: &Theme) -> (Vec<Line<'static>>, usize) {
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
            Span::styled(c.to_string(), char_style(session, abs, th))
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
    Paragraph::new(visible).block(panel(app).title(" practice "))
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

/// The config panel: the current run at a glance and the keys that change it.
/// How to *read* the screens lives on the help tab (`?`), not here.
fn config_panel(app: &App) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let bold = app.theme.value();
    let key = |k: &'static str, v: &'static str| {
        Line::from(vec![
            Span::styled(format!("  {k:<7}"), bold),
            Span::styled(v.to_owned(), dim),
        ])
    };
    let clock_note = if app.session.is_paused() {
        " · clock paused here"
    } else {
        ""
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled("  text  ", dim),
            Span::styled(format!("{} ", app.trial.title), bold),
            Span::styled(format!("· {}", app.trial.text_id), dim),
        ]),
        Line::from(vec![
            Span::styled("  mode  ", dim),
            Span::styled(format!("{} ", app.mode.label()), bold),
            Span::styled(
                format!(
                    "· {}-word window · {} texts loaded{}",
                    app.window_words,
                    app.corpus.entries().len(),
                    clock_note
                ),
                dim,
            ),
        ]),
        Line::from(""),
        key("enter", "back to typing"),
        key("n / p", "next / previous text"),
        key("m", "cycle mode: whole / time 30-60-120s"),
        key("r", "restart this run"),
        key("f", "recommendation configuration (saved)"),
        key("tab", "criteria ⇄ sources, inside the f screen"),
        key("s", "stats tab: ewpm, languages, year, runs"),
        key("q", "quit"),
        Line::from(""),
    ];
    // Where the store is and how much it holds (fresh users see 0); a
    // non-default profile names itself on the line (plan `profiles`).
    let store = match persist_path_note(&app.profile) {
        Some(path) => format!(
            "  history: {} attempts · {}{} · --reset-history clears",
            app.attempts.len(),
            profile_note(&app.profile),
            ellipsize(path, 34)
        ),
        None => format!(
            "  history: {} attempts (store disabled)",
            app.attempts.len()
        ),
    };
    lines.push(Line::from(Span::styled(store, dim)));
    // What steers the next pick: the weighted criteria (`f` tunes them) and
    // the live model's size (the keyboard shapes similarity). Two lines, each
    // <= 62 cols so nothing truncates in the 66-wide panel; with most rows on
    // the summary drops its "picks by" prefix rather than lose a criterion.
    let tuned = app.config.summary();
    let driven = if tuned.is_empty() {
        "picks by history alone".to_owned()
    } else if tuned.chars().count() + 11 > PANEL_INNER_WIDTH {
        tuned
    } else {
        format!("picks by {tuned}")
    };
    lines.push(Line::from(Span::styled(format!("  {driven}"), dim)));
    lines.push(Line::from(Span::styled(
        format!(
            "  model {} attempts · keyboard {}",
            app.attempts.len(),
            app.model.profile().name(),
        ),
        dim,
    )));
    if let Some(warning) = &app.warning {
        lines.push(Line::from(Span::styled(
            format!("  {warning}"),
            app.theme.warn(),
        )));
    }
    Paragraph::new(lines).block(panel(app).title(" config — esc or enter to type "))
}

/// The Stats tab (`s`, or `Tab` to it): a breadcrumb location bar over the
/// drill-down — every number and list follows the scope (the deepest tree
/// layer, or the root's language), the top stack layer decides what the
/// body shows: the lists, the run menu, the replay or a plain text view.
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
            draw_replay(frame, app, replay, view);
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
                *scroll,
                view,
            );
        }
        _ => {
            frame.render_widget(headline_panel(app), rects.headline);
            frame.render_widget(selector_panel(app, rects.languages.height), rects.languages);
            // Browser tabs (round 7): the labels ride the row above the
            // panel, then the border under the active tab is notched to
            // the same fill, so the tab reads as part of the pane.
            frame.render_widget(Paragraph::new(tab_strip(app)), rects.tabs);
            let off = u16::try_from(if app.tab_in_view() == SidebarTab::Type {
                TAB_COLS + 1
            } else {
                0
            })
            .unwrap_or(0);
            tab_notch(
                frame,
                Rect {
                    x: rects.tabs.x + off,
                    y: rects.languages.y,
                    width: u16::try_from(TAB_COLS).unwrap_or(0).min(rects.tabs.width),
                    height: 1,
                },
                app.theme.rule_fill(),
            );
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
            if let Some(Layer::Menu {
                finished_at, item, ..
            }) = app.top_layer()
            {
                let faint = app.theme.faint().fg.unwrap_or(Color::DarkGray);
                dim_region(frame.buffer_mut(), rects.body, faint);
                draw_run_menu(frame, app, rects.right, *finished_at, *item);
            }
        }
    }
    frame.render_widget(crumb_strip(app, rects.crumbs.width), rects.crumbs);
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

/// The Stats tab's regions, computed in one place so a mouse press means
/// exactly the row the renderer drew ([`stats_hit`]).
#[derive(Debug, Clone, Copy)]
struct StatsRects {
    /// The location line and the scope's EWPM, across the top.
    headline: Rect,
    /// Everything a dialog dims: selector, chart, runs — between the
    /// headline and the escape strip.
    body: Rect,
    /// The clickable escape stack, one line above the footer.
    crumbs: Rect,
    /// The browser tab row, directly above the selector panel (round 7,
    /// owner: "like browser tabs").
    tabs: Rect,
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
    let [body, crumbs] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(rest);
    let [left, right] =
        Layout::horizontal([Constraint::Length(40), Constraint::Min(16)]).areas(body);
    // The browser tab row rides above the sidebar panel; the right
    // column keeps the full body height (round 7).
    let [tabs, languages] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).areas(left);
    let [chart, runs] =
        Layout::vertical([Constraint::Percentage(55), Constraint::Min(3)]).areas(right);
    StatsRects {
        headline,
        body,
        crumbs,
        tabs,
        languages,
        chart,
        runs,
        right,
    }
}

/// A run's name in the list: the last `id` segment, the part a person
/// recognises (`books/en/night-castle` → `night-castle`).
fn title_of(text_id: &str) -> &str {
    text_id.rsplit('/').next().unwrap_or(text_id)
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
fn runs_panel(app: &App, height: u16, width: u16) -> Paragraph<'static> {
    // Column widths, shared by the heading and the rows so they stay in
    // one grid. 67 is what the fixed columns, their separators, the text
    // column's own separator and the two panel borders cost.
    const LANG: usize = 4;
    const KIND: usize = 8;
    const MODE: usize = 6;
    const SLICE: usize = 9;
    const WPM: usize = 5;
    const ACC: usize = 5;
    const OVERHEAD: u16 = 67;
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
    let mut lines = vec![heading];
    lines.extend(
        runs.iter()
            .skip(first)
            .take(count)
            .enumerate()
            .map(|(row, attempt)| {
                let active = first + row == app.stats_selected;
                let mark = if active { "▸" } else { " " };
                let ink = if active { th.value() } else { th.text() };
                let slice = format!("{}-{}", attempt.start, attempt.start + attempt.len);
                Line::from(vec![
                    Span::styled(
                        format!("{mark} {} ", crate::stamp::stamp(attempt.finished_at)),
                        if active { th.accent() } else { th.table_date() },
                    ),
                    Span::styled(
                        format!(
                            "{:<LANG$} ",
                            short_lang(series::language_of(&attempt.text_id))
                        ),
                        th.table_tag(),
                    ),
                    Span::styled(
                        format!(
                            "{:<KIND$} ",
                            short_kind(series::category_of(&attempt.text_id))
                        ),
                        th.table_tag(),
                    ),
                    Span::styled(
                        format!(
                            "{:<text$} ",
                            ellipsize(title_of(&attempt.text_id).to_owned(), text)
                        ),
                        ink,
                    ),
                    Span::styled(format!("{:<MODE$} ", attempt.mode), th.muted()),
                    Span::styled(format!("{slice:<SLICE$} "), th.table_slice()),
                    Span::styled(format!("{:>WPM$.1} ", attempt.wpm), ink),
                    Span::styled(format!("{:>ACC$.1}%", attempt.acc * 100.0), th.muted()),
                ])
            }),
    );
    Paragraph::new(lines).block(
        panel(app).title(" runs ").title(
            Line::from(format!(" {} runs ", runs.len()))
                .style(th.muted())
                .alignment(Alignment::Right),
        ),
    )
}

/// The replay viewer: the practiced slice with the keystrokes unrolled over
/// it, the clock and the rate in the border. A slice longer than the panel
/// scrolls with the cursor; a run whose text left the corpus says which.
fn draw_replay(frame: &mut Frame, app: &App, replay: &Replay, area: Rect) {
    let th = &app.theme;
    let rate = if replay.speed % 1.0 == 0.0 {
        format!("{:.0}", replay.speed)
    } else {
        format!("{:.1}", replay.speed)
    };
    let title = Line::from(vec![
        Span::raw(" replay · "),
        Span::styled(title_of(&replay.text_id).to_owned(), th.muted()),
        // Where the run came from, so the own-page view (round 4) says
        // more than its title once the stats page is gone behind it.
        Span::styled(
            format!(
                " · {} · {} · {} / {} · {rate}×{} ",
                short_lang(series::language_of(&replay.text_id)),
                short_kind(series::category_of(&replay.text_id)),
                crate::stamp::clock(replay.at()),
                crate::stamp::clock(replay.duration()),
                if replay.playing { "" } else { " · paused" }
            ),
            th.muted(),
        ),
    ]);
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
        frame.render_widget(note.block(panel(app).title(title)), area);
        return;
    };
    let width = usize::from(area.width.saturating_sub(2)).max(1);
    let (lines, cursor_row) = replay_lines(text, &replay.played(), replay.cursor(), width, th);
    let visible = usize::from(area.height.saturating_sub(2)).max(1);
    let first = cursor_row.map_or(0, |row| {
        row.saturating_sub(visible / 2)
            .min(lines.len().saturating_sub(visible))
    });
    let body = Paragraph::new(lines)
        .scroll((u16::try_from(first).unwrap_or(0), 0))
        .block(panel(app).title(title));
    frame.render_widget(body, area);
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
    let strip = rects.crumbs;
    if strip.width > 0
        && at.1 == strip.y
        && usize::from(at.0).wrapping_sub(usize::from(strip.x)) < usize::from(strip.width)
    {
        let shown = visible_crumbs(app, usize::from(strip.width));
        return crumb_at(app, &shown, usize::from(at.0 - strip.x)).map_or(Hit::Nothing, Hit::Crumb);
    }
    match app.top_layer() {
        Some(Layer::Menu { .. }) => {
            let menu = menu_rect(rects.right).inner(Margin::new(1, 1));
            if menu.width > 0 && menu.contains(ratatui::layout::Position::new(at.0, at.1)) {
                let row = usize::from(at.1 - menu.y);
                if row < MENU_ITEMS.len() {
                    return Hit::MenuItem(row);
                }
            }
            Hit::MenuOutside
        }
        Some(Layer::Replay(_) | Layer::Viewer { .. }) => Hit::Nothing,
        Some(Layer::Text { .. }) | None => {
            // The browser tab row above the panel answers first: its
            // press belongs to the tab whose cell it lands on.
            if at.1 == rects.tabs.y && (rects.tabs.x..rects.tabs.right()).contains(&at.0) {
                return strip_tab_at(usize::from(at.0 - rects.tabs.x));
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

/// Which tab the tab-row column `col` (relative to the row's left edge,
/// flush with the panel's outer border) names: a nine-column cell, one
/// column of gap, the second cell — the empty tail of the row answers
/// to nothing.
fn strip_tab_at(col: usize) -> Hit {
    if col < TAB_COLS {
        Hit::Tab(SidebarTab::Lang)
    } else if (TAB_COLS + 1..2 * TAB_COLS + 1).contains(&col) {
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

/// The crumbs that fit a bar `width` columns wide, as indices into
/// `App::crumbs`: when the path is too long, the front drops off — an IDE
/// keeps the tail — and a leading ellipsis says so.
fn visible_crumbs(app: &App, width: usize) -> Vec<usize> {
    let crumbs = app.crumbs();
    let fits = |from: usize| {
        let labels: usize = crumbs[from..].iter().map(|c| c.chars().count()).sum();
        3 + usize::from(from > 0) * 2 + labels + 3 * (crumbs.len() - from - 1) <= width
    };
    let mut from = 0;
    while from + 1 < crumbs.len() && !fits(from) {
        from += 1;
    }
    (from..crumbs.len()).collect()
}

/// Which crumb the column `col` (relative to the strip's left edge) lands
/// on, walking the same widths [`crumb_strip`] drew; separators and the
/// leading arrow hit nothing.
fn crumb_at(app: &App, shown: &[usize], col: usize) -> Option<usize> {
    let all = app.crumbs();
    let mut pos = 3 + usize::from(shown.first().is_some_and(|&i| i > 0)) * 2;
    for &i in shown {
        let w = all[i].chars().count();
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

/// The location bar (round 3, owner: the top is the location, the escape
/// stack the bottom): the path in the menu tree —
/// ` » stats > texts > books > en > alice > slice 0-11` — and the scope's
/// **EWPM** under it. A plain label; the layers you can pop through are
/// the clickable strip at the bottom ([`crumb_strip`]).
fn headline_panel(app: &App) -> Paragraph<'static> {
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
    let runs = app.stats_runs().len();
    let speed = match app.stats_ewpm() {
        Some(wpm) => format!("{wpm:.0}"),
        None => "—".to_owned(),
    };
    let window = if runs > DEFAULT_SPAN {
        format!(" · {runs} runs · last {DEFAULT_SPAN}")
    } else {
        format!(" · {runs} runs")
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

/// The escape stack at the foot of the Stats tab (round 3): the stack of
/// layers `Esc` pops through — ` » All runs > Texts > books > en > alice`
/// — drawn in quiet ink so it reads as chrome, with the deepest stop in
/// normal ink. Still a button row: [`stats_hit`] maps a press on this
/// line to [`Hit::Crumb`] with the very widths drawn here.
fn crumb_strip(app: &App, width: u16) -> Paragraph<'static> {
    let dim = app.theme.muted();
    let shown = visible_crumbs(app, usize::from(width));
    let all = app.crumbs();
    let last = shown.last().copied();
    let mut trail = vec![Span::styled(" » ", dim)];
    if shown.first().is_some_and(|&i| i > 0) {
        trail.push(Span::styled("… ", dim));
    }
    for (n, &i) in shown.iter().enumerate() {
        if n > 0 {
            trail.push(Span::styled(" > ", dim));
        }
        let style = if Some(i) == last {
            app.theme.text()
        } else {
            dim
        };
        trail.push(Span::styled(all[i].clone(), style));
    }
    Paragraph::new(Line::from(trail))
}

/// One browser tab's hit cell: two mark columns plus the seven-column
/// label — both tab labels are exactly seven letters, which is what
/// lets [`strip_tab_at`] hardcode this geometry.
const TAB_COLS: usize = 9;

/// The browser tab row above the sidebar panel (round 7, owner: "the by
/// language and by text tabs should be in the middle border of the
/// window - like browser tabs"): the labels sit on their own line flush
/// with the frame's edge, the active one bold ink over the rule's grey
/// — the same fill as the notch in the border under it ([`tab_notch`]),
/// so tab and pane read as one piece. Inactive tabs stay quiet, and the
/// `▸` mark keeps the active one distinguishable in a monochrome
/// terminal. The row is clickable: [`stats_hit`] resolves a press to a
/// [`Hit::Tab`].
fn tab_strip(app: &App) -> Line<'static> {
    let th = &app.theme;
    let active = app.tab_in_view();
    let mut spans = Vec::new();
    for (i, tab) in [SidebarTab::Lang, SidebarTab::Type].into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
        }
        let mark = if tab == active { "▸ " } else { "  " };
        let ink = if tab == active {
            th.text().patch(th.rule_fill()).add_modifier(Modifier::BOLD)
        } else {
            th.muted()
        };
        spans.push(Span::styled(format!("{mark}{}", tab.label()), ink));
    }
    Line::from(spans)
}

/// Paint the browser's notch: the panel's border cells under the active
/// tab become plain fill, so the tab above joins the pane below it the
/// way an opened browser tab dissolves into the page's frame.
fn tab_notch(frame: &mut Frame, at: Rect, fill: Style) {
    for x in at.left()..at.right() {
        for y in at.top()..at.bottom() {
            if let Some(cell) = frame
                .buffer_mut()
                .cell_mut(ratatui::layout::Position::new(x, y))
            {
                cell.set_symbol(" ");
                cell.set_style(fill);
            }
        }
    }
}

/// The sidebar column: the open tab's rows — languages on the Lang tab,
/// kinds, languages or texts on by type (however deep its chain has
/// stepped), or the text and its slices on a text page. `▸` marks the
/// active row, the same mark the tab bar uses, so the choice survives a
/// monochrome terminal. The label is padded to a fixed width and the
/// run count sits flush with the panel's right edge, so the counts form
/// one right-aligned column. Rows wear the runs table's hues (round 5,
/// owner: "all active menues should be color coded the same way the
/// table of runs is"): kinds and languages the tag sage, slices the
/// slice rose, `all` the accent, texts the plain ink. More rows than
/// the panel can show scroll their window like the run list (round 6,
/// owner: "Scrolling past the end should scroll the bar just like the
/// row") — the window is computed here and re-computed by [`stats_hit`],
/// which slices instead of scrolling a `Paragraph` so the two can never
/// drift. The browser tabs that switch the list ride the row *above*
/// the panel (round 7, [`tab_strip`]); the panel's title names the
/// level and hugs the border's right end so the notch never clips it.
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
                SelectorRow::All => th.accent(),
                SelectorRow::Kind(_) | SelectorRow::Lang(_) => th.table_tag(),
                SelectorRow::Text(_) => th.text(),
                SelectorRow::Slice(..) => th.table_slice(),
            };
            let ink = if active {
                base.add_modifier(Modifier::BOLD)
            } else {
                base
            };
            let label = match row {
                // The `all` row is the scope itself, so it wears
                // the scope's name: `all`, the kind, the language.
                SelectorRow::All => match app.sidebar_tab {
                    SidebarTab::Lang => ALL_LANG.to_owned(),
                    SidebarTab::Type => app.all_label(),
                },
                SelectorRow::Kind(k) => short_kind(k).to_owned(),
                SelectorRow::Lang(l) => short_lang(l).to_owned(),
                SelectorRow::Text(id) => ellipsize(title_of(id).to_owned(), LABEL),
                SelectorRow::Slice(s, l) => ellipsize(format!("{s}-{}", s + l), LABEL),
            };
            Line::from(vec![
                Span::styled(format!("{glyph} {label:<LABEL$}"), ink),
                Span::styled(format!("{runs:>4}"), dim),
            ])
        })
        .collect();
    Paragraph::new(lines)
        .block(panel(app).title(Line::from(selector_title(app)).alignment(Alignment::Right)))
}

/// The sidebar panel's title: where in the list you are — the Lang tab
/// lists languages, by type names its chain (`types`, then the kind's
/// languages, then the pair's texts), a page names its text.
fn selector_title(app: &App) -> String {
    match app.stats_page() {
        Some((id, _)) => format!(" {} · entries ", title_of(id)),
        None => match app.sidebar_tab {
            SidebarTab::Lang => " languages ".to_owned(),
            SidebarTab::Type => match (
                app.stats_type.kind.as_deref(),
                app.stats_type.lang.as_deref(),
            ) {
                (None, _) => " types ".to_owned(),
                (Some(kind), None) => format!(" {} · languages ", short_kind(kind)),
                (Some(kind), Some(lang)) => {
                    format!(" {}·{} · texts ", short_kind(kind), short_lang(lang))
                }
            },
        },
    }
}

/// The run menu's geometry: a small popup centred in the chart-and-runs
/// column. The renderer and the click handler share it, so a click lands
/// on the item it was drawn over.
fn menu_rect(right: Rect) -> Rect {
    let w = 26;
    let h = 2 + u16::try_from(MENU_ITEMS.len()).unwrap_or(5);
    Rect {
        x: right.x + right.width.saturating_sub(w) / 2,
        y: right.y + right.height.saturating_sub(h) / 2,
        width: w.min(right.width),
        height: h.min(right.height),
    }
}

/// The run menu (plan round 2): five actions for one run, floating above
/// the list it belongs to. `enter` pushes a layer; `esc` is the way back.
fn draw_run_menu(frame: &mut Frame, app: &App, right: Rect, finished_at: i64, item: usize) {
    let area = menu_rect(right);
    frame.render_widget(Clear, area);
    let lines: Vec<Line<'static>> = MENU_ITEMS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let active = i == item;
            // The menu is colour-coded like the table its run came from
            // (round 5): the actions that show the run itself wear the
            // tag sage, the two info jumps the date blue.
            let base = match i {
                1 | 2 => app.theme.table_date(),
                _ => app.theme.table_tag(),
            };
            let ink = if active {
                base.add_modifier(Modifier::BOLD)
            } else {
                base
            };
            Line::from(Span::styled(
                format!(" {} {label}", if active { "▸" } else { " " }),
                ink,
            ))
        })
        .collect();
    let title = format!(" run {} · enter ", crate::stamp::stamp(finished_at));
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
    scroll: u16,
    area: Rect,
) {
    let th = &app.theme;
    let slice_note = slice.map_or_else(String::new, |(s, l)| format!(" · slice {}-{}", s, s + l));
    let title = format!(" text · {}{slice_note} ", title_of(text_id));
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
    let lines = viewer_lines(text, slice, width, th);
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
fn viewer_lines(
    text: &str,
    slice: Option<(usize, usize)>,
    width: usize,
    th: &Theme,
) -> Vec<Line<'static>> {
    let range = slice.map(|(s, l)| s..s + l);
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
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
        let inside = range.as_ref().is_none_or(|r| r.contains(&i));
        let style = match range.is_some() {
            false => th.text(),
            true if inside => th.value(),
            true => th.muted(),
        };
        rows.last_mut()
            .expect("one open row")
            .push(Span::styled(c.to_string(), style));
    }
    if rows.len() > 1 && rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    rows.into_iter().map(Line::from).collect()
}

/// One day, in the seconds the attempt log stores (the chart's x unit).
const DAY_SECS: f64 = 86_400.0;

/// The chart panel: every attempt of the current selection inside the
/// window ([`App::stats_window`] — a year at most, stretched to the data's
/// span while it is young) as a faint dot at its moment and speed, with
/// The window's runs as dots on a time × speed field. One series only
/// (round 3): the dots are what happened — no fitted line is drawn
/// through them; the EWPM number rides the scope panel instead. Unnamed
/// datasets keep ratatui's legend away. The x axis carries just its two
/// edge dates, the left one at the left edge and the right one at the
/// right, on a row the chart gives up below the plot.
fn render_year_chart(frame: &mut Frame, app: &App, area: Rect) {
    let dim = app.theme.muted();
    let (visible, (from, until)) = app.stats_window();
    if visible.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(" no runs in this window", dim)))
                .block(panel(app).title(" chart ")),
            area,
        );
        return;
    }
    let [plot, axis_row] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    let days = (until - from) as f64 / DAY_SECS;
    let dots = series::dots(&visible, from, until);
    let top = dots.iter().map(|p| p.1).fold(0.0_f64, f64::max);
    let y_max = (top * 1.1).max(10.0);
    // Fixed-width labels, so the plot's left edge sits in the same column
    // whatever the peak speed is (round 5, owner: "the graph should always
    // show in the same place, not dependant if the WPM is 2 or 3 digit").
    let y_labels = vec![
        Span::raw(format!("{:>4.0}", 0.0)),
        Span::raw(format!("{:>4.0}", y_max / 2.0)),
        Span::raw(format!("{y_max:>4.0}")),
    ];
    let datasets = vec![
        Dataset::default()
            .marker(Marker::Braille)
            .graph_type(GraphType::Scatter)
            .style(app.theme.chart_dot())
            .data(&dots),
    ];
    let secs = until - from;
    let window = if secs >= YEAR_SECS {
        "year".to_owned()
    } else if secs <= DAY_SECS as i64 {
        "day".to_owned()
    } else {
        format!("{}d", secs / DAY_SECS as i64)
    };
    let title = format!(" {window} · {} runs ", visible.len());
    let chart = Chart::new(datasets)
        .block(Block::default().title(Line::from(vec![
            Span::raw(title),
            Span::styled("· dots are runs ", dim),
        ])))
        .x_axis(
            Axis::default()
                .style(dim)
                .bounds([0.0, days])
                .labels(Vec::<Span<'static>>::new()),
        )
        .y_axis(
            Axis::default()
                .style(dim)
                .bounds([0.0, y_max])
                .labels(y_labels),
        );
    frame.render_widget(chart, plot);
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

/// The recommendation configuration screen: the trial window plus the five
/// weighted criteria. Nothing here excludes a text — a weight only decides
/// how much that criterion pulls the next pick towards its slider.
///
/// Each row reads as a gauge — `▸ name  ────┼──────   90 words  ▰▰▱▱
/// preference`: the needle marks the target on its slider axis, the blocks
/// are the four relevance segments (`off` empty, `requirement` full). `▸`
/// is the cursor; `enter` selects the row it is on, which underlines it and
/// opens a one-line help at the bottom of the window while the footer
/// switches to the edit keys. Every value is *also* a word or a number, so
/// the row survives a terminal without the block glyphs, and the `▸` carries
/// focus without relying on colour.
fn reco_panel(app: &App) -> Paragraph<'static> {
    let th = &app.theme;
    let d = &app.draft;
    // The overlay's own mini tab row: the keys follow the panel it marks,
    // `Tab` walks criteria ⇄ sources.
    let mut lines = vec![panel_tabs(DraftPanel::Criteria, th)];
    // The window row is a trial parameter, not a criterion: needle and
    // read-out, no relevance. It shares the 20–200 word axis with length.
    lines.push(gauge_line(
        RowCursor {
            focused: d.row == 0,
            selected: d.edit,
        },
        "window",
        Some((d.window_words as f64, WINDOW_MIN as f64, WINDOW_MAX as f64)),
        &format!("{} words", d.window_words),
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
    if d.edit {
        // Simple help for the row being edited — what its arrows do and what
        // the criterion means, one line at the bottom of the window. The keys
        // that apply or leave live in the footer.
        let help = match d.row {
            0 => "selected — ←/→ set how many words one run shows · enter deselects",
            1 => "selected — ↑/↓ relevance · ←/→ target words · enter deselects",
            2 => "selected — ↑/↓ relevance · ←/→ target ch/word · enter deselects",
            3 => "selected — ↑/↓ relevance · the model measures the keys you miss",
            4 => "selected — ↑/↓ relevance · the model measures your slowest keys",
            _ => "selected — ↑/↓ relevance · texts you have not read weigh more",
        };
        lines.push(Line::from(Span::styled(help, th.muted())));
    }
    Paragraph::new(lines).block(panel(app).title(Line::from(vec![
        Span::raw(" recommendation configuration — "),
        Span::styled(
            format!("{} ", app.draft.kind.label()),
            app.theme.value().add_modifier(Modifier::BOLD),
        ),
        Span::raw(" · nothing is excluded "),
    ])))
}

/// The configuration overlay's mini tab row: the panel the keys are on is
/// marked and bold; `Tab` walks the two. The row is identical on both
/// panels so the half you are on reads the same from the other.
fn panel_tabs(active: DraftPanel, th: &Theme) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    for panel in DraftPanel::PANELS {
        let on = panel == active;
        let style = if on {
            th.value().add_modifier(Modifier::BOLD)
        } else {
            th.faint()
        };
        spans.push(Span::styled(if on { "▸" } else { " " }, th.accent()));
        spans.push(Span::styled(panel.label(), style));
        spans.push(Span::raw("  "));
    }
    Line::from(spans)
}

/// Everything the sources panel shows, so the renderer and the height
/// computation agree on one builder.
fn sources_lines(app: &App) -> Vec<Line<'static>> {
    let th = &app.theme;
    let d = &app.draft;
    let chips = app.source_chips();
    let total = chips.languages.len() + chips.categories.len();
    let cursor = if total == 0 { 0 } else { d.chip % total };
    let mut lines = vec![panel_tabs(DraftPanel::Sources, th)];
    let lang_cursor = if cursor < chips.languages.len() {
        Some(cursor)
    } else {
        None
    };
    lines.push(Line::from(Span::styled(" languages", th.muted())));
    lines.extend(chip_rows(
        &chips.languages,
        &d.sources.languages,
        lang_cursor,
        th,
    ));
    let cat_cursor = cursor.checked_sub(chips.languages.len());
    lines.push(Line::from(Span::styled(" categories", th.muted())));
    lines.extend(chip_rows(
        &chips.categories,
        &d.sources.categories,
        cat_cursor,
        th,
    ));
    let (offered, total) = app.draft_pool();
    let count = if offered == 0 {
        th.mistake().add_modifier(Modifier::BOLD)
    } else {
        th.value()
    };
    lines.push(Line::from(vec![
        Span::styled(format!(" {offered} of {total} texts"), count),
        Span::styled("   an empty group offers all", th.muted()),
    ]));
    lines
}

/// The sources panel: chips over the corpus's languages and categories —
/// a lit chip is *chosen*, an all-lit or empty group offers everything, and
/// the bottom line counts what the board adds up to. `Esc` still applies.
fn sources_panel(app: &App) -> Paragraph<'static> {
    Paragraph::new(sources_lines(app))
        .block(panel(app).title(" sources — which texts may be offered "))
}

/// One chip group flowed into rows `PANEL_INNER_WIDTH` wide: `[en 62]` for
/// a chosen value, plain text for an open one, `▸` on the focused chip and
/// the entry count on every one — busiest first is the order [`Corpus`]
/// tallies, so the biggest pools sit at the front of each row.
fn chip_rows(
    values: &[(String, usize)],
    chosen: &[String],
    cursor: Option<usize>,
    th: &Theme,
) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for (i, (value, count)) in values.iter().enumerate() {
        let on = chosen.iter().any(|c| c == value);
        let focused = cursor == Some(i);
        let chip_width = value.len() + count.to_string().len() + 6;
        if i > 0 && used + chip_width > PANEL_INNER_WIDTH {
            lines.push(Line::from(std::mem::take(&mut spans)));
            used = 0;
        }
        let body = if on { th.ok() } else { th.faint() };
        let body = if focused {
            body.add_modifier(Modifier::BOLD)
        } else {
            body
        };
        spans.push(Span::styled(if focused { "▸" } else { " " }, th.accent()));
        spans.push(Span::styled(if on { "[" } else { " " }, body));
        spans.push(Span::styled(value.clone(), body));
        spans.push(Span::styled(format!(" {count}"), th.muted()));
        spans.push(Span::styled(if on { "]" } else { " " }, body));
        spans.push(Span::raw(" "));
        used += chip_width;
    }
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    if lines.is_empty() {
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
        note("a wrong space shows as a solid block — it is a mistake too"),
        note("free editing: wrong keys stay until you delete them"),
        note("finish: a run ends only when nothing is wrong"),
        Line::from(""),
        head("keys"),
        note("type keystroke · bksp undo · ctrl-d finish (timed runs)"),
        note("tab switch tabs · esc config · enter back to typing"),
        note("n / p text · m mode · r restart · f criteria · s stats"),
        note("? this help · q quit (from config or help)"),
        note("f screen: ↑↓ cursor · enter selects · then ↑↓ relevance, ←→ slider"),
        note("  arrows step a bar char — shift finer, ctrl wider · esc applies"),
        note("f screen: k switches the prose · code profile · esc applies both"),
        note("f screen: tab → sources · arrows chip · space toggle · a all"),
        Line::from(""),
        head("stats tab"),
        note("ewpm = mean of your last 100 runs, longer runs count more"),
        note("chart: dots are runs — up to a year · dates name the edges"),
        note("strip: by lang · by type — click · alt←/→ · wheel scrolls"),
        note("steps kinds ▸ languages ▸ texts · alt-enter/o down · ←/→ up"),
        note("alt↑/↓ rows · ↑/↓ runs · enter menus · crumbs stack pops"),
        note("menu: replay · text info · slice info · show text · show slice"),
        note("text page: text + slice rows — enter shows a slice · esc closes"),
        note("runs table: text fills the width · colours split the columns"),
        note("replay: space play/pause · -/+ speed · end · esc back"),
        Line::from(""),
        head("texts"),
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
