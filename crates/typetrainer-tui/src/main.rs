//! typetrainer — a TUI typing-practice trainer over a real-text corpus.

mod app;
mod cli;
mod loader;
mod ui;

use std::time::Duration;
use std::{io, process};

use clap::Parser;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

fn main() -> io::Result<()> {
    let cli = cli::Cli::parse();
    let (corpus, warnings) = loader::load(&cli.texts);
    for warning in &warnings {
        eprintln!("typetrainer: {warning}");
    }
    if corpus.is_empty() {
        eprintln!("typetrainer: no usable texts found (the built-in corpus should never be empty)");
        process::exit(2);
    }
    let Some(mut app) = app::App::new(
        corpus,
        cli.filter(),
        cli.trial_mode(),
        cli.window_words,
        cli.id.as_deref(),
    ) else {
        match cli.id.as_deref() {
            Some(id) => eprintln!("typetrainer: no text matches id `{id}`"),
            None => eprintln!("typetrainer: no text matches the given filters"),
        }
        process::exit(2);
    };
    // ratatui::run installs raw mode + alternate screen, a terminal-restoring
    // panic hook, and restores the terminal on exit.
    ratatui::run(move |terminal| run(terminal, &mut app))
}

fn run(terminal: &mut DefaultTerminal, app: &mut app::App) -> io::Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;

        // 100 ms poll keeps the elapsed/time-left readouts ticking smoothly.
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
        {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                return Ok(());
            }
            app.on_key(key);
        }
        app.on_tick();
        if app.should_quit {
            return Ok(());
        }
    }
}
