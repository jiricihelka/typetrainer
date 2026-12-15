//! Rendering: one immediate-mode draw per frame, no state kept here.

use std::cmp::Ordering;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::app::{App, Overlay};

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(frame.area());

    frame.render_widget(stats_line(app), chunks[0]);
    frame.render_widget(practice_block(app, chunks[1]), chunks[1]);
    if app.session.is_finished() && app.overlay == Overlay::None {
        frame.render_widget(Clear, chunks[1]);
        frame.render_widget(done_banner(app), centered_rect(56, 5, chunks[1]));
    }
    frame.render_widget(footer(app), chunks[2]);

    match app.overlay {
        Overlay::None => {}
        Overlay::Help => {
            frame.render_widget(Clear, frame.area());
            frame.render_widget(help_panel(app), centered_rect(64, 12, frame.area()));
        }
        Overlay::Filter => {
            frame.render_widget(Clear, frame.area());
            frame.render_widget(filter_panel(app), centered_rect(56, 9, frame.area()));
        }
    }
}

fn stats_line(app: &App) -> Paragraph<'static> {
    let s = &app.session;
    let wpm = if s.is_finished() {
        s.final_wpm()
    } else {
        s.wpm()
    };
    let clock = match app.mode {
        typetrainer_core::trial::TrialMode::Whole => format!(" {:>6.1}s", s.elapsed_secs()),
        typetrainer_core::trial::TrialMode::TimeTrial { secs } => {
            let left = f64::from(secs) - s.elapsed_secs();
            format!(" {:>5.1}s left", left.max(0.0))
        }
    };
    let stats = Line::from(vec![
        Span::styled("wpm", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {wpm:>6.1}  ")),
        Span::styled("raw", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {:>6.1}  ", s.raw_wpm())),
        Span::styled("acc", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {:>6.1}%  ", s.accuracy() * 100.0)),
        Span::styled("time", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(clock),
    ]);
    Paragraph::new(stats).block(Block::default().borders(Borders::ALL).title(format!(
        " {} · {} ",
        app.trial.title,
        app.mode.label()
    )))
}

/// Show the text line by line, scrolled so the cursor line stays visible;
/// long lines scroll horizontally around the cursor.
fn practice_block(app: &App, area: Rect) -> Paragraph<'static> {
    let chars: Vec<char> = app.session.text().chars().collect();
    let mut line_starts = vec![0usize];
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            line_starts.push(i + 1);
        }
    }

    let pos = app.session.pos();
    let cursor_line = line_starts
        .partition_point(|&start| start <= pos)
        .saturating_sub(1);
    let inner_w = usize::from(area.width.saturating_sub(2));
    let inner_h = usize::from(area.height.saturating_sub(2));
    let first_line = cursor_line.saturating_sub(inner_h.saturating_sub(2).max(1));

    let mut lines = Vec::new();
    for li in first_line..line_starts.len().min(first_line + inner_h) {
        let start = line_starts[li];
        let end = line_starts
            .get(li + 1)
            .map_or(chars.len(), |&next| next - 1);
        let line_len = end - start;
        // Only the cursor row scrolls horizontally, and never past its own
        // end — other rows always start at column 0.
        let col_start = if li == cursor_line {
            pos.saturating_sub(start)
                .min(line_len)
                .saturating_sub(inner_w.saturating_sub(2))
        } else {
            0
        };
        let from = start + col_start;
        let to = end.min(from + inner_w);
        let mut spans = Vec::new();
        for (col, &c) in chars[from..to].iter().enumerate() {
            let abs = from + col;
            let style = match abs.cmp(&pos) {
                Ordering::Less => Style::default().fg(Color::Green),
                Ordering::Equal => Style::default()
                    .fg(Color::Black)
                    .add_modifier(Modifier::REVERSED),
                Ordering::Greater => Style::default().fg(Color::DarkGray),
            };
            spans.push(Span::styled(c.to_string(), style));
        }
        lines.push(Line::from(spans));
    }

    Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title(" practice "))
}

fn done_banner(app: &App) -> Paragraph<'static> {
    let head = if app.session.is_early_finish() {
        "time!"
    } else {
        "done"
    };
    let body = Line::from(vec![
        Span::styled(
            format!(
                "{head} — {:.1} wpm, {:.1} raw, {:.1}%",
                app.session.final_wpm(),
                app.session.raw_wpm(),
                app.session.accuracy() * 100.0
            ),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("\n\n"),
        Span::styled(
            "[tab] restart   [f2] next text   [esc] quit",
            Style::default().fg(Color::DarkGray),
        ),
    ]);
    Paragraph::new(body)
        .block(Block::default().borders(Borders::ALL))
        .alignment(Alignment::Center)
}

fn help_panel(app: &App) -> Paragraph<'static> {
    let dim = Style::default().fg(Color::DarkGray);
    let key = |k: &'static str, v: &'static str| {
        Line::from(vec![
            Span::styled(
                format!("{k:<5}"),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(v),
        ])
    };
    let mut lines = vec![
        key("type", "practice the text"),
        key("bksp", "retry the previous character"),
        key("tab", "restart this run"),
        key("f2", "next text (remember this one)"),
        key("f3", "previous text from history"),
        key("f4", "cycle mode: whole / time 30-60-120s"),
        key("f5", "filter sliders (applies on esc)"),
        key("f1", "toggle this help"),
        key("esc", "quit practice"),
        Line::from(""),
        Line::from(Span::styled(
            format!(
                "{} texts loaded · clock starts on your first keystroke",
                app.corpus.entries().len()
            ),
            dim,
        )),
    ];
    if !app.corpus.is_empty() {
        lines.push(Line::from(Span::styled(
            "texts: --texts <dir> / $TYPETRAINER_TEXTS add more",
            dim,
        )));
    }
    Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" help — esc or f1 to close "),
    )
}

fn filter_panel(app: &App) -> Paragraph<'static> {
    let d = &app.draft;
    let row = |i: usize, label: String| {
        let marker = if d.row == i { "> " } else { "  " };
        let style = if d.row == i {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        Line::from(Span::styled(format!("{marker}{label}"), style))
    };
    let slider_label = |name: &str, s: typetrainer_core::select::Slider| {
        let state = if s.enabled { "on " } else { "off" };
        format!("[{state}] {name}: {:.1} .. {:.1}", s.low, s.high)
    };
    let lines = vec![
        row(0, format!("window size: {} words", d.window_words)),
        row(1, slider_label("word count low", d.word_count)),
        row(2, slider_label("word count high", d.word_count)),
        row(3, slider_label("avg word len low", d.avg_word_len)),
        row(4, slider_label("avg word len high", d.avg_word_len)),
        Line::from(Span::styled(
            "up/down row · left/right adjust · enter toggles · esc applies",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" filters — probabilistic, nothing is excluded "),
    )
}

fn footer(app: &App) -> Paragraph<'static> {
    let mut spans = vec![Span::styled(
        " type · tab restart · f2 next · f3 back · f4 mode · f5 filters · f1 help · esc quit ",
        Style::default().fg(Color::DarkGray),
    )];
    if app.caps_hint {
        spans.push(Span::styled(
            "CAPS LOCK?",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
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
