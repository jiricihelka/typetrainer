//! Rendering: one immediate-mode draw per frame, no state kept here.
//!
//! Two screens: `Practice` (typing) and `Config` (hotkeys + reference).
//! Visual language (modern-TUI inspired): rounded panels, dim labels with
//! bold values, a progress bar and one-line key hints. The practice view
//! word-wraps the text; typed characters are green (correct) or red
//! (wrong), the cursor is a bold reversed block on the first untyped
//! character, and everything ahead of it is dark gray.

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
use typetrainer_core::select::Weight;
use typetrainer_core::trial::TrialMode;
use typetrainer_stats::aggregate::WeekStat;

use crate::app::{App, Overlay, Screen};

/// Usable columns inside the 66-wide config panel (`centered_rect(66, ..)`
/// minus its two border columns): a line this long is shown in full.
const PANEL_INNER_WIDTH: usize = 64;

pub fn draw(frame: &mut Frame, app: &App) {
    match app.screen {
        Screen::Practice => draw_practice(frame, app),
        Screen::Config => draw_config(frame, app),
    }
    if app.overlay == Overlay::Stats {
        // Openable from both screens, so it paints over whichever is up.
        draw_stats(frame, app);
    }
}

/// The typing screen: minimal keys, so the footer shows only `esc`.
fn draw_practice(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(frame.area());

    frame.render_widget(stats_panel(app), chunks[0]);
    frame.render_widget(progress_bar(app), chunks[1]);
    frame.render_widget(practice_panel(app, chunks[2]), chunks[2]);
    frame.render_widget(typed_bar(app, chunks[3]), chunks[3]);
    frame.render_widget(practice_footer(app), chunks[4]);
    if app.session.is_finished() && app.overlay == Overlay::None {
        draw_results(frame, app);
    }
}

/// The end screen: covers most of the terminal with the score, the text
/// provenance, a braille speed chart (5 s sliding average, zero baseline,
/// centered average-WPM line), the (auto-sized) miss list and the keys.
fn draw_results(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Clear, area);
    let mx = area.width / 10;
    let my = area.height / 7;
    let rect = Rect {
        x: area.x + mx,
        y: area.y + my,
        width: area.width - 2 * mx,
        height: area.height - 2 * my,
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Line::from(vec![
            Span::styled(" results ", Style::default().add_modifier(Modifier::BOLD)),
            Span::styled(
                format!("{} ", app.trial.title),
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    frame.render_widget(&block, rect);
    // The miss panel grows with its wrapped content so the whole list
    // fits; the chart keeps a usable minimum (headline + provenance +
    // personal best [+ why] + chart >= 5 + hint rows reserved).
    let inner = rect.inner(Margin::new(1, 1));
    let why_rows = u16::from(app.why.is_some());
    let miss_rows = miss_height(app, usize::from(inner.width.saturating_sub(4).max(1)));
    let miss_h = miss_rows.clamp(3, inner.height.saturating_sub(9 + why_rows).max(3));
    let mut constraints = vec![
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ];
    if app.why.is_some() {
        constraints.push(Constraint::Length(1));
    }
    constraints.extend([
        Constraint::Min(5),
        Constraint::Length(miss_h),
        Constraint::Length(1),
    ]);
    let chunks = Layout::vertical(constraints).split(inner);
    frame.render_widget(result_headline(app), chunks[0]);
    frame.render_widget(text_provenance(app), chunks[1]);
    frame.render_widget(personal_best(app).unwrap_or_default(), chunks[2]);
    let base = if let Some(w) = &app.why {
        frame.render_widget(why_line(w), chunks[3]);
        4
    } else {
        3
    };
    render_speed_chart(frame, app, chunks[base]);
    frame.render_widget(miss_panel(app), chunks[base + 1]);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " enter next text · s stats · esc config ",
            Style::default().fg(Color::DarkGray),
        ))),
        chunks[base + 2],
    );
}

/// The recommender's one-line story for this trial: dominant factor,
/// rank among all scored candidates, and the slice's char range.
fn why_line(w: &crate::app::WhyLine) -> Paragraph<'static> {
    let end = w.start + w.len;
    Paragraph::new(Line::from(vec![
        Span::styled(
            " why ",
            Style::default()
                .add_modifier(Modifier::BOLD)
                .fg(Color::Yellow),
        ),
        Span::styled(
            format!(
                "{factor} · rank {rank}/{of} · chars {start}–{end}",
                factor = w.factor,
                rank = w.rank,
                of = w.of,
                start = w.start,
            ),
            Style::default().fg(Color::DarkGray),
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
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ))));
    }
    Some(Paragraph::new(Line::from(vec![
        Span::styled(
            format!(" best {best:.1} wpm "),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("· {:+.1} this run", now - best),
            Style::default().fg(Color::DarkGray),
        ),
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

/// One dim line naming the text and its origin (corpus metadata):
/// `id · author · license · source`, skipping what the entry lacks.
fn text_provenance(app: &App) -> Paragraph<'static> {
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
        parts.join(" · "),
        Style::default().fg(Color::DarkGray),
    )))
}

