//! Render tests: draw into a fixed `TestBackend` buffer and assert on the
//! symbols shown (AGENTS.md testing convention for the UI).

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;

use super::*;
use crate::app::tests::corpus_with;
use crate::app::{App, Overlay};

fn app_fixture() -> App {
    let corpus = corpus_with(&[("one", "hello world"), ("two", "second text is longer")]);
    App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::trial::TrialMode::Whole,
        60,
        Some("books/en/one"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture")
}

/// Render `app` into a fixed buffer and return all cell symbols as text.
fn render(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).expect("create TestBackend");
    terminal
        .draw(|frame| draw(frame, app))
        .expect("render into TestBackend");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

#[test]
fn practice_area_shows_the_text() {
    let app = app_fixture();
    assert!(render(&app).contains("hello"));
}

#[test]
fn footer_lists_the_controls() {
    let app = app_fixture();
    let screen = render(&app);
    assert!(screen.contains("tab restart"));
    assert!(screen.contains("f5 filters"));
}

#[test]
fn typing_everything_shows_the_done_banner() {
    let mut app = app_fixture();
    for c in "hello world".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    let screen = render(&app);
    assert!(screen.contains("done"), "{screen}");
    assert!(screen.contains("restart"));
}

#[test]
fn caps_lock_hint_appears_in_footer() {
    let mut app = app_fixture();
    for c in "HEL".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    assert!(render(&app).contains("CAPS"));
}

#[test]
fn help_overlay_lists_the_keys() {
    let mut app = app_fixture();
    app.on_key(KeyCode::F(1).into());
    assert_eq!(app.overlay, Overlay::Help);
    let screen = render(&app);
    assert!(screen.contains("toggle this help"));
    assert!(screen.contains("f4"));
}

#[test]
fn filter_overlay_shows_the_draft_rows() {
    let mut app = app_fixture();
    app.on_key(KeyCode::F(5).into());
    let screen = render(&app);
    assert!(screen.contains("window size: 60 words"));
    assert!(screen.contains("[off] word count low"));
}

/// Fixture builder over one arbitrary text (scrolling regressions).
fn app_on(text: &str) -> App {
    let corpus = corpus_with(&[("t", text)]);
    App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::trial::TrialMode::Whole,
        60,
        Some("books/en/t"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture")
}

fn type_all(app: &mut App, text: &str) {
    for c in text.chars() {
        app.on_key(KeyCode::Char(c).into());
    }
}

#[test]
fn multi_paragraph_text_renders_all_paragraphs() {
    // Regression: non-cursor rows once fed a usize::MAX/2 sentinel into the
    // slice range and panicked the whole TUI on any text with blank lines.
    let app = app_on("aa bb\n\ncc dd\n\nee ff");
    let screen = render(&app);
    assert!(screen.contains("aa bb"), "{screen}");
    assert!(screen.contains("cc dd"), "{screen}");
    assert!(screen.contains("ee ff"), "{screen}");
}

#[test]
fn cursor_on_a_blank_line_renders() {
    let mut app = app_on("ab\n\n\ncd");
    type_all(&mut app, "ab\n");
    let screen = render(&app);
    assert!(screen.contains("cd"), "{screen}");
}

#[test]
fn deep_cursor_in_a_long_line_scrolls_without_panicking() {
    let long = "x ".repeat(200);
    let mut app = app_on(&long);
    type_all(&mut app, &long[..300]);
    let screen = render(&app);
    assert!(screen.contains('x'), "{screen}");
}

#[test]
fn finished_multi_line_run_shows_the_banner() {
    let mut app = app_on("aa bb\n\ncc dd");
    type_all(&mut app, "aa bb\n\ncc dd");
    assert!(render(&app).contains("done"));
}
