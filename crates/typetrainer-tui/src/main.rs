//! typetrainer — a TUI typing-practice trainer.

mod app;
mod ui;

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use typetrainer_core::data::sample_texts;

fn main() -> io::Result<()> {
    // ratatui::run installs raw mode + alternate screen, a terminal-restoring
    // panic hook, and restores the terminal on exit.
    ratatui::run(run)
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = app::App::new(sample_texts());

    loop {
        terminal.draw(|frame| ui::draw(frame, &app))?;

        // 250 ms poll keeps the elapsed/WPM readouts live while idle.
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                return Ok(());
            }
            app.on_key(key.code);
            if app.should_quit {
                return Ok(());
            }
        }
    }
}