/// "done  72.3 wpm · 65.1 raw · 98.2% · 42.1s" — the headline row.
fn result_headline(app: &App) -> Paragraph<'static> {
    let head = if app.session.is_early_finish() {
        "time!"
    } else {
        "done"
    };
    Paragraph::new(Line::from(vec![
        Span::styled(
            format!("{head}  "),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "{:.1} wpm · {:.1} raw · {:.1}% · {:.1}s",
            app.session.final_wpm(),
            app.session.raw_wpm(),
            app.session.accuracy() * 100.0,
            app.session.elapsed_secs(),
        )),
    ]))
}

/// The config screen: current run at a glance, hotkeys, and the full key
/// reference (help is folded in here). The clock is paused while visible.
fn draw_config(frame: &mut Frame, app: &App) {
    frame.render_widget(Clear, frame.area());
    frame.render_widget(config_panel(app), centered_rect(66, 22, frame.area()));
    if app.overlay == Overlay::Reco {
        frame.render_widget(Clear, frame.area());
        frame.render_widget(reco_panel(app), centered_rect(66, 9, frame.area()));
    }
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
    let label = |text: &str| Span::styled(text.to_owned(), Style::default().fg(Color::DarkGray));
    let value = |text: String| Span::styled(text, Style::default().add_modifier(Modifier::BOLD));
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
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(Line::from(vec![
                Span::styled(
                    format!(" {} ", app.trial.title),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    app.trial.text_id.clone(),
                    Style::default().fg(Color::DarkGray),
                ),
                // Sliced trials (recommender picks) name their char range.
                Span::styled(
                    if app.trial.start > 0 {
                        let end = app.trial.start + app.trial.text.chars().count();
                        format!(" ·{}–{} ", app.trial.start, end)
                    } else {
                        String::new()
                    },
                    Style::default().fg(Color::Yellow),
                ),
            ]))
            .title(Line::from(format!(" {} ", app.mode.label())).alignment(Alignment::Right)),
    )
}

fn progress_bar(app: &App) -> Gauge<'static> {
    Gauge::default()
        .use_unicode(true)
        .gauge_style(Style::default().fg(Color::White))
        .style(Style::default().fg(Color::DarkGray))
        .ratio(app.session.progress())
}

/// Style of one character: the cursor is the bold reversed block on the
/// first untyped character; behind it green/red per keystroke outcome.
fn char_style(session: &Session, abs: usize) -> Style {
    if abs == session.pos() && !session.is_finished() {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    } else {
        match session.typed_at(abs) {
            Some(Typed::Correct) => Style::default().fg(Color::Green),
            Some(Typed::Wrong) => Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
            None => Style::default().fg(Color::DarkGray),
        }
    }
}

/// Word-wrap the text into styled lines at `width`; also report which
/// wrapped line holds the cursor. A line that overflows breaks after its
/// last space (the tail moves whole to the next line, the space stays at
/// the old line's end); a word longer than the line breaks mid-word.
fn wrapped_lines(session: &Session, width: usize) -> (Vec<Line<'static>>, usize) {
    let width = width.max(1);
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut cursor_line = 0usize;
    let pos = session.pos();

    for (abs, c) in session.text().chars().enumerate() {
        if abs == pos {
            cursor_line = rows.len() - 1;
        }
        if c == '\n' {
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
        rows.last_mut()
            .expect("one open row")
            .push(Span::styled(c.to_string(), char_style(session, abs)));
    }
    // An empty trailing row (from a final '\n') is noise.
    if rows.len() > 1 && rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    (rows.into_iter().map(Line::from).collect(), cursor_line)
}

fn practice_panel(app: &App, area: Rect) -> Paragraph<'static> {
    let inner_w = usize::from(area.width.saturating_sub(2));
    let inner_h = usize::from(area.height.saturating_sub(2)).max(1);
    let (lines, cursor_line) = wrapped_lines(&app.session, inner_w);
    let first = cursor_line.saturating_sub(inner_h.saturating_sub(2).max(1));
    let visible: Vec<Line<'static>> = lines.into_iter().skip(first).take(inner_h).collect();
    Paragraph::new(visible).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" practice "),
    )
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
    let dim = Style::default().fg(Color::DarkGray);
    let yellow = Style::default().fg(Color::Yellow);
    let names = vec!["wpm · 5 s avg".to_owned(), format!("avg {avg:.0}")];
    let y_labels = vec![
        Span::raw("0"),
        Span::raw(format!("{:.0}", y_max / 2.0)),
        Span::raw(format!("{y_max:.0}")),
    ];
    let no_points: &[(f64, f64)] = &[];
    let datasets = vec![
        Dataset::default()
            .name(names[0].clone())
            .marker(Marker::Braille)
            .graph_type(GraphType::Area)
            .fill_to_y(0.0)
            .style(Style::default().fg(Color::Green))
            .data(&points),
        // Carries the avg legend entry only — the line itself is painted
        // over the chart by `paint_avg_line` (a `Chart` dataset always
        // lands on one braille sub-row, never centred in its cell).
        Dataset::default()
            .name(names[1].clone())
            .marker(Marker::Braille)
            .style(yellow)
            .data(no_points),
    ];
    let chart = Chart::new(datasets)
        .block(Block::default().title(" speed "))
        // Always show the legend, even on small screens (Min is the
        // "always show" exception to the ratio-based hiding).
        .hidden_legend_constraints((Constraint::Min(0), Constraint::Min(0)))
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
    paint_avg_line(frame.buffer_mut(), area, &y_labels, &names, y_max, avg);
}

