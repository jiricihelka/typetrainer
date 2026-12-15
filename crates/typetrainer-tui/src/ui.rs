//! Rendering: one immediate-mode draw per frame, no state kept here.
//!
//! Two screens: `Practice` (typing) and `Config` (hotkeys + reference).
//! Visual language (modern-TUI inspired): rounded panels, dim labels with
//! bold values, a progress bar and one-line key hints. The practice view
//! word-wraps the text; typed characters are green (correct) or red
//! (wrong), the cursor is a bold reversed block on the first untyped
//! character, and everything ahead of it is dark gray.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Gauge, Paragraph};
use typetrainer_core::engine::{Session, Typed};
use typetrainer_core::trial::TrialMode;

use crate::app::{App, Overlay, Screen};

pub fn draw(frame: &mut Frame, app: &App) {
    match app.screen {
        Screen::Practice => draw_practice(frame, app),
        Screen::Config => draw_config(frame, app),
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
    if app.session.is_finished() && app.overlay == Overlay::None {
        frame.render_widget(Clear, chunks[2]);
        frame.render_widget(done_banner(app), centered_rect(70, 10, chunks[2]));
    }
    frame.render_widget(typed_bar(app, chunks[3]), chunks[3]);
    frame.render_widget(practice_footer(app), chunks[4]);
}

/// The config screen: current run at a glance, hotkeys, and the full key
/// reference (help is folded in here). The clock is paused while visible.
fn draw_config(frame: &mut Frame, app: &App) {
    frame.render_widget(Clear, frame.area());
    frame.render_widget(config_panel(app), centered_rect(66, 16, frame.area()));
    if app.overlay == Overlay::Filter {
        frame.render_widget(Clear, frame.area());
        frame.render_widget(filter_panel(app), centered_rect(58, 9, frame.area()));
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

/// The end screen: score line, a sparkline of the 5 s sliding-average WPM,
/// the misspelled-word list, and the next-run hotkeys.
///
/// Separate `Line`s (not `\n` inside spans — `Paragraph` renders those as
/// invisible control chars, squeezing everything onto a single row).
fn done_banner(app: &App) -> Paragraph<'static> {
    let head = if app.session.is_early_finish() {
        "time!"
    } else {
        "done"
    };
    let dim = Style::default().fg(Color::DarkGray);
    let body = vec![
        Line::from(Span::styled(
            head,
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!(
                "{:.1} wpm · {:.1} raw · {:.1}% · {:.1}s",
                app.session.final_wpm(),
                app.session.raw_wpm(),
                app.session.accuracy() * 100.0,
                app.session.elapsed_secs(),
            ),
            Style::default(),
        )),
        Line::from(""),
        speed_line(app),
        miss_line(app),
        Line::from(""),
        Line::from(Span::styled("enter next text · esc config", dim)),
    ];
    Paragraph::new(body)
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title(" results "),
        )
        .alignment(Alignment::Center)
}

/// Maps a 0..=1 fraction onto a sparkline block char (linear, `▁` at the
/// bottom, `█` at the top). Thresholds instead of float-to-int casts.
fn spark_block(frac: f64) -> char {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    const STEPS: [f64; 7] = [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5];
    let f = frac.clamp(0.0, 1.0) * 7.0;
    BLOCKS[STEPS.iter().filter(|&&s| f >= s).count()]
}

/// "speed ▂▅█▆ · peak 72 wpm" — the run's WPM as a 5 s sliding average.
fn speed_line(app: &App) -> Line<'static> {
    let dim = Style::default().fg(Color::DarkGray);
    let elapsed = app.session.elapsed_secs();
    let step = (elapsed / 40.0).clamp(0.2, 1.0);
    let series = app.session.speed_series(5.0, step);
    let peak = series.iter().copied().fold(0.0_f64, f64::max);
    let mut spans = vec![Span::styled(" speed ", dim)];
    if peak > 0.0 {
        spans.extend(series.iter().map(|&v| {
            Span::styled(
                spark_block(v / peak).to_string(),
                Style::default().fg(Color::Green),
            )
        }));
        spans.push(Span::styled(format!(" · peak {peak:.0} wpm"), dim));
    } else {
        spans.push(Span::styled("—", dim));
    }
    Line::from(spans)
}

