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
mod stamp;
mod ui;

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};
use std::{io, process};

use clap::Parser;
use ratatui::DefaultTerminal;
use ratatui::crossterm::ExecutableCommand;
use ratatui::crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::layout::Rect;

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
    // Profile management (plan `profiles`, M5) works on the layout under
    // the data root and never starts the TUI.
    if let Some(command) = &cli.command {
        match command {
            cli::Command::ListProfiles => list_profiles(),
            cli::Command::DeleteProfile { name } => delete_profile(name, cli.force)?,
        }
        return Ok(());
    }
    if cli.reset_history {
        reset_history(profile)?;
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
    // A typo'd explicit profile would silently start a fresh dataset, so
    // ask before the session begins (plan `profiles`, M6). Only the TUI
    // path lands here — the one-shot actions above create nothing — and
    // the default profile is the data dir itself, never "new".
    if let Some(name) = cli.profile.as_deref()
        && name != persist::DEFAULT_PROFILE
    {
        confirm_new_profile(name, cli.force)?;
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
    // The active text set gates the pool from the very first pick (plan
    // `improved-config`): the filter carries its node paths, and every
    // later store change re-mirrors them (`App::sync_gate`).
    filter.set_nodes = settings.sets.active_nodes();
    // `--window-words` seeds the length row's target for this run
    // (round 2 M7: the trial window merged into that row).
    let mut rows = settings.rows;
    if let Some(words) = cli.window_words {
        rows.length.target = (words as f64).clamp(
            typetrainer_core::select::LENGTH_MIN,
            typetrainer_core::select::LENGTH_MAX,
        );
    }
    let Some(mut app) = app::App::new(corpus, filter, rows, cli.trial_mode(), cli.id.as_deref())
    else {
        match cli.id.as_deref() {
            Some(id) => eprintln!("typetrainer: no text matches id `{id}`"),
            None => eprintln!("typetrainer: no text matches the given filters"),
        }
        process::exit(2);
    };
    // The text sets ride in after construction (the gate itself already
    // reached the filter above, plan `improved-config`).
    app.set_sets(settings.sets);
    app.set_profiles(settings.profiles);
    // The viewer's slice map, wherever `v` left it last run (plan
    // `improved-ui` M1); nothing saved is the plain reader.
    app.set_slice_map(settings.slice_map.as_deref());
    let (attempts, history_warning) = persist::load_history(profile);
    app.attempts = attempts;
    // The loop feeds `now` on every tick, but it draws the first frame
    // before the first one: seed the clock so a "last year" view starts
    // with the right window.
    app.now = persist::now_unix();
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

/// `--reset-history`: wipe the selected profile's store, legacy log and
/// backup, reporting what happened.
fn reset_history(profile: &str) -> io::Result<()> {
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
    Ok(())
}

/// The M6 gate for an explicit named profile that has no root yet: the
/// terminal is asked `create it? [y/N]`; without one the profile is
/// created anyway (scripts opted into their name by passing it) and
/// `--force` never asks. Creation itself stays lazy — this only guards
/// the session that would first write it.
fn confirm_new_profile(name: &str, force: bool) -> io::Result<()> {
    let Some(dir) = persist::profile_root_for(name) else {
        return Ok(()); // no data dir at all — nothing to create, as today
    };
    match cli::create_decision(dir.is_dir(), force, io::stdin().is_terminal()) {
        cli::Gate::Proceed => {}
        cli::Gate::CreateQuietly => {
            eprintln!("typetrainer: creating new profile '{name}'");
        }
        cli::Gate::Ask => {
            print!("typetrainer: profile '{name}' does not exist yet — create it? [y/N] ");
            io::stdout().flush()?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            if !cli::answered_yes(Some(&answer)) {
                println!("typetrainer: nothing created");
                process::exit(1);
            }
        }
    }
    Ok(())
}

/// `list-profiles` (plan `profiles`, M5): every profile under the data
/// root with its runs and first/last run day. Read-only — a legacy v1
/// log is reported as zero runs until the app migrates it on next start.
fn list_profiles() {
    let Some(root) = persist::data_dir() else {
        eprintln!(
            "typetrainer: no data dir configured ($TYPETRAINER_ROOT / $XDG_DATA_HOME / $HOME unset)"
        );
        process::exit(2);
    };
    let summaries = persist::profile_summaries(&root);
    println!("typetrainer: profiles under {}", root.display());
    let width = summaries
        .iter()
        .map(|s| s.name.chars().count())
        .max()
        .unwrap_or(0)
        .max("profile".len());
    println!(
        "{:<width$}  {:>5}  {:<10}  {:<10}",
        "profile",
        "runs",
        "first",
        "last",
        width = width
    );
    for s in &summaries {
        println!(
            "{:<width$}  {:>5}  {:<10}  {:<10}",
            s.name,
            s.runs,
            s.first.as_deref().unwrap_or("—"),
            s.last.as_deref().unwrap_or("—"),
            width = width
        );
    }
}

/// `delete-profile <name>` (plan `profiles`, M5): print the profile's
/// summary and path, require typing the name (skipped by `-f`), then
/// remove the profile root. `default` is the data dir itself and stays
/// undeletable — a wipe of it is what `--reset-history` does.
fn delete_profile(name: &str, force: bool) -> io::Result<()> {
    if name == persist::DEFAULT_PROFILE {
        eprintln!(
            "typetrainer: the default profile is the data dir itself and cannot be deleted; \
             use --reset-history to wipe its attempt store"
        );
        process::exit(2);
    }
    let Some(dir) = persist::profile_root_for(name) else {
        eprintln!(
            "typetrainer: no data dir configured ($TYPETRAINER_ROOT / $XDG_DATA_HOME / $HOME unset)"
        );
        process::exit(2);
    };
    if !dir.is_dir() {
        eprintln!("typetrainer: no profile '{name}' at {}", dir.display());
        process::exit(2);
    }
    let summary = persist::profile_summary_at(name, &dir);
    println!(
        "typetrainer: profile '{name}' — {} runs, first {}, last {}",
        summary.runs,
        summary.first.as_deref().unwrap_or("—"),
        summary.last.as_deref().unwrap_or("—"),
    );
    println!("             at {}", dir.display());
    if !force {
        print!(
            "typetrainer: delete the profile and everything under it? type '{name}' to confirm: "
        );
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if !cli::confirm_name(Some(&answer), name) {
            println!("typetrainer: confirmation did not match — nothing deleted");
            process::exit(1);
        }
    }
    std::fs::remove_dir_all(&dir)?;
    println!("typetrainer: deleted profile '{name}' ({})", dir.display());
    Ok(())
}

/// Turns mouse capture on for the session and off again on every exit
/// path — including `return` from the loop — so a panic or a quit never
/// leaves the terminal swallowing the user's clicks. Capture is global;
/// only the Stats tab acts on it (the rest of the app has nothing to
/// click).
struct MouseCapture;

impl MouseCapture {
    fn new() -> Self {
        // A failure here (no mouse support) only costs the Stats tab its
        // clicks, never the session.
        let _ = io::stdout().execute(event::EnableMouseCapture);
        Self
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = io::stdout().execute(event::DisableMouseCapture);
    }
}

fn run(terminal: &mut DefaultTerminal, app: &mut app::App) -> io::Result<()> {
    let _mouse = MouseCapture::new();
    // The event loop, not the app, remembers what is on disk: the app stays
    // I/O-free. Only criteria and source selection are saved — the trial
    // window comes from `--window-words`.
    let mut saved = app.settings();
    // The last frame's area (mouse hits are resolved against the geometry
    // that was actually drawn) and the replay's clock source: `now_unix()`
    // ticks whole seconds, far too coarse for playback.
    let mut area = Rect::default();
    let mut last = Instant::now();
    loop {
        terminal.draw(|frame| {
            area = frame.area();
            ui::draw(frame, app);
        })?;
        // The Texts preview scrolls at the size just drawn (plan
        // `texts-tab`): hand the frame's geometry to the key handler.
        app.viewport = area;

        // 100 ms poll keeps the elapsed/time-left readouts ticking smoothly
        // and a replay frame-fluent enough to read.
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }
                    if key.modifiers.contains(KeyModifiers::CONTROL)
                        && key.code == KeyCode::Char('c')
                    {
                        return Ok(());
                    }
                    app.on_key(key);
                }
                // Presses only: hover and release would repaint on nothing.
                Event::Mouse(mouse)
                    if matches!(
                        mouse.kind,
                        MouseEventKind::Down(MouseButton::Left)
                            | MouseEventKind::ScrollUp
                            | MouseEventKind::ScrollDown
                    ) =>
                {
                    if matches!(mouse.kind, MouseEventKind::Down(_)) {
                        app.on_hit(ui::hit(app, area, (mouse.column, mouse.row)));
                    } else {
                        let up = matches!(mouse.kind, MouseEventKind::ScrollUp);
                        // The wheel follows the pointer: over the Stats
                        // sidebar it scrolls that list, else the usual.
                        ui::stats_wheel(app, area, (mouse.column, mouse.row), up);
                    }
                }
                _ => {}
            }
        }
        app.on_tick(persist::now_unix());
        let now = Instant::now();
        app.on_replay_tick(now.duration_since(last).as_secs_f64());
        last = now;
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