/// Paint the average-WPM line by hand: one row of `⠶` (braille dots
/// 2356 — the two middle sub-rows, so the glyph sits centred in its
/// cell). Drawn over the finished chart at the row its canvas maps
/// `avg` to; the legend box at the graph's top-right is left intact.
fn paint_avg_line(
    buf: &mut Buffer,
    area: Rect,
    y_labels: &[Span],
    names: &[String],
    y_max: f64,
    avg: f64,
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
    // Legend floats over the graph at the top-right (names + 2 padding),
    // but `Chart` hides it when the graph is shorter or narrower than it
    // (same condition as `Chart::layout`) — only dodge it when shown.
    let legend_w = names
        .iter()
        .map(|n| n.chars().count())
        .max()
        .unwrap_or(0)
        .saturating_add(2);
    let legend_w = u16::try_from(legend_w).unwrap_or(graph_w);
    let legend_h = u16::try_from(names.len())
        .unwrap_or(u16::MAX)
        .saturating_add(2);
    let mut end = area.x.saturating_add(area.width);
    if legend_w <= graph_w && legend_h <= graph_h && row < graph_y.saturating_add(legend_h) {
        end = end.saturating_sub(legend_w.min(graph_w));
    }
    let style = Style::default().fg(Color::Yellow);
    for x in graph_x..end.max(graph_x) {
        buf[(x, row)].set_symbol("⠶").set_style(style);
    }
}

/// "words you missed" panel — every word that took at least one wrong
/// keystroke during the run, even one later fixed with backspace. The
/// full list; `draw_results` sizes the panel to fit it.
fn miss_panel(app: &App) -> Paragraph<'static> {
    let missed = app.session.misspelled_words();
    let content = if missed.is_empty() {
        Line::from(Span::styled(
            " clean run ",
            Style::default().fg(Color::Green),
        ))
    } else {
        let text = missed.join(" · ");
        Line::from(Span::styled(text, Style::default().fg(Color::Red)))
    };
    Paragraph::new(content).wrap(Wrap { trim: true }).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" words you missed "),
    )
}

/// The reference block under the hotkeys: how typing, colours, editing and the
/// finish gate work, and where extra texts come from. This is the app's
/// user-facing help (root `AGENTS.md`: help lives in the app).
fn legend(dim: Style, has_texts: bool) -> Vec<Line<'static>> {
    let note = |text: &str| Line::from(Span::styled(text.to_owned(), dim));
    let mut lines = vec![
        note("  typing: type to score · bksp undo · ctrl-d finish trial"),
        note("  colors: green correct · red wrong · reversed = cursor"),
        note("  editing: free — wrong keys stay till you delete them"),
        note("  finish: a run ends only when nothing is wrong"),
    ];
    if has_texts {
        lines.push(note("  texts: --texts <dir> / $TYPETRAINER_TEXTS add more"));
    }
    lines
}