/// "misses hello · world" — every word that took at least one wrong
/// keystroke during the run, even one later fixed with backspace.
fn miss_line(app: &App) -> Line<'static> {
    const SHOW: usize = 8;
    let missed = app.session.misspelled_words();
    let mut spans = vec![Span::styled(
        " misses ",
        Style::default().fg(Color::DarkGray),
    )];
    if missed.is_empty() {
        spans.push(Span::styled("clean run", Style::default().fg(Color::Green)));
    } else {
        let shown = missed
            .iter()
            .take(SHOW)
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        let more = missed.len().saturating_sub(SHOW);
        let text = if more > 0 {
            format!("{shown} +{more}")
        } else {
            shown
        };
        spans.push(Span::styled(text, Style::default().fg(Color::Red)));
    }
    Line::from(spans)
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
        key("f", "filter sliders"),
        key("q", "quit"),
        Line::from(""),
        Line::from(Span::styled(
            "  typing: type to score · bksp undoes the current word · esc here",
            dim,
        )),
        Line::from(Span::styled(
            "  colors: green correct · red wrong · reversed = cursor",
            dim,
        )),
        Line::from(Span::styled(
            "  words: sealed only when typed 100% · fix wrong with bksp",
            dim,
        )),
    ];
    if !app.corpus.is_empty() {
        lines.push(Line::from(Span::styled(
            "  texts: --texts <dir> / $TYPETRAINER_TEXTS add more",
            dim,
        )));
    }
    Paragraph::new(lines).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" config — esc or enter to type "),
    )
}

fn filter_panel(app: &App) -> Paragraph<'static> {
    let d = &app.draft;
    let row = |i: usize, label: String| {
        let marker = if d.row == i { "> " } else { "  " };
        let style = if d.row == i {
            Style::default()
                .add_modifier(Modifier::BOLD)
                .fg(Color::White)
        } else {
            Style::default().fg(Color::DarkGray)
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
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(" filters — probabilistic, nothing is excluded "),
    )
}

/// The word bar: a bottom strip echoing only the word the user is typing
/// right now — the run of keystrokes after the last space/newline (their
/// actual keys, not the target). Matched characters stay default-colored;
/// from the first divergence onward they turn red. A word seals only when
/// it is 100% correct, so this is also the region the user can still undo
/// within; while the word is wrong and the cursor sits on its trailing
/// whitespace, the title warns that the space is being refused.
fn typed_bar(app: &App, area: Rect) -> Paragraph<'static> {
    let typed: Vec<char> = app.session.typed_text().chars().collect();
    let target: Vec<char> = app.session.text().chars().collect();
    // The current word starts just after the last whitespace typed.
    let start = typed
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |i| i + 1);
    // First keystroke that missed its target char, measured from `start`.
    // Input and text indices diverge wherever a whole whitespace gap was
    // sealed by one space keystroke; the current word ends right before
    // the cursor, so map the indices that way across.
    let base = app.session.pos() - typed.len();
    let first_wrong = (start..typed.len())
        .find(|&i| target.get(base + i) != typed.get(i))
        .map(|i| i - start);

    let width = usize::from(area.width).saturating_sub(2).max(1);
    let word = &typed[start..];
    let shown_from = word.len().saturating_sub(width);

    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut cur_wrong: Option<bool> = None;
    for (j, c) in word.iter().enumerate().skip(shown_from) {
        let wrong = first_wrong.is_some_and(|k| j >= k);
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
    // Cursor on the word's trailing gap while the word has a miss: the
    // engine refuses the sealing space, so say so on the bar.
    let refused = first_wrong.is_some() && app.session.current().is_some_and(char::is_whitespace);
    let title = if refused {
        " typed — wrong word · space refused "
    } else {
        " typed "
    };
    Paragraph::new(Line::from(spans)).block(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .title(title),
    )
}

/// Practice footer: minimal, since typing mode has almost no hotkeys —
/// just the route to config, plus the caps-lock warning when set.
fn practice_footer(app: &App) -> Paragraph<'static> {
    let mut spans = vec![Span::styled(
        " esc config · bksp undo word ",
        Style::default().fg(Color::DarkGray),
    )];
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
