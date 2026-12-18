//! typetrainer — a TUI typing-practice trainer over a real-text corpus.

// Wall-clock seconds (i64/usize → f64) feed decay math and the stats
// sparkline only, where values are epoch-scale integers far inside f64's
// exact-integer range; the f64 → usize ramp index is clamped to 0..=7 at
// its call site. Real precision loss, truncation or sign loss cannot
// occur here.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod app;
mod cli;
mod loader;
mod persist;
mod ui;

use std::time::Duration;
use std::{io, process};

use clap::Parser;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

fn main() -> io::Result<()> {
    let cli = cli::Cli::parse();
    // An explicit profile and a $TYPETRAINER_* path override point at two
    // roots at once; refuse rather than split one profile's files across
    // them (plan `profiles`).
    if let Some(var) = cli::conflicting_env(cli.profile.is_some(), |key| std::env::var_os(key)) {
        eprintln!(
            "typetrainer: --profile cannot be combined with ${var}; unset the override or drop the flag"
        );
        process::exit(2);
    }
    let profile = cli.profile.as_deref().unwrap_or(persist::DEFAULT_PROFILE);
    if cli.reset_history {
        match persist::reset_history(profile)? {
            persist::ResetOutcome::Removed(path) => {
                println!("typetrainer: removed history {}", path.display());
            }
            persist::ResetOutcome::WasAbsent(path) => {
                println!(
                    "typetrainer: no history at {} (nothing to do)",
                    path.display()
                );
            }
            persist::ResetOutcome::NoDataDir => {
                eprintln!("typetrainer: no data dir configured ($XDG_DATA_HOME / $HOME unset)");
                process::exit(2);
            }
        }
        return Ok(());
    }
    let (corpus, warnings) = loader::load(&cli.texts);
    for warning in &warnings {
        eprintln!("typetrainer: {warning}");
    }
    if corpus.is_empty() {
        eprintln!("typetrainer: no usable texts found (the built-in corpus should never be empty)");
        process::exit(2);
    }
    if let Some(path) = &cli.stats_lab {
        // Tuning-feed export (plan `practice-stats`, M4): log plus the
        // content of every referenced text, then exit — no terminal.
        let (attempts, history_warning) = persist::load_history(profile);
        if let Some(warning) = history_warning {
            eprintln!("typetrainer: {warning}");
        }
        let export = persist::export_lab(path, &attempts, |id| {
            corpus.find(id).map(|entry| entry.text.clone())
        })?;
        println!(
            "typetrainer: lab feed {} — {} texts, {} attempts",
            export.path.display(),
            export.summary.texts,
            export.summary.attempts
        );
        for id in &export.summary.missing {
            eprintln!("typetrainer: lab feed: text `{id}` is gone, its log lines kept");
        }
        return Ok(());
    }
    // The saved settings, before the first pick, so a returning user starts
    // with the configuration they left (`recommendation.json`, tolerant load).
    // CLI flags seed the source selection per dimension and win over the file
    // for this run — the tab starts where the flags left it and nothing
    // fights it afterwards.
    let (settings, config_warning) = persist::load_settings(profile);
    let mut filter = cli.filter();
    let mut sources = settings.sources;
    if !filter.languages.is_empty() {
        sources.languages.clone_from(&filter.languages);
    }
    if !filter.categories.is_empty() {
        sources.categories.clone_from(&filter.categories);
    }
    sources.apply_to(&mut filter);
    let Some(mut app) = app::App::new(
        corpus,
        filter,
        settings.config,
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
    let (attempts, history_warning) = persist::load_history(profile);
    app.attempts = attempts;
    profile.clone_into(&mut app.profile);
    // The footer has one warning slot, so startup problems are joined.
    app.warning = match (history_warning, config_warning) {
        (Some(log), Some(cfg)) => Some(format!("{log}; {cfg}")),
        (one, other) => one.or(other),
    };
    // Keyboard layout for the recommender ($TYPETRAINER_KEYBOARD or the
    // data-dir file; US-QWERTY fallback), then train the model on the
    // loaded log and index every corpus text.
    let (keyboard, keyboard_warning) = persist::keyboard_profile(profile);
    if let Some(warning) = keyboard_warning {
        eprintln!("typetrainer: {warning}");
    }
    app.set_keyboard(keyboard);
    // ratatui::run installs raw mode + alternate screen, a terminal-restoring
    // panic hook, and restores the terminal on exit.
    ratatui::run(move |terminal| run(terminal, &mut app))
}

fn run(terminal: &mut DefaultTerminal, app: &mut app::App) -> io::Result<()> {
    // The event loop, not the app, remembers what is on disk: the app stays
    // I/O-free. Only criteria and source selection are saved — the trial
    // window comes from `--window-words`.
    let mut saved = app.settings();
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
        app.on_tick(persist::now_unix());
        // Persistence hook: a just-finished trial is appended once; a
        // failed write only warns in the footer and never interrupts.
        if let Some(attempt) = app.take_finished_attempt(persist::now_unix())
            && let Err(err) = persist::append_attempt(&attempt, &app.profile)
        {
            app.warning = Some(format!("history not saved: {err}"));
        }
        // Settings the overlay has just applied are written at once, so
        // a killed process loses nothing; the footer carries any failure.
        let current = app.settings();
        if current != saved {
            saved = current;
            if let Some(note) = persist::save_settings(&saved, &app.profile) {
                app.warning = Some(note);
            }
        }
        if app.should_quit {
            return Ok(());
        }
    }
}