/// The config panel: current run at a glance, the hotkeys, and the key
/// reference + colour legend (the former help screen folded in).
fn config_panel(app: &App) -> Paragraph<'static> {
    let dim = Style::default().fg(Color::DarkGray);
    let bold = Style::default().add_modifier(Modifier::BOLD);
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
        key("s", "stats: trend, weakest spots"),
        key("q", "quit"),
        Line::from(""),
    ];
    lines.extend(legend(dim, !app.corpus.is_empty()));
    // Where the store is and how much it holds (fresh users see 0).
    let store = match persist_path_note() {
        Some(path) => format!(
            "  history: {} attempts · {path} · --reset-history clears",
            app.attempts.len()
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
            Style::default().fg(Color::Yellow),
        )));
    }
    Paragraph::new(lines).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" config — esc or enter to type "),
    )
}

/// The stats overlay (`s`): weekly trend, category rollups, the weakest
/// situations the model ranks, and the newest attempts — one scrollable
/// text panel built from [`crate::app::StatsSnapshot`].
fn draw_stats(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Clear, area);
    let rect = centered_rect(74, 22, area);
    let inner = rect.inner(Margin::new(1, 1));
    let lines = stats_lines(app);
    let overflow = u16::try_from(lines.len())
        .unwrap_or(u16::MAX)
        .saturating_sub(inner.height);
    let body = Paragraph::new(lines)
        .scroll((app.stats_scroll.min(overflow), 0))
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title(" stats ")
                .title(Line::from(" ↑↓/jk/pg scroll · esc close ").alignment(Alignment::Right)),
        );
    frame.render_widget(body, rect);
}

/// The overlay's scrollable content: trend → categories → weakest
/// situations → recent attempts (sections separated by blank rows).
fn stats_lines(app: &App) -> Vec<Line<'static>> {
    let dim = Style::default().fg(Color::DarkGray);
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let head = |text: &str| Line::from(Span::styled(format!(" {text}"), bold));
    let Some(snap) = &app.stats else {
        return vec![Line::from(Span::styled(" no attempt log loaded", dim))];
    };
    if snap.total == 0 {
        return vec![
            Line::from(Span::styled(" no attempts recorded yet", bold)),
            Line::from(Span::styled(
                " finish a run, then press s again — everything shown\n here comes from your own history.",
                dim,
            )),
        ];
    }
    let mut lines = vec![Line::from(vec![
        Span::styled(format!(" {} attempts", snap.total), bold),
        Span::styled(
            match snap.baseline {
                Some(r) => format!(" · reference speed {r:.2} s/key"),
                None => " · reference speed: keep typing".to_owned(),
            },
            dim,
        ),
    ])];

    lines.push(Line::from(""));
    lines.push(head(&format!(
        "wpm by week — best per week, last {} weeks",
        snap.trend.len()
    )));
    lines.push(trend_sparkline(&snap.trend, dim));

    lines.push(Line::from(""));
    lines.push(head("categories"));
    lines.push(Line::from(Span::styled(
        "  category            tries    best     avg     acc",
        dim,
    )));
    for c in &snap.categories {
        lines.push(Line::from(format!(
            "  {:<20} {:>5}  {:>6.1}  {:>6.1}  {:>5.1}%",
            c.category,
            c.attempts,
            c.best_wpm,
            c.avg_wpm,
            c.avg_acc * 100.0
        )));
    }

    lines.push(Line::from(""));
    lines.push(head(
        "weakest situations — need = misses (W) + slowness (V)",
    ));
    if snap.weakest.is_empty() {
        lines.push(Line::from(Span::styled(
            "  nothing ranked yet — clean fast typing has no weak spots",
            dim,
        )));
    }
    for s in &snap.weakest {
        let ratio = s
            .lat_ratio
            .map_or_else(|| "  —  ".to_owned(), |r| format!("{r:.1}x"));
        lines.push(Line::from(vec![
            Span::styled(format!("  {:<4}", s.situation), bold),
            Span::styled(
                format!(
                    "need {:>6.2}  W {:>6.2}  V {:>5.2}  lat/R {ratio:>5}",
                    s.need, s.w, s.v
                ),
                dim,
            ),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(head("recent attempts"));
    for a in &snap.recent {
        lines.push(Line::from(format!(
            "  {:>6.1} wpm  {:>5.1}%  {:<8}  {:>4} ago  {}",
            a.wpm,
            a.acc * 100.0,
            a.mode,
            age_ago(a.finished_at, snap.now),
            a.text_id
        )));
    }
    lines
}

/// One-row block-ramp sparkline of the weekly bests (oldest on the
/// left, `·` for empty weeks) plus a min/max summary.
fn trend_sparkline(trend: &[WeekStat], dim: Style) -> Line<'static> {
    const RAMP: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = trend.iter().map(|w| w.best_wpm).fold(0.0_f64, f64::max);
    if max <= 0.0 {
        return Line::from(Span::styled("  nothing recorded in this window", dim));
    }
    let cells: String = trend
        .iter()
        .rev()
        .map(|w| {
            if w.best_wpm <= 0.0 {
                '·'
            } else {
                // `as usize` is safe: the value is clamped to 0..=7.
                RAMP[(w.best_wpm / max * 7.0).round().clamp(0.0, 7.0) as usize]
            }
        })
        .collect();
    let weeks = trend.iter().filter(|w| w.attempts > 0).count().max(1);
    let avg = trend.iter().map(|w| w.avg_wpm).sum::<f64>() / weeks as f64;
    Line::from(vec![
        Span::raw(format!("  {cells} ")),
        Span::styled(format!("best {max:.1} · avg {avg:.1} wpm"), dim),
    ])
}

/// Coarse "how long ago" for the recent list (`now` comes with the
/// snapshot — the app never reads the clock at render time).
fn age_ago(finished_at: i64, now: i64) -> String {
    let secs = now.saturating_sub(finished_at).max(0);
    if secs < 60 {
        "now".to_owned()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

/// The recommendation configuration screen: the trial window plus the five
/// weighted criteria. Nothing here excludes a text — a weight only decides
/// how much that criterion pulls the next pick towards its slider.
fn reco_panel(app: &App) -> Paragraph<'static> {
    let d = &app.draft;
    let row = |i: usize, label: &str, value: String, weight: Option<Weight>| {
        let marker = if d.row == i { "> " } else { "  " };
        let style = if d.row == i {
            Style::default()
                .add_modifier(Modifier::BOLD)
                .fg(Color::White)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let weight = weight.map_or(String::new(), |w| w.label().to_owned());
        Line::from(Span::styled(
            format!("{marker}{label:<13}{value:>14}  {weight:<12}"),
            style,
        ))
    };
    let mut lines = vec![row(0, "window", format!("{} words", d.window_words), None)];
    for (i, (name, dial)) in d.cfg.rows().into_iter().enumerate() {
        let value = match i {
            0 => format!("{:.0} words", d.cfg.length_target()),
            1 => format!("{:.1} ch/word", d.cfg.difficulty_target()),
            _ => "measured".to_owned(),
        };
        lines.push(row(i + 1, name, value, Some(dial.weight)));
    }
    lines.push(Line::from(Span::styled(
        " tab row · ←/→ slider · ↑/↓ weight · enter toggles · esc applies",
        Style::default().fg(Color::DarkGray),
    )));
    Paragraph::new(lines).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" recommendation configuration — nothing is excluded "),
    )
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
        if cur_wrong == Some(wrong)
            && let Some(last) = spans.last_mut()
        {
            last.content.to_mut().push(*c);
            continue;
        }
        let style = if wrong {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        spans.push(Span::styled(c.to_string(), style));
        cur_wrong = Some(wrong);
    }
    Paragraph::new(Line::from(spans)).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" typed · bksp undoes a key "),
    )
}

