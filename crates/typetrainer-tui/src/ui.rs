//! Rendering: one immediate-mode draw per frame, no state kept here.

use std::cmp::Ordering;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::app::App;

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(frame.area());

    frame.render_widget(stats_line(app), chunks[0]);
    frame.render_widget(practice_block(app, chunks[1]), chunks[1]);
    if app.session.is_finished() {
        frame.render_widget(Clear, chunks[1]);
        frame.render_widget(done_banner(app), centered_rect(52, 5, chunks[1]));
    }
    frame.render_widget(footer(), chunks[2]);
}

fn stats_line(app: &App) -> Paragraph<'static> {
    let s = &app.session;
    let wpm = if s.is_finished() {
        s.final_wpm()
    } else {
        s.wpm()
    };
    let stats = Line::from(vec![
        Span::styled("wpm", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {wpm:>6.1}  ")),
        Span::styled("acc", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {:>6.1}%  ", s.accuracy() * 100.0)),
        Span::styled("time", Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(format!(" {:>6.1}s", s.elapsed_secs())),
    ]);
    Paragraph::new(stats).block(Block::default().borders(Borders::ALL))
}

fn practice_block<'a>(app: &'a App<'a>, area: Rect) -> Paragraph<'static> {
    let session = &app.session;
    let text: Vec<char> = session.text().chars().collect();

    // Show only what fits: keep the cursor visible near the left edge.
    let width = area.width.saturating_sub(2) as usize;
    let start = session.pos().saturating_sub(width.saturating_sub(2));
    let end = (start + width).min(text.len());

    let mut spans = Vec::with_capacity(end - start);
    for (i, &c) in text[start..end].iter().enumerate() {
        let i = start + i;
        let style = match i.cmp(&session.pos()) {
            Ordering::Less => Style::default().fg(Color::Green),
            Ordering::Equal => Style::default()
                .fg(Color::Black)
                .add_modifier(Modifier::REVERSED),
            Ordering::Greater => Style::default().fg(Color::DarkGray),
        };
        spans.push(Span::styled(c.to_string(), style));
    }

    Paragraph::new(Line::from(spans))
        .block(Block::default().borders(Borders::ALL).title(" practice "))
}

fn done_banner(app: &App) -> Paragraph<'static> {
    let body = Line::from(vec![
        Span::styled(
            format!(
                "done — {:.1} wpm, {:.1}%",
                app.session.final_wpm(),
                app.session.accuracy() * 100.0
            ),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("\n\n"),
        Span::styled(
            "[tab] restart   [esc] quit",
            Style::default().fg(Color::DarkGray),
        ),
    ]);
    Paragraph::new(body)
        .block(Block::default().borders(Borders::ALL))
        .alignment(Alignment::Center)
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

fn footer() -> Paragraph<'static> {
    Paragraph::new(Line::from(Span::styled(
        " type to practice · backspace retries · tab restarts · esc/ctrl-c quits",
        Style::default().fg(Color::DarkGray),
    )))
}