/// The history file location for the config panel, trimmed of the file
/// name when long (the dir is what users need).
fn persist_path_note() -> Option<String> {
    crate::persist::history_path().map(|p| p.display().to_string())
}

/// Practice footer: the route to config, the finish key in a timed trial, and
/// — whenever anything is still wrong — how much of the run has to be fixed
/// before it can end. The mistake count is derived from the session, so it
/// needs no state of its own and disappears the moment the text is clean.
fn practice_footer(app: &App) -> Paragraph<'static> {
    let mut spans = vec![Span::styled(
        " esc config · bksp undo key ",
        Style::default().fg(Color::DarkGray),
    )];
    if matches!(app.mode, TrialMode::TimeTrial { .. }) && !app.session.is_finished() {
        spans.push(Span::styled(
            " ctrl-d finish ",
            Style::default().fg(Color::DarkGray),
        ));
    }
    let left = app.session.remaining_mistakes();
    if left > 0 && !app.session.is_finished() {
        let plural = if left == 1 { "" } else { "s" };
        let text = if app.session.current().is_none() {
            format!(" {left} mistake{plural} left · the run ends once they are fixed ")
        } else {
            format!(" {left} mistake{plural} left · backspace to fix ")
        };
        spans.push(Span::styled(
            text,
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ));
    }
    if app.session.is_paused() {
        spans.push(Span::styled(
            " paused · type resumes ",
            Style::default().fg(Color::Yellow),
        ));
    }
    if app.caps_hint {
        spans.push(Span::styled(
            "CAPS LOCK?",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(warning) = &app.warning {
        spans.push(Span::styled(
            format!("{warning} "),
            Style::default().fg(Color::Yellow),
        ));
    }
    Paragraph::new(Line::from(spans))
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
