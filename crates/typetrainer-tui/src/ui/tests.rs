//! Render tests: draw into a fixed `TestBackend` buffer and assert on the
//! symbols and styles shown (AGENTS.md testing convention for the UI).
//! Fixtures must cover multi-paragraph and scrolled content — single-line
//! fixtures once hid a range bug that panicked on every real text.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};

use super::*;
use crate::app::tests::{
    CHAPTER, TWO_SLICES, corpus_with, head_tail_app, mixed_corpus, named_app, replay_of, scope_of,
    stored_attempt,
};
use crate::app::{App, ConfigPage, Layer, Screen, SetCol, SidebarTab};
use crate::ui::theme::{Depth, Theme};

fn app_fixture() -> App {
    app_on("hello world")
}

/// App over one corpus entry with the given text.
fn app_on(text: &str) -> App {
    let corpus = corpus_with(&[("t", text)]);
    App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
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

/// An `Alt` chord — the sidebar's tab and row keys (plan round 5).
fn alt_key(code: KeyCode) -> KeyEvent {
    let mut key = KeyEvent::from(code);
    key.modifiers = KeyModifiers::ALT;
    key
}

/// Render `app` into a fixed buffer and return all cell symbols as text.
fn render(app: &App) -> String {
    buffer(app, 100, 20)
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

/// Like [`render`], but four rows taller — tall enough for a config
/// body under the location headline to keep all of its lines.
fn render_config(app: &App) -> String {
    buffer(app, 100, 24)
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

fn buffer(app: &App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("create TestBackend");
    terminal
        .draw(|frame| draw(frame, app))
        .expect("render into TestBackend");
    terminal.backend().buffer().clone()
}

/// The buffer as trimmed plain text, one entry per row.
fn lines(buf: &Buffer) -> Vec<String> {
    (0..buf.area().height)
        .map(|y| {
            (0..buf.area().width)
                .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn practice_area_shows_the_text() {
    let app = app_fixture();
    assert!(render(&app).contains("hello"));
}

#[test]
fn footer_is_minimal_in_typing_mode() {
    // Typing mode shows only the route out — no F-key clutter.
    let app = app_fixture();
    let screen = render(&app);
    assert!(screen.contains("[esc] menu"), "{screen}");
    assert!(!screen.contains("f2"), "no F-keys in typing mode");
    assert!(!screen.contains("f5"), "no F-keys in typing mode");
}

#[test]
fn the_tab_bar_marks_the_active_tab_and_walks_with_tab() {
    let mut app = app_fixture();
    let rows = lines(&buffer(&app, 100, 20));
    let bar = rows[0].as_str();
    assert!(bar.contains(" practice "), "active tab:\n{bar}");
    assert!(bar.contains("typetrainer"), "the version rides the bar");
    app.on_key(KeyCode::Tab.into());
    assert_eq!(app.screen, Screen::Config);
    let rows = lines(&buffer(&app, 100, 20));
    let bar = rows[0].as_str();
    assert!(bar.contains(" config "), "the highlight moves with the tab");
    app.on_key(KeyCode::BackTab.into());
    assert_eq!(app.screen, Screen::Practice);
}

#[test]
fn typing_is_colored_per_character_and_the_cursor_leads() {
    // 'a' correct -> the ok ink, 'b' hit wrong -> the mistake ink (the expected
    // char is what is shown), bold reversed block on the first untyped char,
    // the text ahead in the faint ink. Asserted against the app's own palette,
    // so the test says nothing about which depth the terminal claimed.
    let mut app = app_on("abcd");
    type_all(&mut app, "ax");
    let buf = buffer(&app, 100, 20);
    let y = 6; // tab bar 1 + stats panel 3 + gauge 1 + practice border 1
    assert_eq!(buf[(1, y)].symbol(), "a");
    assert_eq!(fg(&buf, 1, y), app.theme.ok().fg);
    assert_eq!(buf[(2, y)].symbol(), "b", "wrong char shows expected");
    assert_eq!(fg(&buf, 2, y), app.theme.error().fg);
    assert!(
        buf[(2, y)].style().add_modifier.contains(Modifier::BOLD),
        "a mistake is heavier than plain text"
    );
    let cursor = buf[(3, y)].style();
    assert!(
        cursor
            .add_modifier
            .contains(Modifier::REVERSED | Modifier::BOLD),
        "cursor is the bold reversed block: {cursor:?}"
    );
    assert_eq!(fg(&buf, 4, y), app.theme.faint().fg);
}

/// The foreground a cell was painted with.
fn fg(buf: &Buffer, x: u16, y: u16) -> Option<ratatui::style::Color> {
    buf[(x, y)].style().fg
}

/// The braille dot columns inside one cell, by the pattern bits of their
/// `U+2800` code point: dots 1, 2, 3, 7 on the left, 4, 5, 6, 8 on the
/// right.
const DOTS_LEFT: u32 = 0b0100_0111;
const DOTS_RIGHT: u32 = 0b1011_1000;

/// The replay chart's clock mark (owner hot fixes 2026-12-21, 2026-12-22):
/// the accent's one and only column, made of the graph's **own dots** —
/// braille symbols, never a block painted over empty plot — dotted on
/// **both** dot columns, which is what makes it the whole 2-dots-wide
/// column rather than a shimmering half one. `None` when the accent spreads
/// over a second column or fills a cell whole; with it the count of marked
/// cells and of those that carry dots on both sides.
fn chart_mark(buf: &Buffer, accent: Option<Color>) -> (Option<u16>, usize, usize) {
    let dotted = |x: u16, y: u16| -> Option<u32> {
        (fg(buf, x, y) == accent).then(|| {
            buf[(x, y)]
                .symbol()
                .chars()
                .next()
                .filter(|c| ('\u{2800}'..='\u{28ff}').contains(c))
                .map(|c| c as u32 & 0xff)
        })?
    };
    let mut at = None;
    let (mut cols, mut cells, mut full) = (0, 0, 0);
    for x in 57..140 {
        // A cell of the column that is accent but not dots — a painted
        // block — disqualifies the column as the mark.
        let marked = (3..20)
            .filter(|&y| fg(buf, x, y) == accent)
            .map(|y| dotted(x, y))
            .collect::<Option<Vec<u32>>>();
        if let Some(bits) = marked.filter(|bits| !bits.is_empty()) {
            cols += 1;
            at = Some(x);
            cells += bits.len();
            full += bits
                .iter()
                .filter(|b| **b & DOTS_LEFT != 0 && **b & DOTS_RIGHT != 0)
                .count();
        }
    }
    (if cols == 1 { at } else { None }, cells, full)
}

/// Whether a cell was painted bold — since round 9 the weight alone
/// tells the selected row, with the `▸` mark gone.
fn bold(buf: &Buffer, x: u16, y: u16) -> bool {
    buf[(x, y)].style().add_modifier.contains(Modifier::BOLD)
}

#[test]
fn every_token_in_the_palette_survives_both_depths() {
    // The fallback is part of the design: the same roles have to be drawn on a
    // 16-colour terminal, and none of them may collapse into "no colour" — a
    // token that resolved to `None` would render as whatever came before it.
    let app = app_fixture();
    for depth in [Depth::Truecolour, Depth::Ansi16] {
        let th = Theme::at(depth);
        let roles = [
            th.text(),
            th.muted(),
            th.faint(),
            th.accent(),
            th.ok(),
            th.warn(),
            th.error(),
            th.rule(),
            th.gauge_fill(),
            th.gauge_track(),
            th.chart_speed(),
            th.chart_avg(),
            th.table_date(),
            th.table_tag(),
            th.table_slice(),
            th.value(),
            th.mistake(),
            th.wrong_block(),
        ];
        for role in roles {
            assert!(role.fg.is_some(), "{depth:?}: a role must name a colour");
        }
        assert!(
            th.wrong_block().bg.is_some(),
            "{depth:?}: the wrong-space block needs a background to be seen"
        );
        // The roles that carry meaning stay apart at either depth.
        let apart = [th.ok().fg, th.error().fg, th.warn().fg, th.accent().fg];
        for (i, a) in apart.iter().enumerate() {
            for b in &apart[i + 1..] {
                assert_ne!(a, b, "{depth:?} collides {a:?} with {b:?}");
            }
        }
        // And the two depths really are two palettes, not one table.
        assert_ne!(th.ok().fg, Theme::at(other(depth)).ok().fg);
    }
    // The app's own palette is the one its draws use (nothing re-resolves it).
    assert!(app.theme.ok().fg.is_some());
}

/// The other depth.
fn other(depth: Depth) -> Depth {
    match depth {
        Depth::Truecolour => Depth::Ansi16,
        Depth::Ansi16 => Depth::Truecolour,
    }
}

#[test]
fn a_run_renders_the_same_words_at_both_depths() {
    // The palette may change the ink and nothing else: same symbols, same
    // layout, whether or not the terminal claimed truecolour.
    let mut app = app_on("hello world");
    type_all(&mut app, "hx");
    app.theme = Theme::at(Depth::Truecolour);
    let colour = buffer(&app, 100, 20);
    app.theme = Theme::at(Depth::Ansi16);
    let fallback = buffer(&app, 100, 20);
    // Row 2 is the wpm read-out and the last row the footer's run status:
    // both are derived from the wall clock, so they differ between any two
    // renders. Everywhere else the two depths must paint the same cells with
    // different ink.
    let cells = |buf: &Buffer| -> Vec<(u16, u16, String)> {
        let last = buf.area().height - 1;
        (0..buf.area().height)
            .filter(|&y| y != 2 && y != last)
            .flat_map(|y| (0..buf.area().width).map(move |x| (x, y)))
            .map(|(x, y)| (x, y, buf[(x, y)].symbol().to_owned()))
            .collect()
    };
    assert_eq!(cells(&colour), cells(&fallback), "layout moved");
    let inks = |buf: &Buffer| -> Vec<Option<Color>> {
        (0..buf.area().height)
            .flat_map(|y| (0..buf.area().width).map(move |x| (x, y)))
            .map(|(x, y)| buf[(x, y)].style().fg)
            .collect()
    };
    assert_ne!(inks(&colour), inks(&fallback), "the fallback must repaint");
}

#[test]
fn panel_borders_recede_in_the_rule_ink() {
    // Structure behind content (the M1 finding: screens had no depth): the
    // border line is drawn in the palette's quietest ink, not the default.
    let app = app_fixture();
    let buf = buffer(&app, 100, 20);
    let mut checked = 0;
    for y in 0..buf.area().height {
        for x in 0..buf.area().width {
            let cell = &buf[(x, y)];
            if matches!(cell.symbol(), "╭" | "─" | "│" | "╮" | "╰" | "╯") {
                assert_eq!(cell.style().fg, app.theme.rule().fg, "border ink");
                checked += 1;
            }
        }
    }
    assert!(
        checked > 8,
        "expected several bordered panels, saw {checked}"
    );
}

#[test]
fn long_paragraphs_wrap_at_spaces() {
    let app = app_on(&"alpha bravo ".repeat(30));
    let buf = buffer(&app, 100, 20);
    let rows = lines(&buf);
    let wrapped = rows.iter().filter(|l| l.contains("alpha bravo")).count();
    assert!(wrapped >= 4, "text should span several rows:\n{rows:?}");
    for row in rows.iter().filter(|l| l.contains("alpha")) {
        for fragment in ["al", "alp", "alph", "br", "bra", "brav"] {
            assert!(!row.ends_with(fragment), "row ends mid-word: {row:?}");
        }
    }
}

#[test]
fn long_word_breaks_mid_word_instead_of_panicking() {
    let app = app_on(&format!("s {} ", "x".repeat(300)));
    let buf = buffer(&app, 40, 14);
    let rows = lines(&buf);
    let xs = rows.iter().filter(|l| l.contains('x')).count();
    assert!(
        xs >= 2,
        "long word must wrap across rows, not clip: {rows:?}"
    );
}

#[test]
fn word_bar_shows_only_the_current_word() {
    // Typing across a space must leave the sealed word out of the bar:
    // "hi the" into "hi there" echoes "the", the word being typed now.
    let mut app = app_on("hi there");
    type_all(&mut app, "hi the");
    let buf = buffer(&app, 100, 20);
    let rows = lines(&buf);
    let title = rows
        .iter()
        .position(|l| l.contains("typed"))
        .expect("word bar has a title");
    let content = rows[title + 1].replace(['│', '╭', '╮', '╰', '╯'], "");
    assert_eq!(
        content.trim(),
        "the",
        "bar holds only the current word:\n{rows:?}"
    );
}

/// The word bar's plain text content (the row under its title row).
fn bar_word(app: &App) -> String {
    let rows = lines(&buffer(app, 100, 20));
    let title = rows
        .iter()
        .position(|l| l.contains("typed"))
        .expect("word bar has a title");
    rows[title + 1]
        .replace(['│', '╭', '╮', '╰', '╯'], "")
        .trim()
        .to_owned()
}

#[test]
fn a_wrong_word_still_seals_and_the_footer_counts_the_slip() {
    let mut app = app_on("hi there you");
    type_all(&mut app, "hi therx"); // 'x' misses the final 'e'
    let screen = render(&app);
    assert!(
        screen.contains("1 mistake left"),
        "the footer counts what is open:\n{screen}"
    );
    type_all(&mut app, " ");
    assert_eq!(
        app.session.pos(),
        9,
        "free editing: the space is not refused"
    );
    assert!(bar_word(&app).is_empty(), "the seal closed the word");
    assert!(
        !app.session.is_finished(),
        "the run stays open while the slip is in it"
    );

    // Walk back to the slip and fix it: the bar shows the word coming back.
    for _ in 0..3 {
        app.on_key(KeyCode::Backspace.into());
    }
    assert_eq!(app.session.pos(), 6);
    assert_eq!(bar_word(&app), "the", "the word is editable again");
    assert!(
        !render(&app).contains("mistake left"),
        "nothing is open any more"
    );
    type_all(&mut app, "re you");
    assert!(app.session.is_finished(), "clean at the last cell");
    assert!(render(&app).contains("done"));
}

#[test]
fn one_backspace_brings_a_paragraph_gap_word_back() {
    // Multi-paragraph fixture on purpose: the gap is two newlines and one
    // keystroke, so the bar has to come back from the stroke stack, not from
    // an index computed off the text. The text is longer than the typing so
    // the run is still live while the user walks back.
    let mut app = app_on("one\n\ntwo three");
    type_all(&mut app, "one\ntwo");
    assert!(!app.session.is_finished(), "still typing");
    for _ in 0..3 {
        app.on_key(KeyCode::Backspace.into());
    }
    assert_eq!(app.session.pos(), 5, "back through the typed word");
    assert!(bar_word(&app).is_empty(), "the cursor sits on the gap");
    app.on_key(KeyCode::Backspace.into());
    assert_eq!(
        app.session.pos(),
        3,
        "one key takes the whole paragraph gap back"
    );
    assert_eq!(bar_word(&app), "one");
}

#[test]
fn word_bar_aligns_after_a_paragraph_gap() {
    // One space consumed the "\n\n"; input indices now run ahead of text
    // indices. The 't' of "there" is correct and must not colour red.
    let mut app = app_on("hi\n\nthere");
    type_all(&mut app, "hi t");
    let buf = buffer(&app, 100, 20);
    let rows = lines(&buf);
    let title = rows
        .iter()
        .position(|l| l.contains("typed"))
        .expect("word bar has a title");
    let y = u16::try_from(title + 1).expect("bar row fits u16");
    let x = (0..buf.area().width)
        .find(|&x| buf[(x, y)].symbol() == "t")
        .expect("typed 't' is echoed");
    assert_ne!(
        buf[(x, y)].style().fg,
        app.theme.error().fg,
        "a correct char after a sealed gap stays plain"
    );
}

#[test]
fn word_bar_marks_the_wrong_keystroke_red() {
    // 'x' misses the target 'e': from there on the current word is red.
    let mut app = app_on("hi there");
    type_all(&mut app, "hi thx");
    let buf = buffer(&app, 100, 20);
    let rows = lines(&buf);
    let title = rows
        .iter()
        .position(|l| l.contains("typed"))
        .expect("word bar has a title");
    let y = u16::try_from(title + 1).expect("bar row fits u16");
    let x = (0..buf.area().width)
        .find(|&x| buf[(x, y)].symbol() == "x")
        .expect("typed 'x' is echoed");
    assert_eq!(fg(&buf, x, y), app.theme.error().fg);
    assert!(
        buf[(x, y)].style().add_modifier.contains(Modifier::BOLD),
        "the mistake ink is heavier than the plain text beside it"
    );
}

#[test]
fn a_wrong_space_is_marked_with_a_block_in_the_text() {
    // A wrong space used to be coloured ink on empty paper — invisible. It now
    // wears a glyph on a filled background (`Theme::wrong_block`).
    let mut app = app_on("hi there");
    type_all(&mut app, "hix"); // 'x' where the space between the words sits
    let buf = buffer(&app, 100, 20);
    let y = 6; // tab bar + stats panel + gauge + practice border
    let cell = &buf[(3, y)];
    assert_eq!(cell.symbol(), "×", "the wrong space wears the mark");
    assert_eq!(
        cell.style().bg,
        app.theme.wrong_block().bg,
        "and sits on the mistake background"
    );
}

#[test]
fn a_mistake_sets_the_whole_practice_border_on_fire() {
    // Owner review 2026-12-21: "when in practise and you make a mistake,
    // the whole practise window border should be red, so you cannot miss
    // it" — the whole rule, not one glyph, and it dims again the moment
    // nothing wrong stands behind the cursor.
    let mut app = app_on("aa bb");
    let red = app.theme.error().fg;
    let rule = |buf: &Buffer| -> (usize, usize) {
        let rows = lines(buf);
        let y = rows
            .iter()
            .position(|l| l.contains("╭ practice "))
            .expect("the practice panel's title row");
        let y = u16::try_from(y).expect("row fits u16");
        let painted: Vec<u16> = (0..buf.area().width)
            .filter(|&x| {
                buf[(x, y)]
                    .symbol()
                    .chars()
                    .next()
                    .is_some_and(|c| "─╭╮".contains(c))
            })
            .collect();
        let hot = painted.iter().filter(|&&x| fg(buf, x, y) == red).count();
        (painted.len(), hot)
    };
    let calm = buffer(&app, 60, 14);
    let (painted, hot) = rule(&calm);
    assert!(painted > 40, "the top rule stretches across the panel");
    assert_eq!(hot, 0, "a clean run keeps the quiet rule");
    app.on_key(KeyCode::Char('x').into()); // the wrong first key
    let (painted, hot) = rule(&buffer(&app, 60, 14));
    assert_eq!(hot, painted, "the whole rule burns red under a mistake");
    app.on_key(KeyCode::Backspace.into());
    assert_eq!(
        rule(&buffer(&app, 60, 14)).1,
        0,
        "deleting the key calms it"
    );
    // A mistake *behind* correct text shouts just the same — the border
    // is about what is still wrong, not where the cursor stands.
    type_all(&mut app, "ax");
    assert_eq!(rule(&buffer(&app, 60, 14)).1, painted, "still wrong");
    app.on_key(KeyCode::Backspace.into());
    app.on_key(KeyCode::Char('a').into());
    assert_eq!(
        rule(&buffer(&app, 60, 14)).1,
        0,
        "the fix dims the border again"
    );
}

#[test]
fn a_stray_space_at_a_letter_is_marked_in_the_word_bar() {
    // The mirror case: a space typed where a letter belongs. The bar echoes
    // typed keys, and a coloured empty space would show nothing — the block
    // says "a keystroke was spent here, and it was wrong".
    let mut app = app_on("hi there");
    type_all(&mut app, "hi the "); // a real space where 'r' belongs
    let buf = buffer(&app, 100, 20);
    let rows = lines(&buf);
    let title = rows
        .iter()
        .position(|l| l.contains("typed"))
        .expect("word bar has a title");
    let y = u16::try_from(title + 1).expect("bar row fits u16");
    let x = (0..buf.area().width)
        .find(|&x| buf[(x, y)].symbol() == "×")
        .expect("the wrong space shows as the block mark");
    assert_eq!(
        buf[(x, y)].style().bg,
        app.theme.wrong_block().bg,
        "same block as in the text"
    );
}

#[test]
fn view_scrolls_to_keep_the_cursor_visible() {
    let text = "word ".repeat(120) + "ENDWORD";
    let mut app = app_on(&text);
    type_all(&mut app, &text[..text.len() - 1]);
    let buf = buffer(&app, 100, 16);
    let screen: String = lines(&buf).join("\n");
    assert!(
        screen.contains("ENDWORD"),
        "view must scroll to the cursor:\n{screen}"
    );
}

#[test]
fn typing_everything_shows_the_done_banner() {
    let mut app = app_fixture();
    type_all(&mut app, "hello world");
    let screen = render(&app);
    assert!(screen.contains("done"), "{screen}");
    assert!(screen.contains("enter"), "banner offers enter: {screen}");
    assert!(screen.contains("clean run"), "no misses on a perfect run");
    assert!(screen.contains("speed"), "speed chart present");
    assert!(screen.contains("avg"), "average-wpm line legend: {screen}");
}

#[test]
fn end_screen_lists_misspelled_words_and_avg_line() {
    let mut app = app_fixture(); // "hello world"
    type_all(&mut app, "hx"); // a slip inside "hello"…
    app.on_key(KeyCode::Backspace.into());
    type_all(&mut app, "ello world"); // …fixed, sealed, finished
    let rows = lines(&buffer(&app, 100, 20));
    let screen = rows.join("\n");
    assert!(screen.contains("done"), "{screen}");
    assert!(
        rows.iter().any(|l| l.contains("missed")),
        "miss panel title:\n{screen}"
    );
    assert!(
        rows.iter().any(|l| l.contains("hello")),
        "the slip is listed:\n{screen}"
    );
    assert!(screen.contains("speed"), "{screen}");
    assert!(
        screen.contains("avg") && !screen.contains("5 s avg"),
        "the average is titled, and no legend box floats over the plot:\n{screen}"
    );
    assert!(
        screen.contains("books/en/t · Ada Lovelace · cc0-1.0"),
        "provenance line (id · author · license — the fixture wears all of them now):\n{screen}"
    );
    assert!(
        screen.contains('⠶'),
        "avg line is one row of cell-centred glyphs:\n{screen}"
    );
}

#[test]
fn miss_panel_expands_to_show_every_misspelled_word() {
    let words: Vec<String> = (1..=24).map(|i| format!("w{i:02}")).collect();
    let mut app = app_on(&words.join(" "));
    for word in &words {
        app.on_key(KeyCode::Char('q').into()); // slip on the first char…
        app.on_key(KeyCode::Backspace.into()); // …fixed, then sealed
        type_all(&mut app, word);
        app.on_key(KeyCode::Char(' ').into());
    }
    assert!(app.session.is_finished());
    let screen = render(&app);
    assert!(!screen.contains('+'), "no +N truncation:\n{screen}");
    for w in ["w01", "w12", "w24"] {
        assert!(screen.contains(w), "{w} must be listed:\n{screen}");
    }
}

#[test]
fn the_finished_footer_offers_the_crosslinks() {
    // Plan `improved-ui` M1: the end screen's footer teaches `t` and
    // `s` next to the `enter` that walks on.
    let mut app = app_on("hello world");
    type_all(&mut app, "hello world");
    assert!(app.session.is_finished(), "fixture types clean");
    let screen = render(&app);
    assert!(
        screen.contains("[t] this text") && screen.contains("[s] its stats"),
        "the end screen names its crosslinks:\n{screen}"
    );
    app.on_key(KeyCode::Enter.into()); // on to the next text…
    assert!(!app.session.is_finished(), "a fresh run is live");
    let screen = render(&app);
    assert!(
        !screen.contains("[t] this text"),
        "the hints belong to the end screen only:\n{screen}"
    );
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
fn paused_clock_is_hinted_until_the_first_keystroke() {
    let mut app = app_fixture();
    app.on_key(KeyCode::Char('h').into());
    app.on_key(KeyCode::Esc.into()); // to config — clock pauses
    app.on_key(KeyCode::Esc.into()); // back to typing — still paused
    let screen = render(&app);
    assert!(
        screen.contains("paused"),
        "footer cues the frozen clock:\n{screen}"
    );
    app.on_key(KeyCode::Char('e').into());
    assert!(
        !render(&app).contains("paused"),
        "the first keystroke resumes and clears the cue"
    );
}

#[test]
fn config_tab_shows_the_pages_and_the_focused_page() {
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into());
    assert_eq!(app.screen, Screen::Config);
    let screen = render(&app);
    assert!(
        screen.contains("▸ Recommender") && screen.contains("Text sets"),
        "the page sidebar lists the pages:\n{screen}"
    );
    assert!(screen.contains("length"), "the page's gauges: {screen}");
    assert!(
        screen.contains("set — the named subset the pool is cut through"),
        "the help window names the focused row:\n{screen}"
    );
    assert!(screen.contains("quit"), "lists quit hotkey");
    assert!(!screen.contains("reversed"), "the legend moved to help");
}

#[test]
fn help_tab_is_the_manual_and_opens_from_config() {
    // `?` from config; the legend, editing rules and text sources live here
    // now (root AGENTS.md: user help lives in the app).
    let mut app = app_fixture();
    app.on_key(KeyCode::Esc.into());
    app.on_key(KeyCode::Char('?').into());
    assert_eq!(app.screen, Screen::Help);
    // 57 rows: the whole manual panel (53 content lines since the race
    // colour note joined it, plan `improved-ui` M4) plus the tab bar and
    // footer must fit for the bottom lines to be on screen.
    let screen = lines(&buffer(&app, 100, 58)).join("\n");
    assert!(
        screen.contains("reversed block = cursor"),
        "legend explains the cursor:\n{screen}"
    );
    assert!(
        screen.contains("free editing") && screen.contains("finish"),
        "the manual covers free editing and the finish gate:\n{screen}"
    );
    assert!(
        screen.contains("ewpm = mean"),
        "the stats tab explains its headline:\n{screen}"
    );
    assert!(
        screen.contains("enter — menu · alt — sidebar"),
        "the stats keys are the one line the manual keeps (round 12):\n{screen}"
    );
    assert!(
        screen.contains("tabs in the panel's border"),
        "the sidebar-tab keys are in the manual:\n{screen}"
    );
    assert!(screen.contains("--texts"), "text sources listed:\n{screen}");
    assert!(
        screen.contains("palette"),
        "the frame says which palette it got:\n{screen}"
    );
}

#[test]
fn the_recommender_page_lists_the_five_criteria() {
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into()); // to config — home page
    let screen = render(&app);
    assert!(screen.contains("length"), "{screen}");
    assert!(screen.contains("difficulty"), "{screen}");
    assert!(screen.contains("measured"), "{screen}");
    assert!(screen.contains("preference"), "{screen}");
    assert!(screen.contains("off"), "{screen}");
    assert!(screen.contains("60 words"), "{screen}");
    assert!(screen.contains("Recommender options"), "{screen}");
    assert!(
        screen.contains("▸ set"),
        "cursor starts on the set row: {screen}"
    );
}

#[test]
fn reco_rows_are_gauges_needle_and_stops() {
    // M4: every row can be read as a shape — two needles (length,
    // difficulty), weight ladders filled to the active stop, words carrying
    // the same values for any terminal.
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into());
    let screen = render_config(&app);
    assert_eq!(
        screen.matches('┼').count(),
        2,
        "one needle per targeted row:\n{screen}"
    );
    assert!(screen.contains("▰▰▱▱ preference"), "{screen}");
    assert!(screen.contains("▱▱▱▱ off"), "{screen}");
    // The top of the ladder lights every segment — nothing is unreachable.
    app.draft.rows.novelty.weight = Weight::Requirement;
    let screen = render_config(&app);
    assert!(screen.contains("▰▰▰▰ requirement"), "{screen}");
}

#[test]
fn reco_footer_and_help_follow_the_selection() {
    // The footer names the keys that work (owner request, 2026-12-17);
    // the help window under the body always names the row the cursor
    // rests on — and swaps to the edit keys once `enter` selects it
    // (plan `improved-config`). Round 2 M8: the cursor opens on the set
    // row, so the walk starts there.
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into());
    let screen = render(&app);
    assert!(screen.contains("[←→] cycle set"), "{screen}");
    assert!(screen.contains("[esc] apply · back"), "{screen}");
    assert!(screen.contains("[alt-↑↓] pages"), "{screen}");
    assert!(
        screen.contains("set — the named subset the pool is cut through"),
        "the help window names the row under the cursor:\n{screen}"
    );
    app.on_key(KeyCode::Down.into()); // set row -> length row
    let screen = render(&app);
    assert!(screen.contains("[↑↓] row"), "{screen}");
    assert!(screen.contains("[enter] select"), "{screen}");
    assert!(
        screen.contains("length — the slice length the pick reaches for"),
        "{screen}"
    );
    app.on_key(KeyCode::Enter.into()); // select the length row
    let screen = render(&app);
    assert!(
        screen.contains("length — the slice length the pick reaches for"),
        "{screen}"
    );
    assert!(screen.contains("selected — enter deselects"), "{screen}");
    assert!(screen.contains("[enter] deselect"), "{screen}");
    assert!(screen.contains("[←→] words"), "{screen}");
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
    // One newline keystroke writes the whole paragraph gap, so the next key is
    // already the 'c'.
    type_all(&mut app, "aa bb\ncc dd");
    assert!(render(&app).contains("done"));
}

#[test]
fn a_timed_run_shows_its_leftovers_on_the_result_screen() {
    // Owner ruling 2026-12-18: a time trial may end with mistakes — the
    // clock is the mode — but the result screen must name what was left
    // unfixed. The 0 s fixture expires on the first tick.
    let corpus = corpus_with(&[("t", "hello world")]);
    let mut app = App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::TimeTrial { secs: 0 },
        Some("books/en/t"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture");
    app.on_key(KeyCode::Char('x').into()); // wrong at 'h'
    app.on_key(KeyCode::Char('e').into());
    app.on_tick(1000);
    assert!(
        app.session.is_finished() && app.session.is_early_finish(),
        "the tick expired the run"
    );
    let screen = render(&app);
    assert!(screen.contains("time!"), "{screen}");
    assert!(screen.contains("1 mistake unfixed"), "{screen}");
}

#[test]
fn a_clean_finish_names_no_leftovers() {
    let mut app = app_on("hello world");
    type_all(&mut app, "hello world");
    let screen = render(&app);
    assert!(screen.contains("done"), "{screen}");
    assert!(!screen.contains("unfixed"), "{screen}");
}

#[test]
fn empty_text_renders_without_panicking() {
    // The corpus refuses empty texts, so force the edge case directly.
    let mut app = app_on("x");
    app.session = typetrainer_core::engine::Session::new("");
    let buf = buffer(&app, 60, 10);
    let screen: String = lines(&buf).join("\n");
    assert!(screen.contains("practice"), "{screen}");
}

#[test]
fn footer_shows_a_pending_store_warning() {
    let mut app = app_fixture();
    app.warning = Some("history not saved: disk on fire".to_owned());
    let screen = render(&app);
    assert!(
        screen.contains("history not saved: disk on fire"),
        "footer must surface the warning"
    );
}

#[test]
fn the_manual_reports_the_history_store() {
    // The store line left the config tab with plan `improved-config`;
    // the manual carries it, and a pending load warning shows in the
    // footer of every tab. (Height grew with the escape-strip section.)
    let mut app = app_fixture();
    app.screen = Screen::Help;
    let screen = lines(&buffer(&app, 100, 58)).join("\n");
    assert!(screen.contains("history: 0 attempts"), "{screen}");
    app.warning = Some("history: 2 lines skipped".to_owned());
    let screen = lines(&buffer(&app, 100, 58)).join("\n");
    assert!(screen.contains("history: 2 lines skipped"), "{screen}");
}

#[test]
fn a_non_default_profile_names_itself_in_the_manual() {
    // The default profile renders exactly as before (plan `profiles`);
    // only a named one inserts `profile <name> · ` before the path. The
    // store line left the config tab with plan `improved-config`.
    let mut app = app_fixture();
    app.screen = Screen::Help;
    let screen = lines(&buffer(&app, 100, 58)).join("\n");
    assert!(
        !screen.contains("attempts · profile"),
        "the default profile must not change the line: {screen}"
    );
    app.profile = "rust-drill".to_owned();
    let screen = lines(&buffer(&app, 100, 58)).join("\n");
    assert!(
        screen.contains("history: 0 attempts · profile rust-drill ·"),
        "the manual must say which dataset the run touches: {screen}"
    );
}

/// App on a multi-paragraph text with a 32-attempt log spread over the last
/// year in two languages (one miss logged too), sitting on the stats tab.
/// Multi-paragraph and a spread-out log on purpose: single-screen fixtures
/// once hid a range panic, and a log inside one hour hides a chart that
/// plots nothing.
fn stats_app() -> App {
    const DAY: i64 = 86_400;
    let now = 2_000_000_000;
    let mut app = app_on("aa bb\n\ncc dd\n\nee ff");
    app.attempts = (0..30)
        .map(|i| {
            stored_attempt(
                "books/en/t",
                now - (31 - i) * 10 * DAY,
                30.0 + i as f64,
                Vec::new(),
            )
        })
        .collect();
    app.attempts.push(stored_attempt(
        "books/cs/dva",
        now - 2 * DAY,
        20.0,
        vec![typetrainer_stats::history::KeyRecord::wrong(1.0, 1, 'x')],
    ));
    app.attempts
        .push(stored_attempt("songs/en/u", now - DAY, 44.0, Vec::new()));
    app.now = now;
    app.screen = Screen::Stats;
    app
}

#[test]
fn stats_tab_shows_the_headline_and_the_languages() {
    let app = stats_app();
    let screen = render(&app);
    assert!(screen.contains("EWPM"), "headline:\n{screen}");
    assert!(
        screen.contains("» Statistics"),
        "the location bar starts at the lang tab:\n{screen}"
    );
    assert!(
        screen.contains("· 31 runs"),
        "the stats line counts the scope (the first row leads it):\n{screen}"
    );
    let buf = buffer(&app, 100, 26);
    assert!(
        bold(&buf, 3, 6),
        "the first row leads the view, arrow and all:\n{screen}"
    );
    assert!(
        screen.contains("cs") && screen.contains("en"),
        "both languages, with counts:\n{screen}"
    );
    assert!(screen.contains("year"), "chart panel:\n{screen}");
    assert!(screen.contains("runs"), "run list panel:\n{screen}");
    assert!(
        !screen.contains("no attempts recorded yet"),
        "a logged-in user is not told to log in:\n{screen}"
    );
}

#[test]
fn stats_tab_keys_walk_the_language_and_the_runs() {
    let mut app = stats_app();
    // The Lang tab lists languages most-run first: the fixture is all
    // English but one Czech run, and round 10 has no `all` row — the
    // busiest language leads. `Alt+↑/↓` walk the rows (round 5).
    assert_eq!(scope_of(&app), "en", "the first row scopes the view");
    let buf = buffer(&app, 100, 26);
    assert!(bold(&buf, 3, 6), "the selected row is bold");
    app.on_key(alt_key(KeyCode::Down));
    assert_eq!(scope_of(&app), "cs", "the one-run language comes last");
    let buf = buffer(&app, 100, 26);
    assert!(bold(&buf, 3, 7), "the weight follows the row");
    app.on_key(alt_key(KeyCode::Up));
    assert_eq!(scope_of(&app), "en");
    app.on_key(KeyCode::PageDown.into());
    assert_eq!(app.stats_selected, 10, "plain arrows walk the runs");
    app.on_key(KeyCode::End.into());
    assert_eq!(app.stats_selected, 30, "clamped to the last run");
    app.on_key(KeyCode::Char('l').into());
    assert_eq!(app.sidebar_tab, SidebarTab::Type, "`l` opens the tabs");
    assert_eq!(
        scope_of(&app),
        "books",
        "the tab opens scoped to its first row"
    );
    assert_eq!(app.stats_selected, 0, "a new tab starts at its top");
    app.on_key(alt_key(KeyCode::Right));
    assert_eq!(app.type_level(), 1, "`alt+→` descends into the kind");
    assert_eq!(scope_of(&app), "en", "the kind's languages lead the view");
    app.on_key(KeyCode::Down.into());
    assert_eq!(app.stats_selected, 1, "the run highlight walks the list");
    app.on_key(alt_key(KeyCode::Left));
    assert_eq!(app.type_level(), 0, "`alt+←` steps back up a level");
    app.on_key(alt_key(KeyCode::Left));
    assert_eq!(
        app.sidebar_tab,
        SidebarTab::Type,
        "`alt+←` never switches the tabs (round 11)"
    );
    assert_eq!(
        scope_of(&app),
        "all",
        "at the root it steps out to all runs"
    );
    app.on_key(alt_key(KeyCode::Right));
    assert_eq!(
        scope_of(&app),
        "books",
        "and the all runs entry steps back in"
    );
    app.on_key(KeyCode::Left.into());
    assert_eq!(app.sidebar_tab, SidebarTab::Lang, "plain left hops the tab");
    assert_eq!(scope_of(&app), "en");
    app.on_key(KeyCode::Esc.into());
    assert_eq!(
        scope_of(&app),
        "all",
        "esc at the root steps out to all runs"
    );
    app.on_key(KeyCode::Esc.into());
    assert_eq!(app.screen, Screen::Practice, "esc is back to typing");
}

#[test]
fn stats_tab_charts_the_year_of_runs() {
    let app = stats_app();
    let screen = render(&app);
    assert!(screen.contains(" year "), "the chart panel:\n{screen}");
    assert!(
        screen.contains(" English · 31 runs · year "),
        "the caption names the dots' scope, count and window:\n{screen}"
    );
    assert!(
        !screen.contains("dots are runs"),
        "the old legend is gone:\n{screen}"
    );
    let (_, (from, until)) = app.stats_window();
    assert!(
        screen.contains(&crate::stamp::day(from)) && screen.contains(&crate::stamp::day(until)),
        "the x axis names its two edge dates, both with the year:\n{screen}"
    );
    let dots = screen.chars().filter(|c| *c == '·').count();
    assert!(
        dots > 25
            && !screen
                .chars()
                .any(|c| ('\u{2800}'..='\u{28ff}').contains(&c)),
        "the plot is painted of middot dots, no braille left:\n{screen}"
    );
}

#[test]
fn stats_year_chart_plots_only_its_own_window() {
    let mut app = stats_app();
    // One run 400 days back: it still counts in the headline, but there
    // is no room for it on a year-wide axis.
    app.attempts.push(stored_attempt(
        "books/en/old",
        app.now - 400 * 86_400,
        90.0,
        Vec::new(),
    ));
    let screen = render(&app);
    assert!(
        screen.contains(" English · 31 runs · year "),
        "the ancient run is outside the chart's window:\n{screen}"
    );
}

#[test]
fn stats_year_chart_is_friendly_when_the_year_is_empty() {
    let mut app = stats_app();
    app.now += 400 * 86_400; // the clock moved on, the log did not
    let screen = render(&app);
    assert!(screen.contains("no runs in this window"), "{screen}");
    assert!(
        screen.contains("EWPM 46"),
        "the headline still averages the whole scope:\n{screen}"
    );
}

#[test]
fn stats_chart_stretches_its_axis_to_young_data() {
    let mut app = stats_app();
    app.attempts.clear();
    app.attempts.push(stored_attempt(
        "songs/en/fresh",
        app.now - 3 * 3_600,
        38.0,
        Vec::new(),
    ));
    let screen = render(&app);
    assert!(
        screen.contains(" day "),
        "a fresh log charts its day:\n{screen}"
    );
    assert!(
        !screen.contains("−12m") && screen.contains(&crate::stamp::stamp(app.now)),
        "the year ladder retires; the edge dates carry the clock:\n{screen}"
    );
    // The caption carries exactly two `·`; a third means the field drew
    // its dot inside the stretched plot.
    assert!(
        screen.chars().filter(|&c| c == '·').count() > 2,
        "the dots still land inside the stretched plot:\n{screen}"
    );
}

#[test]
fn stats_tab_on_an_empty_log_is_friendly() {
    let mut app = app_fixture();
    app.screen = Screen::Stats;
    let screen = render(&app);
    assert!(screen.contains("no attempts recorded yet"), "{screen}");
    assert!(screen.contains("EWPM —"), "no runs, no number:\n{screen}");
    app.on_key(KeyCode::End.into());
    assert_eq!(app.stats_selected, 0, "nothing to select");
    app.on_key(alt_key(KeyCode::Down));
    assert_eq!(
        scope_of(&app),
        "all",
        "a fresh log has only the `all` row to stand on"
    );
    app.on_key(KeyCode::Char('l').into());
    assert_eq!(app.sidebar_tab, SidebarTab::Type, "the tabs still work");
    app.on_key(KeyCode::Char('h').into());
    assert_eq!(app.sidebar_tab, SidebarTab::Lang, "and step back");
}

#[test]
fn results_screen_shows_the_personal_best_delta() {
    let mut app = app_on("hello world");
    app.attempts
        .push(stored_attempt("books/en/t", 10, 1e12, Vec::new()));
    type_all(&mut app, "hello world");
    app.take_finished_attempt(2_000);
    let screen = render(&app);
    assert!(screen.contains("best 1000000000000.0 wpm"), "{screen}");
    assert!(screen.contains("this run"), "delta shown:\n{screen}");
}

#[test]
fn results_screen_celebrates_a_new_personal_best() {
    let mut app = app_on("hello world");
    type_all(&mut app, "hello world");
    app.take_finished_attempt(2_000);
    let screen = render(&app);
    assert!(screen.contains("personal best"), "{screen}");
}

/// A finished run whose trial came from the recommender.
fn why_app() -> App {
    let mut app = app_on("aa bb\n\ncc dd\n\nee ff");
    app.why = Some(crate::app::WhyLine {
        factor: "weaknesses",
        kind: typetrainer_core::corpus::Kind::Prose,
        rank: 2,
        of: 40,
        start: 10,
        len: 5,
    });
    type_all(&mut app, "aa bb\ncc dd\nee ff");
    app
}

#[test]
fn results_screen_shows_the_why_line() {
    let app = why_app();
    let screen = render(&app);
    assert!(screen.contains("why"), "{screen}");
    assert!(
        screen.contains("weaknesses · rank 2/40 · chars 10–15"),
        "the recommender explains the pick:\n{screen}"
    );
}

#[test]
fn results_screen_omits_the_why_line_without_a_story() {
    let mut app = app_on("hello world");
    type_all(&mut app, "hello world");
    let screen = render(&app);
    assert!(screen.contains("done"), "{screen}");
    assert!(
        !screen.contains("rank "),
        "no why line when nothing explained the pick:\n{screen}"
    );
}

#[test]
fn config_screen_shows_the_weighted_criteria() {
    let mut app = app_fixture();
    app.screen = Screen::Config;
    app.seed_draft();
    let screen = lines(&buffer(&app, 100, 30)).join("\n");
    assert!(
        screen.contains("▰▰▱▱ preference"),
        "the two rows the default profile lights:\n{screen}"
    );
    assert!(
        screen.contains("» Config > Recommender"),
        "the location bar names the tab and the page:\n{screen}"
    );
    assert!(
        screen.contains("profile unsaved · set default"),
        "the headline names the working profile and its gate:\n{screen}"
    );
    assert!(!screen.contains("weakness drive"), "g is gone: {screen}");
}

#[test]
fn practice_title_marks_a_sliced_trial() {
    let mut app = app_on("aa bb\n\ncc dd\n\nee ff");
    app.trial.start = 10; // pretend the recommender cut this passage
    let screen = render(&app);
    assert!(
        screen.contains("·10–29"),
        "slice range in the title:\n{screen}"
    );
}

/// App over two `books/en` texts — enough for the filter counts to read `2`.
fn sources_app() -> App {
    App::with_rng(
        corpus_with(&[("one", "hello world"), ("two", "again hello")]),
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("books/en/one"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture")
}

/// Park the app on the config tab, its draft re-seeded — the way
/// `goto` leaves it, without the key travel (plan `improved-config`).
fn open_config(app: &mut App) {
    app.screen = Screen::Config;
    app.seed_draft();
}

/// Walk the Recommender panel's cursor from the set row onto the
/// filters header, open the fold and step *into* the types list
/// (round 2 M8: the filters are panel rows; round 3 M10: behind a
/// dropdown; M11: `enter` lands inside the lists).
fn onto_types(app: &mut App) {
    open_config(app);
    for _ in 0..super::super::app::Draft::FILTERS {
        app.on_key(KeyCode::Down.into());
    }
    app.on_key(KeyCode::Enter.into()); // open the filters, into the types
}

/// The one-panel's rows need a taller canvas than the old `render`
/// default; the body gives way first on a short terminal.
fn wide(app: &App) -> String {
    lines(&buffer(app, 100, 30)).join("\n")
}

#[test]
fn the_page_opens_as_one_panel_with_set_sliders_and_filters() {
    // Round 2 M8: the `p` walk is gone — set, criteria and the filters
    // are rows of the same panel. Round 3 M10: the filter lists fold
    // behind the filters header, which `enter` opens. The panel is
    // taller now, so the fixture canvas grows with it.
    let mut app = app_fixture();
    open_config(&mut app);
    let screen = lines(&buffer(&app, 100, 30)).join("\n");
    assert!(screen.contains("Recommender"), "{screen}");
    assert!(
        screen.contains("▸ set"),
        "the gate row heads the panel: {screen}"
    );
    assert!(
        screen.contains("filters"),
        "the folded filters row: {screen}"
    );
    assert!(
        screen.contains("all texts"),
        "its summary reads while both lists are empty: {screen}"
    );
    assert!(
        !screen.contains("languages"),
        "the filter lists hide until opened: {screen}"
    );
    assert!(!screen.contains("[p] sources"), "`p` is gone: {screen}");
}

#[test]
fn enter_on_the_filters_header_opens_the_lists() {
    let mut app = sources_app();
    open_config(&mut app);
    for _ in 0..super::super::app::Draft::FILTERS {
        app.on_key(KeyCode::Down.into());
    }
    app.on_key(KeyCode::Enter.into()); // opens the fold, stepping inside
    let screen = wide(&app);
    assert!(app.draft.filters_in, "enter steps into the lists");
    assert!(screen.contains("types"), "the lists show: {screen}");
    assert!(screen.contains("languages"), "{screen}");
    // `←` steps back out to the header, which now carries the cursor
    // and names the way shut in the footer.
    app.on_key(KeyCode::Left.into());
    let screen = wide(&app);
    assert!(!app.draft.filters_in, "← steps out");
    assert!(app.draft.filters_open, "stepping out keeps the fold open");
    assert!(
        screen.contains("▸ filters"),
        "the cursor rests on the header: {screen}"
    );
    assert!(
        screen.contains("[enter] close filters"),
        "the footer names the way shut: {screen}"
    );
}

#[test]
fn the_filter_lists_render_with_counts_and_the_pool_readout() {
    let mut app = sources_app();
    onto_types(&mut app);
    let screen = wide(&app);
    assert!(
        screen.contains("Recommender options"),
        "the panel names its category: {screen}"
    );
    assert!(
        screen.contains("types") && screen.contains("languages"),
        "list headings: {screen}"
    );
    assert!(screen.contains("en 2"), "tallied value: {screen}");
    assert!(screen.contains("books 2"), "tallied value: {screen}");
    assert!(screen.contains("2 of 2 texts"), "readout: {screen}");
    assert!(
        screen.contains("▸ books 2"),
        "the cursor marks the list's first value: {screen}"
    );
    assert!(screen.contains("[space]"), "footer keys: {screen}");
    assert!(screen.contains("[a]"), "footer keys: {screen}");
}

#[test]
fn a_lit_value_gets_brackets_and_the_readout_shrinks() {
    let mut app = App::with_rng(
        crate::app::tests::mixed_corpus(),
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("books/en/one"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture");
    onto_types(&mut app);
    app.on_key(KeyCode::Char(' ').into()); // `songs` on: leaves its three texts
    let screen = wide(&app);
    assert!(
        screen.contains("▸ [songs 3]"),
        "lit value under the cursor: {screen}"
    );
    assert!(screen.contains("3 of 5 texts"), "readout: {screen}");
    assert!(
        screen.contains("empty list offers all"),
        "the escape hatch is named on screen: {screen}"
    );
}

#[test]
fn the_config_tab_footer_names_the_profile_keys() {
    // Round 2 M8: `p` walked panels; the one panel answers `s`/`l`,
    // which save and load the working profile.
    let mut app = app_fixture();
    open_config(&mut app);
    let screen = lines(&buffer(&app, 100, 30)).join("\n");
    assert!(
        screen.contains("[s] save") && screen.contains("[l] load"),
        "the profile keys sit in the footer: {screen}"
    );
    assert!(!screen.contains("[p] sources"), "`p` is gone: {screen}");
}

#[test]
fn the_manual_covers_the_single_panel() {
    let mut app = app_fixture();
    app.screen = Screen::Help;
    let screen = lines(&buffer(&app, 100, 32)).join("\n");
    assert!(
        screen.contains("enter opens the type & language lists"),
        "the in-app manual is the only user documentation: {screen}"
    );
    assert!(screen.contains("l manages saved ones"), "{screen}");
    assert!(screen.contains("r renames · d deletes"), "{screen}");
}

#[test]
fn the_why_line_names_the_kind_when_the_pool_mixes() {
    let mut app = App::with_rng(
        crate::app::tests::kinds_corpus(),
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("algorithms/c/sort"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture");
    assert!(app.pool_mixed(), "the fixture pools prose with code");
    app.why = Some(crate::app::WhyLine {
        factor: "weaknesses",
        kind: typetrainer_core::corpus::Kind::Code,
        rank: 3,
        of: 5,
        start: 0,
        len: 5,
    });
    type_all(&mut app, "if a less b then swap");
    let screen = render(&app);
    assert!(
        screen.contains("code · weaknesses · rank 3/5 · chars 0–5"),
        "the ranking kind is named in a mixed pool:\n{screen}"
    );
}

#[test]
fn the_recommender_headline_names_the_profile_and_its_set() {
    // Round 2 M8: the page works on a named profile — the headline says
    // which one and which set gates it. A save names it; an edit after
    // that makes it unsaved again.
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into());
    let screen = buffer(&app, 100, 30)
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<Vec<_>>()
        .join("");
    assert!(
        screen.contains("profile unsaved · set default"),
        "a fresh start is an unsaved profile on the open pool:\n{screen}"
    );
    app.profile_name = Some("focus".to_owned());
    let screen = buffer(&app, 100, 30)
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<Vec<_>>()
        .join("");
    assert!(
        screen.contains("profile focus · set default"),
        "a loaded or saved profile is named:\n{screen}"
    );
    // An edit, committed on the way out, costs the saved name.
    app.on_key(KeyCode::Down.into()); // set row -> length row
    app.on_key(KeyCode::Enter.into()); // select: off -> preference
    app.on_key(KeyCode::Esc.into()); // apply and leave
    assert_eq!(app.profile_name, None, "the edit left the saved name");
    app.on_key(KeyCode::Tab.into()); // back onto the page
    let screen = buffer(&app, 100, 30)
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<Vec<_>>()
        .join("");
    assert!(
        screen.contains("profile unsaved · set default"),
        "the headline reads the edit back as unsaved:\n{screen}"
    );
}

/// A saved profile standing in for the dialog tests.
fn saved_profile(name: &str, set: &str) -> typetrainer_core::select::Profile {
    typetrainer_core::select::Profile {
        name: name.to_owned(),
        set: set.to_owned(),
        rows: typetrainer_core::select::RowSet::default(),
        filters: typetrainer_core::select::Sources::default(),
    }
}

#[test]
fn the_save_dialog_shows_the_name_and_the_overwrite_question() {
    let mut app = app_fixture();
    app.on_key(KeyCode::Tab.into());
    app.on_key(KeyCode::Char('s').into());
    let screen = render(&app);
    assert!(screen.contains("save profile"), "dialog title: {screen}");
    assert!(screen.contains("name:"), "the typed field: {screen}");
    assert!(
        screen.contains("[enter] save"),
        "the footer follows: {screen}"
    );
    for c in "deep".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    let screen = render(&app);
    assert!(
        screen.contains("deep_"),
        "the name rides the field: {screen}"
    );
    // A taken name asks once before overwriting.
    app.profiles.push(saved_profile("deep", "default"));
    app.on_key(KeyCode::Enter.into());
    assert!(matches!(app.overlay, Overlay::ProfileSave { .. }));
    let screen = render(&app);
    assert!(
        screen.contains("is saved already") && screen.contains("enter overwrites"),
        "the overwrite question: {screen}"
    );
}

#[test]
fn the_load_dialog_lists_the_saved_profiles_with_their_gates() {
    let mut app = app_fixture();
    app.profiles.push(saved_profile("deep", "winter"));
    app.profiles.push(saved_profile("light", "default"));
    app.on_key(KeyCode::Tab.into());
    app.on_key(KeyCode::Char('l').into());
    let screen = render(&app);
    assert!(screen.contains(" profiles "), "dialog title: {screen}");
    assert!(
        screen.contains("▸ deep"),
        "cursor on the first row: {screen}"
    );
    assert!(
        screen.contains("· set winter"),
        "each row names its gate: {screen}"
    );
    assert!(
        screen.contains("light"),
        "every profile is listed: {screen}"
    );
    assert!(
        screen.contains("[enter] load") && screen.contains("[r] rename"),
        "the manager's keys sit in the footer: {screen}"
    );
    assert!(
        screen.contains("r renames · d deletes"),
        "and under the list: {screen}"
    );
    app.on_key(KeyCode::Down.into());
    let screen = render(&app);
    assert!(
        screen.contains("▸ light"),
        "the list cursor walks: {screen}"
    );
}

#[test]
fn the_profile_manager_renders_the_rename_input() {
    // Round 3 M10: `r` opens an inline rename under the list, its keys
    // named both in the dialog and in the footer.
    let mut app = app_fixture();
    app.profiles.push(saved_profile("deep", "winter"));
    app.on_key(KeyCode::Tab.into());
    app.on_key(KeyCode::Char('l').into());
    app.on_key(KeyCode::Char('r').into());
    let screen = render(&app);
    assert!(
        screen.contains("rename: deep_"),
        "the input pre-types the old name: {screen}"
    );
    assert!(
        screen.contains("esc cancels the rename"),
        "the dialog names its keys: {screen}"
    );
    assert!(screen.contains("[enter] accept"), "footer: {screen}");
}

#[test]
fn stats_run_list_shows_every_run_newest_first() {
    let mut app = stats_app();
    // Round 10 opens scoped to the first row; a step back releases it so
    // the list really shows *every* run. Wide canvas: the round-3 row is
    // a table with its columns, and the 40-wide selector leaves room for
    // it only on a wide terminal.
    app.on_key(alt_key(KeyCode::Left));
    let screen = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(
        screen.contains(" 32 runs "),
        "the count rides the border:\n{screen}"
    );
    assert!(
        screen.contains("▸ 2033-05-17 03:33"),
        "newest first, with the year and the arrow:\n{screen}"
    );
    for column in [
        "date", "lang", "kind", "text", "mode", "slice", "wpm", "acc",
    ] {
        assert!(
            screen.contains(column),
            "the heading names {column}:\n{screen}"
        );
    }
    assert!(screen.contains("songs"), "the kind column:\n{screen}");
    assert!(screen.contains("whole"), "the mode column:\n{screen}");
    assert!(screen.contains("0-11"), "the slice column:\n{screen}");
    assert!(
        screen.contains("44.0 "),
        "the newest run's speed:\n{screen}"
    );
    assert!(screen.contains("90.0%"), "the accuracy column:\n{screen}");
}

#[test]
fn the_selector_counts_stand_in_one_right_aligned_column() {
    let app = stats_app();
    let buf = buffer(&app, 100, 26);
    // The selector panel is 40 wide: a mark, a space, a label padded to
    // 32, and the count flush with the right edge — so every count's
    // last digit sits on the same column (round 4). Round 10 dropped the
    // `all` row: the `en` row leads at y 6, `cs` sits right under it.
    assert_eq!(
        buf[(38, 6)].symbol(),
        "1",
        "the `en` row's 31 ends at the panel's right edge"
    );
    assert_eq!(buf[(37, 6)].symbol(), "3");
    assert_eq!(
        buf[(38, 7)].symbol(),
        "1",
        "the `cs` row's single digit shares the column"
    );
    assert_eq!(buf[(37, 7)].symbol(), " ", "and nothing spills to its left");
}

#[test]
fn the_text_column_fills_the_rest_of_the_row() {
    let mut app = stats_app();
    app.attempts.push(stored_attempt(
        "books/en/a-story-about-the-night-castle-and-its-moonlight",
        2_000_000_000,
        61.0,
        Vec::new(),
    ));
    let screen = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(
        screen.contains("night-castl…"),
        "a long title reaches deep into the row before the ellipsis:\n{screen}"
    );
    // Byte offsets would lie (`…` is multibyte): compare columns
    // as character counts.
    let whole_at = |needle: &str| {
        screen
            .lines()
            .find(|line| line.contains(needle))
            .map(|line| {
                line[..line.find(" whole ").expect("the mode column")]
                    .chars()
                    .count()
            })
    };
    let long = whole_at("61.0 ").expect("the long row is on screen");
    let short = whole_at("44.0 ").expect("the short row is on screen");
    assert_eq!(
        long, short,
        "the fixed columns hold their place behind any title"
    );
    assert!(
        long > 45,
        "the text column outgrew the old 12 cells:\n{screen}"
    );
}

#[test]
fn the_runs_columns_wear_quiet_colour_accents() {
    let mut app = stats_app();
    app.theme = Theme::at(Depth::Truecolour);
    let buf = buffer(&app, 140, 26);
    // The panel starts at x 40; its first row is y 17 (active), the next
    // y 18. Column starts inside the row: date 3, lang 60, kind 65, mode
    // 110, slice 117, acc's last cell 137.
    assert_eq!(
        fg(&buf, 43, 17),
        app.theme.accent().fg,
        "the active row's date keeps the accent"
    );
    assert_eq!(
        fg(&buf, 43, 18),
        app.theme.table_date().fg,
        "inactive dates wear the soft blue, not grey"
    );
    assert_eq!(
        fg(&buf, 60, 18),
        Some(app.theme.tint("en")),
        "the language wears its own hue (round 10)"
    );
    assert_eq!(
        fg(&buf, 65, 18),
        Some(app.theme.tint("books")),
        "and so does the kind"
    );
    assert_eq!(
        fg(&buf, 117, 18),
        app.theme.table_slice().fg,
        "slice in dusty rose"
    );
    assert_eq!(fg(&buf, 110, 18), app.theme.muted().fg, "mode stays grey");
    // The measured columns ride the scope's red▸green gradient (round
    // 10). Every fixture accuracy is equal, so the zero-spread rule
    // grades them all at the good end; the 59-wpm row is the scope's
    // fastest too.
    assert_eq!(
        fg(&buf, 137, 18),
        Some(app.theme.grade(1.0)),
        "acc grades with the rest"
    );
    assert_eq!(
        fg(&buf, 128, 18),
        Some(app.theme.grade(1.0)),
        "the fastest run's wpm glows green"
    );
    assert!(
        fg(&buf, 128, 22) != Some(app.theme.grade(1.0)),
        "a slower run sits below the top ink"
    );
}

#[test]
fn the_runs_table_wears_the_short_names() {
    let mut app = stats_app();
    // The extra ids carry languages of their own (`python`, `javascript`
    // sit in the language segment), so release the row-scope to list
    // them all.
    app.on_key(alt_key(KeyCode::Left));
    let now = 2_000_000_000;
    app.attempts.push(stored_attempt(
        "code/javascript/destructuring",
        now + 1,
        55.0,
        Vec::new(),
    ));
    app.attempts.push(stored_attempt(
        "algorithms/python/quicksort",
        now + 2,
        50.0,
        Vec::new(),
    ));
    app.attempts.push(stored_attempt(
        "encyclopedic/en/heyoka",
        now + 3,
        48.0,
        Vec::new(),
    ));
    let screen = lines(&buffer(&app, 140, 26)).join("\n");
    for alias in [" js ", " py ", "wiki "] {
        assert!(screen.contains(alias), "the short name {alias}:\n{screen}");
    }
    assert!(
        screen.contains("algorithms"),
        "a ten-column kind is spelled out whole:\n{screen}"
    );
    for full in ["javascript", "python", "encyclopedic"] {
        assert!(
            !screen.contains(full),
            "{full} is longer than the column and takes its alias:\n{screen}"
        );
    }
}

#[test]
fn the_sidebar_rows_wear_the_runs_table_hues() {
    let mut app = stats_app();
    app.theme = Theme::at(Depth::Truecolour);
    let buf = buffer(&app, 100, 26);
    // The tabs are set into the panel's top border (y 5): the active
    // one accent in bold, the quiet one grey (round 7, owner: "put it
    // inside the top border and highligh the used one with
    // color/bold"). The list starts right under the border at y 6: every
    // row wears the stable hue of its own identifier (round 10,
    // `Theme::tint` — "Text languages and types should also have their
    // respective color"), counts quiet grey.
    assert_eq!(
        fg(&buf, 3, 5),
        app.theme.accent().fg,
        "the active tab glows in the accent"
    );
    assert_eq!(fg(&buf, 13, 5), app.theme.muted().fg, "the quiet tab");
    assert_eq!(
        fg(&buf, 3, 6),
        Some(app.theme.tint("en")),
        "the language row wears its hue"
    );
    assert_eq!(
        fg(&buf, 3, 7),
        Some(app.theme.tint("cs")),
        "each language its own"
    );
    assert_eq!(fg(&buf, 38, 6), app.theme.muted().fg, "the counts");
    // The text page: the text row in its id's hue, its slices in the
    // slice rose; the page belongs to the tab it was opened from, so
    // the lang tab stays lit under it (round 10).
    app.nav.push(Layer::Text {
        id: "books/en/t".to_owned(),
        entry: 0,
    });
    let buf = buffer(&app, 100, 26);
    assert_eq!(
        fg(&buf, 3, 5),
        app.theme.accent().fg,
        "the page keeps the tab it opened from lit"
    );
    assert_eq!(
        fg(&buf, 3, 6),
        Some(app.theme.tint("books/en/t")),
        "the text row"
    );
    assert_eq!(fg(&buf, 3, 7), app.theme.table_slice().fg, "a slice row");
    // By type: the kind rows wear their hues too.
    let mut app = stats_app();
    app.theme = Theme::at(Depth::Truecolour);
    app.sidebar_tab = SidebarTab::Type;
    let buf = buffer(&app, 100, 26);
    assert_eq!(fg(&buf, 3, 7), Some(app.theme.tint("songs")), "a kind row");
}

#[test]
fn one_step_out_renders_the_single_all_runs_entry() {
    // Owner, 2026-12-19 (round 11): "Doing alt + left arrow on the root
    // of the menu should bring you one step out with a single entry
    // named 'all runs'."
    let mut app = stats_app();
    app.on_key(alt_key(KeyCode::Left));
    let screen = render(&app);
    assert!(
        screen.contains("▸ all runs"),
        "the single entry is drawn with its arrow:\n{screen}"
    );
    assert!(
        screen.contains("All runs"),
        "the strip names the place:\n{screen}"
    );
    assert!(
        !screen.contains("english"),
        "the language list is replaced, not merely unscoped:\n{screen}"
    );
    assert!(
        screen.contains(" All runs · 32 runs · year "),
        "the whole log scopes the chart:\n{screen}"
    );
    assert!(
        screen.contains("» Statistics > All runs"),
        "the location names the step out, the strip is the lone `Statistics`:\n{screen}"
    );
    // `o`-less step back in: Alt+→ on the entry.
    app.on_key(alt_key(KeyCode::Right));
    let screen = render(&app);
    assert!(
        screen.contains("English"),
        "alt+right steps back into the tab:\n{screen}"
    );
}

#[test]
fn the_order_chips_line_the_sidebar_foot_and_o_moves_the_accent() {
    // Owner, 2026-12-19 (round 14): "The current ordering should be
    // described at the bottom of the left bar (where now the redundant
    // location is)." The chips read like the tabs: the current order
    // bold in the accent, the others quiet.
    let mut app = stats_app();
    app.theme = Theme::at(Depth::Truecolour);
    let buf = buffer(&app, 100, 26);
    let foot = u16::try_from(
        lines(&buf)
            .iter()
            .position(|l| l.contains("runs ▸ name ▸ recent"))
            .expect("the sidebar foot names the order"),
    )
    .expect("a row index fits a u16");
    assert_eq!(fg(&buf, 2, foot), app.theme.accent().fg, "`runs` is active");
    assert!(bold(&buf, 2, foot), "and bold");
    assert_eq!(
        fg(&buf, 9, foot),
        app.theme.muted().fg,
        "`name` waits quietly"
    );
    app.on_key(KeyCode::Char('o').into());
    let buf = buffer(&app, 100, 26);
    assert_eq!(
        fg(&buf, 9, foot),
        app.theme.accent().fg,
        "`o` moves the accent to `name`"
    );
    assert_eq!(fg(&buf, 2, foot), app.theme.muted().fg, "runs rests");
    app.on_key(KeyCode::Char('O').into());
    let buf = buffer(&app, 100, 26);
    assert_eq!(
        fg(&buf, 2, foot),
        app.theme.accent().fg,
        "shift+O walks it back"
    );
}

#[test]
fn every_row_selector_marks_its_row_with_the_arrow() {
    // Owner, 2026-12-19 (round 12): "Anywhere you select rows should
    // have the arrow." Sidebar, runs table and the menu all wear it.
    let mut app = stats_app();
    let buf = buffer(&app, 140, 26);
    assert_eq!(buf[(1, 6)].symbol(), "▸", "the selected sidebar row");
    assert_eq!(buf[(1, 7)].symbol(), " ", "the quiet sidebar row");
    assert_eq!(buf[(41, 17)].symbol(), "▸", "the selected run");
    assert_eq!(buf[(41, 18)].symbol(), " ", "the quiet run");
    app.on_key(KeyCode::Enter.into());
    let screen = render(&app);
    assert!(
        screen.contains(" ▸ View Run Info"),
        "the chosen menu item:\n{screen}"
    );
    assert!(
        screen.contains("   Race Against"),
        "the quiet menu item:\n{screen}"
    );
}

#[test]
fn the_footer_names_only_the_hotkeys_that_work_now() {
    // Owner, 2026-12-19 (round 12): "In the bottom bar show always only
    // hotkeys that work with the current selection." The 2026-12-21
    // review re-aimed the strip: `v` is gone, `s`/`S` focus the sidebar.
    let app = stats_app();
    let screen = render(&app);
    assert!(
        screen.contains("[w] run info")
            && screen.contains("[t] to text")
            && screen.contains("[s] focus text")
            && screen.contains("[S] focus slice")
            && screen.contains("[r] race it"),
        "a run is selected, so the run keys show:\n{screen}"
    );
    assert!(
        !screen.contains("[v]"),
        "the plain reader left the stats tab:\n{screen}"
    );
    // `s` stays on Stats, focusing the sidebar on the run's text; the
    // *Go to* jumps are what cross over — `t` lands on the Texts page,
    // and the page's own keys show there.
    let mut app = stats_app();
    for _ in 0..3 {
        app.on_key(alt_key(KeyCode::Right)); // english ▸ books ▸ the text
    }
    app.on_key(KeyCode::Char('s').into());
    assert_eq!(app.screen, Screen::Stats, "focus text stays put");
    app.on_key(KeyCode::Char('t').into());
    assert_eq!(app.screen, Screen::Texts);
    let screen = render(&app);
    assert!(
        screen.contains("[alt-↑/↓] slices") && screen.contains("[esc] close"),
        "the page teaches its keys:\n{screen}"
    );
    // No runs, no run keys.
    let mut bare = app_on("aa bb");
    bare.screen = Screen::Stats;
    let screen = render(&bare);
    assert!(
        !screen.contains("[w] run info"),
        "nothing to replay:\n{screen}"
    );
}

#[test]
fn the_run_menu_wears_the_runs_table_hues() {
    let mut app = stats_app();
    app.theme = Theme::at(Depth::Truecolour);
    app.on_key(KeyCode::Enter.into());
    let buf = buffer(&app, 100, 26);
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    let right = stats_layout(shell_rows(area)[1]).right;
    let menu = menu_rect(right, 6).inner(ratatui::layout::Margin::new(1, 1));
    // Round 10's menu wears one ink — the tag sage of the table
    // its run came from — and the chosen item is that colour in bold.
    assert_eq!(fg(&buf, menu.x + 2, menu.y), app.theme.table_tag().fg);
    assert!(bold(&buf, menu.x + 2, menu.y), "the first item is chosen");
    assert_eq!(
        fg(&buf, menu.x + 2, menu.y + 1),
        app.theme.table_tag().fg,
        "Race Against"
    );
    assert!(!bold(&buf, menu.x + 2, menu.y + 1), "not chosen");
}

#[test]
fn the_year_chart_keeps_its_plot_where_it_was() {
    // Round 5, owner: "the graph should always show in the same place,
    // not dependant if the WPM is 2 or 3 digit". Same runs, same times,
    // only the peak changes — the leftmost dot must not slide a column.
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    let chart = stats_layout(shell_rows(area)[1]).chart;
    let plot_left = |peak: f64| {
        let mut app = stats_app();
        for attempt in &mut app.attempts {
            attempt.wpm = peak;
        }
        let buf = buffer(&app, 100, 26);
        (chart.x + 1..chart.right() - 1)
            .find(|&x| (chart.y + 1..chart.bottom() - 1).any(|y| buf[(x, y)].symbol() == "·"))
            .expect("the window's dots are drawn")
    };
    let two_digits = plot_left(42.0);
    let three_digits = plot_left(442.0);
    assert_eq!(
        two_digits, three_digits,
        "the axis labels keep their width whatever the peak says"
    );
}

#[test]
fn the_replay_fills_the_screen_above_the_navbar() {
    let mut app = stats_app();
    app.on_key(KeyCode::Enter.into());
    app.on_key(KeyCode::Enter.into()); // the menu's first item: run info
    let buf = buffer(&app, 100, 26);
    let screen = lines(&buf).join("\n");
    assert!(
        !screen.contains("EWPM"),
        "the view owns the headline's rows too:\n{screen}"
    );
    assert!(
        screen.contains("» Run info"),
        "the navbar strip stays under it, naming the walk out:\n{screen}"
    );
    assert_eq!(
        buf[(0, 1)].symbol(),
        "╭",
        "its panel starts where the headline used to be:\n{screen}"
    );
}

#[test]
fn stats_run_list_scrolls_to_keep_the_highlight_visible() {
    let mut app = stats_app();
    let top = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(
        !top.contains("30.0 "),
        "the oldest run is below the fold:\n{top}"
    );
    app.on_key(KeyCode::End.into());
    let bottom = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(bottom.contains("30.0 "), "End brings it up:\n{bottom}");
    assert!(
        !bottom.contains("44.0 "),
        "and the newest scrolled away:\n{bottom}"
    );
    app.on_key(KeyCode::Home.into());
    let back = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(back.contains("44.0 "), "Home is back on top:\n{back}");
}

#[test]
fn stats_clicks_land_on_the_rows_the_renderer_drew() {
    use crate::app::Hit;

    let app = stats_app();
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    assert_eq!(
        stats_hit(&app, area, (5, 24)),
        Hit::Nothing,
        "a strip with nothing to unwind is inert at the root"
    );
    assert_eq!(
        stats_hit(&app, area, (1, 24)),
        Hit::Nothing,
        "its leading arrow is not"
    );
    assert_eq!(
        stats_hit(&app, area, (5, 5)),
        Hit::Tab(SidebarTab::Lang),
        "the border's first cell is the lang tab"
    );
    assert_eq!(
        stats_hit(&app, area, (14, 5)),
        Hit::Tab(SidebarTab::Type),
        "and its second cell opens by type"
    );
    assert_eq!(
        stats_hit(&app, area, (11, 5)),
        Hit::Nothing,
        "the separator between the tabs answers to nothing"
    );
    assert_eq!(
        stats_hit(&app, area, (30, 5)),
        Hit::Nothing,
        "nor does the bare border beyond the tabs"
    );
    assert_eq!(
        stats_hit(&app, area, (0, 5)),
        Hit::Nothing,
        "not even the corner"
    );
    assert_eq!(stats_hit(&app, area, (5, 6)), Hit::Selector(0));
    assert_eq!(stats_hit(&app, area, (5, 7)), Hit::Selector(1));
    assert_eq!(stats_hit(&app, area, (45, 17)), Hit::Run(0));
    assert_eq!(stats_hit(&app, area, (45, 19)), Hit::Run(2));
    assert_eq!(
        stats_hit(&app, area, (45, 16)),
        Hit::Nothing,
        "the runs heading is not a run"
    );
    assert_eq!(
        stats_hit(&app, area, (5, 3)),
        Hit::Nothing,
        "the location line up top is a label, not a button"
    );
    assert_eq!(
        stats_hit(&app, area, (40, 25)),
        Hit::Nothing,
        "nor is the footer"
    );
}

#[test]
fn the_strip_shows_both_tabs_and_a_press_switches_them() {
    let mut app = stats_app();
    let buf = buffer(&app, 100, 26);
    let screen = lines(&buf).join("\n");
    assert!(
        screen.contains(" by lang │ by type"),
        "the tabs sit in the sidebar's top border, one space apart:\n{screen}"
    );
    assert_eq!(
        fg(&buf, 3, 5),
        app.theme.accent().fg,
        "the active tab wears the accent:\n{screen}"
    );
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    app.on_hit(stats_hit(&app, area, (14, 5)));
    assert_eq!(app.sidebar_tab, SidebarTab::Type, "a press opens by type");
    let buf = buffer(&app, 100, 26);
    assert_eq!(
        fg(&buf, 13, 5),
        app.theme.accent().fg,
        "the accent moved with the tab:\n{}",
        lines(&buf).join("\n")
    );
    assert_eq!(
        fg(&buf, 3, 5),
        app.theme.muted().fg,
        "the quiet tab turned grey"
    );
    // A text page belongs to the list that was open, so switching
    // closes it first.
    app.nav.push(Layer::Text {
        id: "books/en/t".to_owned(),
        entry: 0,
    });
    app.on_hit(stats_hit(&app, area, (5, 5)));
    assert_eq!(app.sidebar_tab, SidebarTab::Lang, "and back to by lang");
    assert!(app.nav.is_empty(), "the page closed with the switch");
}

#[test]
fn the_sidebar_list_scrolls_like_the_run_list_when_it_overflows() {
    let mut app = stats_app();
    // Many kinds, one run each (plus the fixture's books and songs):
    // far more rows than the panel can show — the round-6 scroll case.
    for i in 0..25 {
        app.attempts.push(stored_attempt(
            &format!("kind{i}/en/x"),
            1_000 + i,
            40.0,
            Vec::new(),
        ));
    }
    app.sidebar_tab = SidebarTab::Type;
    let buf = buffer(&app, 100, 26);
    let top = lines(&buf).join("\n");
    assert!(bold(&buf, 3, 6), "the list starts at its head:\n{top}");
    for _ in 0..30 {
        app.on_key(alt_key(KeyCode::Down));
    }
    let last = app.selector_rows().len() - 1;
    assert_eq!(app.selector_selected(), last, "the row clamps at the end");
    let buf = buffer(&app, 100, 26);
    let bottom = lines(&buf).join("\n");
    // `│▸ songs` — the sidebar's border, the arrow, the row: the runs
    // table below prints the same kind word.
    let shown = lines(&buf)
        .iter()
        .position(|l| l.contains("│▸ songs"))
        .expect("the tail row came into view");
    assert!(
        bold(&buf, 3, shown as u16),
        "the tail row came into view, selected:\n{bottom}"
    );
    assert!(
        !bottom.contains("books"),
        "and the head scrolled away:\n{bottom}"
    );
    // A press on a drawn row means the row the window shows there, not
    // the list's own row at that index.
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    let Hit::Selector(row) = stats_hit(&app, area, (5, 6)) else {
        panic!("the first list row must answer to a click");
    };
    assert!(row > 0, "the window skipped the rows above: {row}");
    // The wheel over the sidebar steps its row one at a time…
    stats_wheel(&mut app, area, (5, 10), true);
    assert_eq!(app.selector_selected(), last - 1, "one notch up");
    // …while the wheel over the run list still scrolls the runs, and
    // never touches the sidebar. (Over to the lang tab's `en` row for
    // that — the `songs` row here would leave the run list one deep.)
    app.on_hit(stats_hit(&app, area, (5, 5)));
    app.stats_selected = 0;
    stats_wheel(&mut app, area, (45, 17), false);
    assert_eq!(app.stats_selected, 3, "three runs per notch, as before");
    assert_eq!(app.selector_selected(), 0, "the sidebar stood still");
}

#[test]
fn replay_viewer_paints_the_slice_with_what_the_hands_did() {
    use typetrainer_stats::history::KeyRecord;

    let mut app = stats_app();
    app.stats_selected = 2; // the en scope drops `dva`: `u`, a `t` run, then this `t`
    let idx = app.attempts.len() - 4;
    app.attempts[idx].keys = vec![
        KeyRecord::correct(0.4, 0),
        KeyRecord::correct(0.9, 1),
        KeyRecord::wrong(1.4, 2, 'x'),
        KeyRecord::correct(2.2, 7),
    ];
    app.on_key(KeyCode::Enter.into());
    app.on_key(KeyCode::Enter.into()); // the menu's first item — opens on the finished run
    let screen = render(&app);
    assert!(
        screen.contains(" run info · t "),
        "the viewer names the run:\n{screen}"
    );
    assert!(screen.contains("1×"), "and the rate:\n{screen}");
    // The page opens **finished and paused** (2026-12-21 review): every
    // keystroke already played, nothing greyed out.
    assert!(
        screen.contains("aa×bb"),
        "the wrong space wears the gap mark:\n{screen}"
    );
    assert!(
        screen.contains("cc d"),
        "the slice keeps its line breaks:\n{screen}"
    );
    assert!(
        screen.contains("[space]"),
        "the footer carries the viewer's keys:\n{screen}"
    );
    assert!(
        !screen.contains(" languages ") && !screen.contains("date"),
        "the replay is its own page: the stats list stays hidden:\n{screen}"
    );
    // The first `space` on the finished run rewinds and plays — the run
    // begins again from its first keystroke; the next one pauses.
    app.on_key(KeyCode::Char(' ').into());
    assert_eq!(
        replay_of(&app).expect("open").at(),
        0.0,
        "space on the finished run rewinds"
    );
    assert!(
        !render(&app).contains("paused"),
        "and the first space plays"
    );
    app.on_key(KeyCode::Char(' ').into());
    let screen = render(&app);
    assert!(screen.contains("paused"), "space pauses:\n{screen}");
    let at = replay_of(&app).expect("open").at();
    app.on_replay_tick(5.0);
    assert_eq!(
        replay_of(&app).expect("open").at(),
        at,
        "a paused clock never moves"
    );
    app.on_key(KeyCode::Char('q').into());
    assert!(app.should_quit, "q still quits from the viewer");
}

#[test]
fn replay_of_a_vanished_text_says_so() {
    let mut app = stats_app();
    app.on_key(KeyCode::Enter.into()); // the newest run: songs/en/u, not installed
    app.on_key(KeyCode::Enter.into()); // its menu's first item: run info
    let screen = render(&app);
    assert!(screen.contains("run info · u"), "{screen}");
    assert!(screen.contains("not in the corpus any more"), "{screen}");
}

#[test]
fn dim_region_dresses_painted_cells_in_the_quietest_ink() {
    let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 3, 1));
    buf[(0, 0)].set_symbol("x");
    buf[(0, 0)].set_fg(Color::Red);
    buf[(1, 0)].set_symbol(" ");
    let area = *buf.area();
    dim_region(&mut buf, area, Color::Blue);
    assert_eq!(buf[(0, 0)].fg, Color::Blue, "ink becomes the dim ink");
    assert_eq!(buf[(1, 0)].fg, Color::Reset, "blank paper stays paper");
}

#[test]
fn the_text_page_is_its_own_page_and_shows_the_metadata() {
    let mut app = stats_app();
    for _ in 0..3 {
        app.on_key(alt_key(KeyCode::Right)); // english ▸ books ▸ the text
    }
    app.on_key(alt_key(KeyCode::Enter)); // the text row's menu
    app.on_key(KeyCode::Enter.into()); // Open — the page
    app.on_key(alt_key(KeyCode::Down)); // its practiced slice
    app.on_key(alt_key(KeyCode::Enter)); // the slice row's menu
    app.on_key(KeyCode::Enter.into()); // Open — the slice's reader
    let buf = buffer(&app, 100, 20);
    let screen = lines(&buf).join("\n");
    assert!(
        screen.contains(" text · t · slice 0-11 "),
        "the reader names the text and the range it shows:\n{screen}"
    );
    assert!(
        screen.contains("Ada Lovelace · 1843 · cc0-1.0 · books · #fixture"),
        "the metadata line names author, year, licence, kind and tags:\n{screen}"
    );
    assert!(
        screen.contains("» English"),
        "the strip walks the stack the view floats on:\n{screen}"
    );
    // Round 5: the view owns the whole empty part of the screen — head-
    // line and body alike. Nothing of the stats page may peek through:
    // no headline number, no selector, no runs heading.
    assert!(
        !screen.contains("EWPM"),
        "the view covers the headline too:\n{screen}"
    );
    assert!(
        !screen.contains(" languages ") && !screen.contains("date"),
        "no selector, no runs heading:\n{screen}"
    );
    assert_eq!(
        buf[(0, 5)].symbol(),
        "│",
        "the view's own panel runs through the old selector's corner:\n{screen}"
    );
}

#[test]
fn the_location_line_names_the_place_and_the_strip_walks_it_back() {
    let mut app = stats_app();
    app.sidebar_tab = SidebarTab::Type;
    app.stats_type.kind = Some("books".to_owned());
    app.nav.push(Layer::Text {
        id: "books/en/t".to_owned(),
        entry: 0,
    });
    let screen = render(&app);
    assert!(
        screen.contains("» Statistics > Books > t"),
        "the top line is the location in the menu tree:\n{screen}"
    );
    assert!(
        screen.contains("» Books │ t"),
        "the bottom strip is the escape stack, pipes apart:\n{screen}"
    );
    assert!(
        screen.contains(" runs ▸ name ▸ recent"),
        "the sidebar's foot names the row order, not the place (round 14):\n\
         {screen}"
    );
    assert!(
        screen.contains("  t") && screen.contains("0-11"),
        "the page lists the text, then its slices:\n{screen}"
    );
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    assert_eq!(
        stats_hit(&app, area, (5, 24)),
        Hit::Strip(0),
        "the strip's first step is its own button"
    );
    app.on_hit(Hit::Strip(0));
    assert!(
        app.nav.is_empty(),
        "clicking `Books` pops the page off the stack"
    );
    assert_eq!(
        app.escape_strip(),
        ["Books"],
        "and the strip shrinks from the right by one"
    );
}

#[test]
fn the_by_type_tab_lists_its_levels_and_the_strip_opens_it() {
    let mut app = stats_app();
    // `l` opens by type: the log's kinds, the language row left behind
    // on its own tab (round 10: both tabs keep their own chain).
    app.on_key(KeyEvent::from(KeyCode::Char('l')));
    let buf = buffer(&app, 100, 26);
    let screen = lines(&buf).join("\n");
    assert!(
        screen.contains(" runs ▸ name ▸ recent"),
        "the column's foot names the order, the place is the strip's (round 14):\n{screen}"
    );
    assert!(
        bold(&buf, 3, 6) && screen.contains("books") && screen.contains("songs"),
        "the log's kinds are the rows, the busiest selected:\n{screen}"
    );
    // One level down: the kind's languages lead at once — no `all` row.
    app.stats_type.kind = Some("books".to_owned());
    let screen = render(&app);
    assert!(
        screen.contains(" runs ▸ name ▸ recent"),
        "the foot stays put while the chain descends:\n{screen}"
    );
    assert!(
        screen.contains("▸ en"),
        "the languages lead the list:\n{screen}"
    );
    // And down again: the pair's texts.
    app.stats_type.lang = Some("en".to_owned());
    let screen = render(&app);
    assert!(
        screen.contains("▸ t"),
        "the pair's texts are the rows:\n{screen}"
    );
}

#[test]
fn the_run_menu_floats_over_the_list_and_its_items_are_clickable() {
    let mut app = stats_app();
    // Descend one facet first: the strip carries a step now, and it
    // stays live beside the floating menu (plan `improved-config` M4).
    app.on_key(alt_key(KeyCode::Right));
    app.on_key(KeyCode::Enter.into());
    let screen = render(&app);
    assert!(
        screen.contains(" ▸ View Run Info"),
        "the first item is chosen, arrow and all:\n{screen}"
    );
    assert!(
        screen.contains("   Race Against"),
        "menu item Race Against:\n{screen}"
    );
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    let right = stats_layout(shell_rows(area)[1]).right;
    let menu = menu_rect(right, 6).inner(ratatui::layout::Margin::new(1, 1));
    assert_eq!(
        stats_hit(&app, area, (menu.x + 1, menu.y)),
        Hit::MenuItem(0)
    );
    assert_eq!(
        stats_hit(&app, area, (menu.x + 1, menu.y + 1)),
        Hit::MenuItem(1)
    );
    assert_eq!(
        stats_hit(&app, area, (5, 24)),
        Hit::Strip(0),
        "the escape strip stays live beside the menu"
    );
    app.on_hit(Hit::MenuItem(0));
    assert!(
        matches!(app.top_layer(), Some(Layer::Replay(_))),
        "View Run Info opens above the menu, which waits below"
    );
    assert!(matches!(app.nav[0], Layer::Menu { item: 0, .. }));
}

#[test]
fn the_text_viewer_shows_the_text_with_the_slice_named() {
    // The page's slice reader (2026-12-21: `Alt+→` opens it — the `v`
    // hotkey and the *View* menu items retired with run info and the
    // *Go to* jumps taking over).
    let mut app = stats_app();
    for _ in 0..3 {
        app.on_key(alt_key(KeyCode::Right)); // english ▸ books ▸ the text
    }
    app.on_key(alt_key(KeyCode::Right)); // open the page
    app.on_key(alt_key(KeyCode::Down)); // the practiced slice row
    app.on_key(alt_key(KeyCode::Right)); // open its reader
    let screen = render(&app);
    assert!(
        screen.contains(" text · t · slice 0-11 "),
        "the title names the text and the range:\n{screen}"
    );
    for paragraph in ["aa bb", "cc dd", "ee ff"] {
        assert!(
            screen.contains(paragraph),
            "paragraph {paragraph}:\n{screen}"
        );
    }
    // `t` over the highlighted slice crosses to the Texts tab (2026-12-21
    // review): the page opens on the run's text, the range names no node
    // of this tree-less text so the preview rests on the text itself.
    app.on_key(KeyCode::Esc.into());
    assert!(
        matches!(app.top_layer(), Some(Layer::Text { .. })),
        "esc pops the reader back onto the page"
    );
    app.on_key(KeyCode::Char('t').into()); // the slice's Go to Text
    assert_eq!(app.screen, Screen::Texts, "t jumps to the texts tab");
    let screen = render(&app);
    assert!(
        screen.contains("preview · t"),
        "the page opens on the run's text:\n{screen}"
    );
    assert!(screen.contains("aa bb"), "{screen}");
}

#[test]
fn the_viewer_says_when_the_text_has_vanished() {
    let mut app = stats_app(); // the newest run is songs/en/u, not installed
    app.on_key(alt_key(KeyCode::Right)); // english
    app.on_key(alt_key(KeyCode::Down)); // its `songs` kind
    app.on_key(alt_key(KeyCode::Right)); // the kind's texts
    app.on_key(alt_key(KeyCode::Right)); // open the vanished `u` — its page
    app.on_key(alt_key(KeyCode::Down)); // the practiced range it left behind
    app.on_key(alt_key(KeyCode::Right)); // open its reader
    let screen = render(&app);
    assert!(screen.contains(" text · u "), "{screen}");
    assert!(
        screen.contains("not in the corpus any more"),
        "a vanished text says so:\n{screen}"
    );
}

#[test]
fn a_named_page_paints_tree_names_and_measures_the_graze_as_a_dash() {
    // Plan `named-slices`: a text page over a slice tree lists its nodes
    // by name (not raw ranges), the runs table shows each overlapping
    // run's in-slice part, and a run that grazed the slice with no
    // in-slice keystroke renders an em-dash rather than a zero.
    let app = head_tail_app(); // "hello world", page open on `Head`
    let screen = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(
        screen.contains("▸ Head"),
        "the focused sidebar row wears the node's name:\n{screen}"
    );
    assert!(screen.contains("Tail"), "and its sibling:\n{screen}");
    // `Head` is five correct keys over 2 s = 30.0 wpm at 100 %.
    assert!(
        screen.contains("30.0") && screen.contains("100.0%"),
        "the in-slice part of the whole-text run:\n{screen}"
    );
    assert!(
        screen.contains("Head – Tail"),
        "the slice column names the run by its join:\n{screen}"
    );
    assert!(
        !screen.contains("0-11"),
        "a named range never shows as raw numbers here:\n{screen}"
    );
    assert!(
        screen.contains('—'),
        "the graze row measures nothing in `Head` — a dash:\n{screen}"
    );
}

#[test]
fn the_tree_page_indents_its_levels() {
    // A child node reads two columns right of its parent (plan
    // `named-slices`).
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    let mut on_p2 = stored_attempt("books/en/one", 1_000, 30.0, Vec::new());
    on_p2.start = 7;
    on_p2.len = 5;
    app.attempts.push(on_p2);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    let rows = lines(&buffer(&app, 100, 26));
    let column = |name: &str| {
        rows.iter()
            .find_map(|line| {
                let sidebar: String = line.chars().take(40).collect();
                sidebar.find(name)
            })
            .unwrap_or_else(|| panic!("`{name}` is not listed:\n{}", rows.join("\n")))
    };
    assert_eq!(
        column("P1"),
        column("C1") + 2,
        "a child sits two columns in from its parent"
    );
    assert_eq!(column("P2"), column("C1") + 2, "both children alike");
}

#[test]
fn a_named_slice_rides_the_run_titles() {
    // Plan `named-slices` (M5): a run started on a named node shows
    // `{title} · {node}` in the practice header and on the end screen,
    // and the raw char span retires there.
    use typetrainer_core::trial::{Slice, TrialMode, build_slice};
    let mut app = named_app("aa bb\n\ncc dd", TWO_SLICES);
    let entry = app.corpus.find("books/en/one").expect("fixture text");
    app.trial = build_slice(
        entry,
        TrialMode::Whole,
        Slice {
            start: 7,
            len: 5,
            words: 2,
        },
    );
    app.restart_trial();
    let header = lines(&buffer(&app, 100, 26)).join("\n");
    assert!(
        header.contains("one · P2"),
        "the practice header names the node:\n{header}"
    );
    assert!(
        !header.contains("·7–12"),
        "the raw span hides behind the name:\n{header}"
    );
    type_all(&mut app, "cc dd");
    app.take_finished_attempt(2_000);
    let screen = render(&app);
    assert!(
        screen.contains("one · P2"),
        "the end screen carries the name too:\n{screen}"
    );
}

#[test]
fn the_runs_column_reads_shorts_the_sidebar_reads_names() {
    // Plan `named-slices` M6: a node carries a `short`; the runs
    // table's narrow slice column prints it (`H`, `H – T` for a join),
    // while every surface with room keeps spelling the full name out.
    let mut app = named_app(
        "hello world",
        r#""slices":[{"name":"Head","short":"H","start":0,"len":5},
                   {"name":"Tail","short":"T","start":6,"len":5}]"#,
    );
    let mut on_head = stored_attempt("books/en/one", 1_000, 30.0, Vec::new());
    on_head.start = 0;
    on_head.len = 5;
    let mut straddle = stored_attempt("books/en/one", 2_000, 20.0, Vec::new());
    straddle.start = 0;
    straddle.len = 11;
    app.attempts.push(on_head);
    app.attempts.push(straddle);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    let screen = lines(&buffer(&app, 140, 26)).join("\n");
    assert!(
        screen.contains("H – T"),
        "the straddling run prints its join of shorts:\n{screen}"
    );
    assert!(
        screen.contains("Head") && screen.contains("Tail"),
        "the sidebar tree rows still spell the names out:\n{screen}"
    );
    assert!(
        !screen.contains("Head – Tail"),
        "the long join reads in the sidebar, never in the column:\n{screen}"
    );
}
#[test]
fn the_viewer_cycles_the_map_through_four_states() {
    // Plan `named-slices` M8: inside the reader `v` walks the map
    // off → markings → colours → both → off — rules, hues, both,
    // neither — and every state is still just a reader, never a
    // navigation. A slice row opens the reader on **both** (2026-12-21:
    // through `Alt+→`, since the `v` hotkey retired).
    let mut app = named_app("aa bb\n\ncc dd", TWO_SLICES);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    app.on_key(alt_key(KeyCode::Down)); // the first slice row
    app.on_key(alt_key(KeyCode::Right)); // open its reader — greeting in both
    let th = app.theme;
    let aa = th.slice_ink(&[0]);
    let cc = th.slice_ink(&[1]);
    let buf = buffer(&app, 100, 20);
    let full = lines(&buf).join("\n");
    assert!(
        full.contains("── P1 ") && ink_of(&buf, "a") == aa,
        "a slice opens on both:\n{full}"
    );
    app.on_key(KeyCode::Char('v').into()); // off
    let buf = buffer(&app, 100, 20);
    assert!(
        !lines(&buf).join("\n").contains("── P1") && ink_of(&buf, "a") == Color::Reset,
        "the first `v` comes home to plain"
    );
    app.on_key(KeyCode::Char('v').into()); // markings
    let buf = buffer(&app, 100, 20);
    let marked = lines(&buf).join("\n");
    assert!(
        marked.contains("── P1 ") && marked.contains("── P2 "),
        "markings show the rules:\n{marked}"
    );
    assert_eq!(ink_of(&buf, "a"), Color::Reset, "markings paint nothing");
    app.on_key(KeyCode::Char('v').into()); // colours
    let buf = buffer(&app, 100, 20);
    let hued = lines(&buf).join("\n");
    assert!(!hued.contains("── P1"), "colours show no rules:\n{hued}");
    assert_eq!(
        ink_of(&buf, "a"),
        aa,
        "the first node wears the ring's first hue"
    );
    assert_eq!(ink_of(&buf, "d"), cc, "its sibling the next");
    app.on_key(KeyCode::Char('v').into()); // both again
    let buf = buffer(&app, 100, 20);
    let full = lines(&buf).join("\n");
    assert!(
        full.contains("── P1 ") && ink_of(&buf, "a") == aa,
        "both at once, the cycle comes full circle:\n{full}"
    );
    assert!(
        matches!(app.top_layer(), Some(Layer::Viewer { .. })),
        "every state stays a reader key"
    );
}

#[test]
fn a_viewed_slice_opens_in_both_wearing_hue_and_bold() {
    // View Slice opens on *both*: the whole tree's rules mark the text,
    // the viewed node's rule wears the accent — and its chars read
    // bold in their own hue while the sibling next door reads in the
    // next one, unbold (M8).
    let mut app = head_tail_app(); // open on the `Head` row
    app.on_key(alt_key(KeyCode::Right)); // Open — the reader greets in *both*
    let buf = buffer(&app, 100, 20);
    let screen = lines(&buf).join("\n");
    assert!(
        screen.contains("── Head ") && screen.contains("── Tail "),
        "the map greets a slice view without a keypress:\n{screen}"
    );
    let th = app.theme;
    let accent = th.accent().fg.expect("a concrete accent ink");
    let (mut accented, mut head_hued, mut head_bold, mut tail_hued, mut tail_bold) =
        (false, false, false, false, false);
    for y in 0..buf.area().height {
        for x in 0..buf.area().width {
            let cell = &buf[(x, y)];
            accented |= cell.symbol() == "─" && cell.fg == accent;
            if cell.symbol() == "h" && cell.fg == th.slice_ink(&[0]) {
                head_hued = true;
                head_bold |= cell.modifier.contains(Modifier::BOLD);
            }
            if cell.symbol() == "w" && cell.fg == th.slice_ink(&[1]) {
                tail_hued = true;
                tail_bold |= cell.modifier.contains(Modifier::BOLD);
            }
        }
    }
    assert!(accented, "the viewed node's rule is the accent:\n{screen}");
    assert!(
        head_hued && head_bold,
        "the viewed slice reads bold in its hue:\n{screen}"
    );
    assert!(
        tail_hued && !tail_bold,
        "the sibling keeps its own hue, unbold:\n{screen}"
    );
}

#[test]
fn nested_nodes_overpaint_their_parent_deeper() {
    // The recursion the palette promises (M8): a child repaints its
    // parent's span as a variant of the parent's own hue, so the tree
    // reads from the colours alone.
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/one".to_owned(),
        entry: 0,
    });
    app.on_key(alt_key(KeyCode::Down)); // the first slice row
    app.on_key(alt_key(KeyCode::Right)); // open its reader — colours on
    let th = app.theme;
    let buf = buffer(&app, 100, 20);
    assert_ne!(
        ink_of(&buf, "a"),
        th.slice_ink(&[0]),
        "`P1` overpaints the `C1` span it lives in"
    );
    assert_eq!(
        ink_of(&buf, "a"),
        th.slice_ink(&[0, 0]),
        "`P1` splits darker"
    );
    assert_eq!(
        ink_of(&buf, "d"),
        th.slice_ink(&[0, 1]),
        "`P2` splits lighter"
    );
}

#[test]
fn a_treeless_text_ignores_the_slice_key() {
    let mut app = app_on("hello world"); // no `slices` at all
    app.attempts
        .push(stored_attempt("books/en/t", 1_000, 30.0, Vec::new()));
    app.screen = Screen::Stats;
    app.nav.push(Layer::Text {
        id: "books/en/t".to_owned(),
        entry: 0,
    });
    app.on_key(alt_key(KeyCode::Down)); // the practiced range it left behind
    app.on_key(alt_key(KeyCode::Right)); // open its reader
    let before = lines(&buffer(&app, 100, 20)).join("\n");
    app.on_key(KeyCode::Char('v').into());
    app.on_key(KeyCode::Char('v').into());
    let after = lines(&buffer(&app, 100, 20)).join("\n");
    assert_eq!(before, after, "no tree means `v` is inert");
    assert!(
        !after.contains("marks") && !after.contains("colours"),
        "no tree, and no footer promise of a map:\n{after}"
    );
    assert!(
        matches!(app.top_layer(), Some(Layer::Viewer { .. })),
        "the range's reader reads right through"
    );
}

/// The ink of the first cell showing `symbol`, top row first — below
/// row 0, which the breadcrumb owns over a layer and whose muted
/// letters (`Statistics`…) would answer first. Inside the viewer the
/// text always precedes its footer, whose letters wear other inks.
fn ink_of(buf: &Buffer, symbol: &str) -> Color {
    (1..buf.area().height)
        .flat_map(|y| (0..buf.area().width).map(move |x| &buf[(x, y)]))
        .find(|cell| cell.symbol() == symbol)
        .expect("symbol on screen")
        .fg
}

/// The Texts tab (plan `texts-tab` M1): the tree, the location line and
/// the preview — a multi-paragraph tree fixture, scrolled to the bottom
/// at the end (the render fixture rule: single-line content once hid a
/// range panic).
#[test]
fn texts_tab_renders_tree_location_and_preview() {
    let tail = r#""author":"Ada Lovelace","year":1843,"tags":["fixture"],"#;
    let corpus =
        crate::app::tests::corpus_meta("t", "aa bb\n\ncc dd", &format!("{tail}{TWO_SLICES}"));
    let mut app = App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("books/en/t"),
        rand::SeedableRng::seed_from_u64(7),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    let screen = render(&app);
    assert!(screen.contains(" texts "), "the tab bar carries the tab");
    assert!(
        screen.contains("Built in"),
        "the explorer opens at the corpus"
    );
    assert!(
        screen.contains("[alt-↑/↓] browse"),
        "the footer teaches the chords: {screen}"
    );
    for _ in 0..3 {
        app.on_key(KeyEvent::from(KeyCode::Enter)); // Built in ▸ books ▸ en
    }
    let screen = render(&app);
    assert!(
        screen.contains("Texts > Built in > Books > English"),
        "the location line walks the tree: {screen}"
    );
    app.on_key(KeyEvent::from(KeyCode::Enter)); // open the text
    let screen = render(&app);
    assert!(screen.contains("preview · t"), "the body previews the text");
    assert!(
        screen.contains("P1") && screen.contains("P2"),
        "the tree lists"
    );
    assert!(
        screen.contains("Ada Lovelace · 1843"),
        "the meta card names the author: {screen}"
    );
    assert!(
        screen.contains("Books · English · cc0-1.0"),
        "meta carries kind, language and licence"
    );
    assert!(screen.contains("#fixture"), "meta carries the tags");
    // Focus the second node and switch the slice map on (`v`): markers
    // appear over the text, and the location names the slice.
    app.on_key(alt_key(KeyCode::Down));
    app.on_key(KeyEvent::from(KeyCode::Char('v')));
    let screen = render(&app);
    assert!(
        screen.contains("── P1") || screen.contains("── P2"),
        "{screen}"
    );
    assert!(screen.contains("> P1"), "the location names the slice");
    // Scroll past the end: the render clamps instead of panicking.
    app.on_key(KeyEvent::from(KeyCode::End));
    let small = buffer(&app, 60, 12);
    assert!(
        small.content().iter().any(|c| c.symbol() == "c"),
        "the scrolled tail still renders on a tiny screen"
    );
}

/// The explorer previews the text its cursor rests on (owner's
/// `texts-tab` review): the meta card and the reading pane show it
/// without `Enter` — and the footer teaches the scroll it gained.
#[test]
fn the_texts_explorer_previews_the_selected_text() {
    let corpus = crate::app::tests::corpus_meta("t", "aa bb\n\ncc dd", TWO_SLICES);
    let mut app = App::with_rng(
        corpus,
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("books/en/t"),
        rand::SeedableRng::seed_from_u64(8),
    )
    .expect("fixture");
    app.screen = Screen::Texts;
    for _ in 0..3 {
        app.on_key(KeyEvent::from(KeyCode::Enter)); // Built in ▸ books ▸ en
    }
    let screen = render(&app);
    assert!(
        screen.contains("preview · t"),
        "the selection alone opens the preview: {screen}"
    );
    assert!(
        screen.contains("aa bb"),
        "the peek reads the text: {screen}"
    );
    assert!(
        screen.contains("[↑/↓] scroll"),
        "the footer teaches the scroll over a peek: {screen}"
    );
    assert!(
        !screen.contains("the corpus — alt+↑/↓"),
        "the way-in note only owns the column without a selection: {screen}"
    );
    assert!(
        screen.contains("[v] marks"),
        "the footer teaches the slice map over a peek: {screen}"
    );
    // The slice map works over the selection too (review round 2):
    // `v` rides the marker rules over the peek, and the next footer
    // word names the state after that.
    app.on_key(KeyEvent::from(KeyCode::Char('v')));
    let screen = render(&app);
    assert!(
        screen.contains("── P1") && screen.contains("── P2"),
        "the selected text maps its slices without entering: {screen}"
    );
    assert!(
        screen.contains("[v] colours"),
        "the footer follows the cycle: {screen}"
    );
    // A directory row gives the note back.
    app.on_key(alt_key(KeyCode::Left));
    let screen = render(&app);
    assert!(
        screen.contains("the corpus — alt+↑/↓"),
        "the language row has nothing to preview: {screen}"
    );
}

/// The Texts tab's cheap mouse (plan `texts-tab`): the tree opens the
/// row clicked, the crumb strip steps back to the crumb clicked.
#[test]
fn texts_clicks_open_rows_and_crumbs_step_back() {
    let mut app = app_on("aa bb");
    app.screen = Screen::Texts;
    let area = ratatui::layout::Rect::new(0, 0, 100, 24);
    let tree = texts_layout(shell_rows(area)[1]).tree;
    assert_eq!(
        texts_hit(&app, area, (tree.x + 2, tree.y + 1)),
        Hit::TextsRow(0),
        "the first tree row answers"
    );
    app.on_hit(Hit::TextsRow(0));
    assert_eq!(app.texts_level(), 1, "a click opens Built in");
    app.on_hit(Hit::TextsRow(0)); // Books
    assert_eq!(app.texts_level(), 2);
    // The strip's two items (`Built in`, `Books`) walk back to the
    // item clicked; the deepest one names where you stand.
    let strip = texts_layout(shell_rows(area)[1]).strip;
    let shown = visible_strip(&app.escape_strip(), usize::from(strip.width));
    assert_eq!(
        shown,
        vec![0, 1],
        "the walk Built in > Books shows: {:?}",
        app.escape_strip()
    );
    let col = 3 + "Built in".len() + 3; // leading " » ", item 0, one " │ "
    assert_eq!(
        texts_hit(&app, area, (strip.x + col as u16, strip.y)),
        Hit::Strip(1),
        "the deepest item answers under its label"
    );
    app.on_hit(Hit::Strip(1));
    assert_eq!(app.texts_level(), 2, "the deepest item asks for nothing");
    app.on_hit(Hit::Strip(0));
    assert_eq!(app.texts_level(), 1, "the click steps back to Built in");
}

// ------------------------------------------------------------
// The Text sets page (plan `improved-config` M2).
// ------------------------------------------------------------

/// An app on the sets page, its store still fresh.
fn sets_fixture() -> App {
    let mut app = App::with_rng(
        mixed_corpus(),
        typetrainer_core::select::Filter::default(),
        typetrainer_core::select::RowSet::default(),
        typetrainer_core::trial::TrialMode::Whole,
        Some("books/en/one"),
        rand::SeedableRng::seed_from_u64(5),
    )
    .expect("fixture");
    open_config(&mut app);
    app.config_nav.open(ConfigPage::TextSets);
    app
}

/// The `fg` of the first membership-mark cell (`░▤▣`) on the rendered
/// row whose text contains `needle` — for asserting the tree's
/// colouring (plan `improved-config` M5) without pinning coordinates.
fn mark_fg(buf: &Buffer, needle: &str) -> Option<Color> {
    let (w, h) = (buf.area.width, buf.area.height);
    for y in 0..h {
        let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
        if row.contains(needle) {
            for x in 0..w {
                if matches!(buf[(x, y)].symbol(), "░" | "▤" | "▣") {
                    return buf[(x, y)].style().fg;
                }
            }
        }
    }
    None
}

#[test]
fn tree_rows_are_coloured_by_membership() {
    // M5 (owner): red for a part with nothing in the set, yellow for
    // some, green for all — through the theme's grade, so ANSI
    // terminals get the same three steps.
    let mut app = sets_fixture();
    app.on_key(KeyCode::Char('n').into());
    for c in "part".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    app.on_key(KeyCode::Enter.into());
    app.config_nav.col = SetCol::Tree;
    app.config_nav.tree_sel = app
        .set_tree()
        .iter()
        .position(|n| n.path == "songs/en")
        .expect("node");
    app.on_key(KeyCode::Char(' ').into());
    let buf = buffer(&app, 100, 30);
    let th = &app.theme;
    assert_eq!(
        mark_fg(&buf, "en 2/2"),
        Some(th.grade(1.0)),
        "the chosen part is green"
    );
    assert_eq!(
        mark_fg(&buf, "songs 2/3"),
        Some(th.grade(0.5)),
        "its parent reads partly in"
    );
    assert_eq!(
        mark_fg(&buf, "de 0/1"),
        Some(th.grade(0.0)),
        "an untouched part is red"
    );
}

#[test]
fn a_folded_part_marks_itself_and_hides_its_rows() {
    // M5: `enter` folds a part — its rows leave the tree and the mark
    // flips `▾`→`▸`; a second `enter` opens it again.
    let mut app = sets_fixture();
    app.config_nav.col = SetCol::Tree;
    app.config_nav.tree_sel = app
        .set_tree()
        .iter()
        .position(|n| n.path == "songs")
        .expect("node");
    app.on_key(KeyCode::Enter.into());
    let screen = lines(&buffer(&app, 100, 30)).join("\n");
    assert!(
        screen.contains("▸▣ songs"),
        "the folded part marks itself:\n{screen}"
    );
    assert!(!screen.contains("funf"), "its rows are gone:\n{screen}");
    app.on_key(KeyCode::Enter.into());
    let screen = lines(&buffer(&app, 100, 30)).join("\n");
    assert!(
        screen.contains("▾▣ songs") && screen.contains("funf"),
        "unfold restores the rows:\n{screen}"
    );
}

#[test]
fn the_strip_sits_full_width_and_the_sidebar_gives_up_its_glosses() {
    // M5 (owner): the escape strip at the foot "in the same place as
    // everywhere else" — starting at the left edge — and the page list
    // is names only.
    let app = sets_fixture();
    let buf = buffer(&app, 100, 30);
    let (w, h) = (buf.area.width, buf.area.height);
    let row = |y: u16| -> String { (0..w).map(|x| buf[(x, y)].symbol()).collect() };
    let strip = (0..h)
        .find(|y| row(*y).contains("» Text sets"))
        .expect("the strip row");
    assert_eq!(
        row(strip).find('»'),
        Some(1),
        "the strip starts at the left edge:\n{}",
        row(strip)
    );
    let screen = lines(&buf).join("\n");
    assert!(
        !screen.contains("how the next pick"),
        "the gloss lines are gone:\n{screen}"
    );
}

#[test]
fn the_sets_page_lists_the_store_and_lights_the_default_tree() {
    let app = sets_fixture();
    let screen = render(&app);
    assert!(
        screen.contains("▸ default"),
        "the list cursor rests on default:\n{screen}"
    );
    assert!(
        screen.contains("▣ books"),
        "default's tree is fully lit: {screen}"
    );
    assert!(
        screen.contains("│"),
        "the tree sits beside the list: {screen}"
    );
    assert!(
        screen.contains("read only"),
        "and says it cannot be edited: {screen}"
    );
    assert!(
        screen.contains("every text at once"),
        "the help window names the focused row:\n{screen}"
    );
    assert!(
        screen.contains("[n] new"),
        "footer names the keys: {screen}"
    );
    assert!(
        screen.contains("[a] activate"),
        "footer names the keys: {screen}"
    );
}

#[test]
fn the_sets_page_paints_the_name_input_and_the_edited_set() {
    let mut app = sets_fixture();
    app.on_key(KeyCode::Char('n').into());
    for c in "default".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    let screen = render_config(&app);
    assert!(
        screen.contains("new: default_"),
        "letters are letters while naming:\n{screen}"
    );
    assert!(
        screen.contains("naming a new set"),
        "help follows: {screen}"
    );
    app.on_key(KeyCode::Enter.into());
    let screen = render_config(&app);
    assert!(
        screen.contains("new: default_"),
        "the refusal keeps the input open with its letters:\n{screen}"
    );
    assert!(
        app.warning
            .as_deref()
            .is_some_and(|w| w.contains("cannot be named `default`")),
        "the refusal warns (the footer clips it at this width)"
    );
    for _ in 0.."default".len() {
        app.on_key(KeyCode::Backspace.into());
    }
    for c in "winter".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    app.on_key(KeyCode::Enter.into());
    let screen = render_config(&app);
    assert!(
        screen.contains("▸ winter"),
        "the cursor followed the fresh set:\n{screen}"
    );
    assert!(
        screen.contains("░ books"),
        "an empty set lights nothing: {screen}"
    );
    // Select a whole part and gate the pool with it.
    app.config_nav.col = SetCol::Tree;
    app.config_nav.tree_sel = app
        .set_tree()
        .iter()
        .position(|n| n.path == "songs/en")
        .expect("node");
    app.on_key(KeyCode::Char(' ').into());
    app.config_nav.col = SetCol::List;
    app.on_key(KeyCode::Char('a').into());
    let screen = render_config(&app);
    assert!(
        screen.contains("●"),
        "the active row carries its mark:\n{screen}"
    );
    assert!(
        screen.contains("▤ songs"),
        "the parent reads partly in: {screen}"
    );
    assert!(
        screen.contains("▣ en"),
        "the selected part reads all in: {screen}"
    );
    assert!(
        screen.contains("gates the pool right now"),
        "the help names the gate:\n{screen}"
    );
}

// ------------------------------------------------------------
// The Practice quick menu (plan `improved-config` M3).
// ------------------------------------------------------------

#[test]
fn the_quick_menu_floats_over_the_run_naming_pool_and_keys() {
    let mut app = app_on("hello world\n\nsecond paragraph of the run");
    app.on_key(KeyCode::Esc.into());
    let screen = render(&app);
    assert!(
        screen.contains("menu — esc or enter to type on"),
        "the popup names itself and its one exit:\n{screen}"
    );
    assert!(
        screen.contains("every text"),
        "the default pool reads as open:\n{screen}"
    );
    assert!(screen.contains("whole run"), "the mode is named:\n{screen}");
    assert!(
        screen.contains("n next text · p back · m mode · r restart"),
        "the leftovers live here now:\n{screen}"
    );
    assert!(
        screen.contains("[esc] type on"),
        "the footer names the way out:\n{screen}"
    );
    assert!(
        screen.contains("hello world"),
        "the run stays visible behind the menu:\n{screen}"
    );
}

#[test]
fn the_quick_menu_names_the_active_set_as_the_pool() {
    let mut app = app_fixture();
    let mut sets = typetrainer_core::select::TextSets::default();
    assert!(sets.add_set("winter"), "fixture set");
    sets.active = "winter".to_owned();
    app.set_sets(sets);
    app.on_key(KeyCode::Esc.into());
    let screen = render(&app);
    assert!(
        screen.contains("set `winter`"),
        "the gate is named where the pool is:\n{screen}"
    );
}

#[test]
fn the_config_strip_peels_the_page_history() {
    use crate::app::Hit;

    // Plan `improved-config` M4: the config tab keeps the same strip
    // row the shell tabs do, listing the pages pushed over the home.
    let mut app = sets_fixture();
    let screen = render(&app);
    assert!(
        screen.contains("» Text sets"),
        "the strip holds the pushed page:\n{screen}"
    );
    let area = ratatui::layout::Rect::new(0, 0, 100, 26);
    let strip = config_layout(&app, shell_rows(area)[1]).strip;
    assert_eq!(
        config_hit(&app, area, (strip.x + 3, strip.y)),
        Hit::Strip(0),
        "the strip item is a button"
    );
    app.on_hit(Hit::Strip(0));
    assert_eq!(
        app.escape_strip(),
        ["Text sets"],
        "the deepest item names where you stand — it asks for nothing"
    );
    app.on_key(KeyCode::Esc.into());
    assert!(app.escape_strip().is_empty(), "esc peels it onto the home");
    assert_eq!(app.config_nav.top(), ConfigPage::Recommender);
}

// — improved-ui M2: the run-info page —

/// A run-info page over a 40-keystroke, 2 s run of the `t` text — the
/// fixture both of the page's tests read.
fn run_info_app() -> App {
    use typetrainer_stats::history::KeyRecord;

    let mut app = stats_app();
    app.stats_selected = 2; // the run `replay_viewer_paints…` reads: a `t`
    let idx = app.attempts.len() - 4;
    app.attempts[idx].keys = (0..40usize)
        .map(|i| KeyRecord::correct(i as f64 * 0.05, i % 11))
        .collect();
    app.on_key(KeyCode::Enter.into());
    app.on_key(KeyCode::Enter.into()); // the menu's first item — opens finished
    app
}

#[test]
fn the_run_info_page_lays_out_text_speed_and_summary() {
    let app = run_info_app();
    let buf = buffer(&app, 140, 34);
    let screen = lines(&buf).join("\n");
    assert!(
        screen.contains(" run info · t "),
        "the page names the run:\n{screen}"
    );
    assert!(
        screen.contains("speed · net"),
        "the chart titles its net pace:\n{screen}"
    );
    for word in ["words", "chars", "time", "incorrect", "accuracy"] {
        assert!(screen.contains(word), "the summary lists {word}:\n{screen}");
    }
    assert!(
        screen.contains("2.0 s") && screen.contains("90.0%"),
        "the run's time and accuracy, from the stored record:\n{screen}"
    );
    // The page opens on the **finished, paused** run (2026-12-21 review):
    // every keystroke already played, so no cursor waits over greyed
    // text — the first char reads played.
    assert!(
        !buf[(2, 2)]
            .style()
            .add_modifier
            .contains(Modifier::REVERSED),
        "the finished page greets with nothing greyed out:\n{screen}"
    );
    let painted = (57..140u16)
        .flat_map(|x| (3..20u16).map(move |y| (x, y)))
        .filter(|&(x, y)| fg(&buf, x, y) == app.theme.chart_speed().fg)
        .count();
    assert!(
        painted > 100,
        "the whole trace stands in its one colour on the finished page \
         ({painted} cells):\n{screen}"
    );
}

/// The replay's mark on the speed chart (owner hot fixes 2026-12-21,
/// 2026-12-22): it recolours only the graph's own **dots** in the column at
/// the clock, across the braille cell's whole 2-dot width — so it holds
/// instead of shimmering while the clock crosses it — and it travels with
/// the clock: at the end when the page opens, back to the start on `space`,
/// along the trace as the replay plays.
#[test]
fn the_run_info_graph_marks_its_clock_in_the_whole_cell() {
    let mut app = run_info_app();
    let accent = app.theme.chart_avg().fg;
    let buf = buffer(&app, 140, 34);
    let screen = lines(&buf).join("\n");
    let (end_col, cells, full) = chart_mark(&buf, accent);
    assert!(
        (1..17).contains(&cells) && full + 1 >= cells,
        "the clock marks the whole 2-dot-wide column, not a block \
         ({cells} cells, {full} of them both-sides):\n{screen}"
    );
    let end_col = end_col.expect("the clock at the end marks its dots");

    app.on_key(KeyCode::Char(' ').into());
    let rewind = buffer(&app, 140, 34);
    let (start_col, cells, full) = chart_mark(&rewind, accent);
    assert!(
        (1..17).contains(&cells) && full + 1 >= cells,
        "the rewind keeps the mark at the run's start, dots only \
         ({cells} cells, {full} of them both-sides):\n{}",
        lines(&rewind).join("\n")
    );
    assert!(
        start_col.is_some_and(|x| x < end_col),
        "space rewinds the cursor to the start"
    );
    assert!(
        rewind[(2, 2)]
            .style()
            .add_modifier
            .contains(Modifier::REVERSED | Modifier::BOLD),
        "the cursor waits at the first char after the rewind:\n{}",
        lines(&rewind).join("\n")
    );

    app.on_replay_tick(0.001);
    let held = buffer(&app, 140, 34);
    let (held_col, cells, full) = chart_mark(&held, accent);
    assert!(
        (1..17).contains(&cells) && full + 1 >= cells && held_col == start_col,
        "a breath later the mark holds in the same column — the cell is \
         its own, it does not shimmer ({cells} cells, {full} both-sides):\n{}",
        lines(&held).join("\n")
    );

    app.on_replay_tick(1.0);
    let played = buffer(&app, 140, 34);
    let (now_col, cells, full) = chart_mark(&played, accent);
    assert!(
        (1..17).contains(&cells)
            && full + 1 >= cells
            && now_col.is_some_and(|x| start_col.is_some_and(|s| x > s) && x < end_col),
        "a second in, the mark has moved along the trace \
         ({cells} cells, {full} of them both-sides):\n{}",
        lines(&played).join("\n")
    );
}

#[test]
fn a_run_without_keystrokes_charts_nothing_but_still_summarises() {
    // A line from before keystrokes were kept: the chart says so, the
    // summary and the text still read (plan `improved-ui` M2).
    let mut app = stats_app();
    app.stats_selected = 2;
    app.on_key(KeyCode::Enter.into());
    app.on_key(KeyCode::Enter.into()); // View Run Info
    let screen = render(&app);
    assert!(
        screen.contains("no keystrokes"),
        "the chart bows out:\n{screen}"
    );
    assert!(
        screen.contains("accuracy") && screen.contains("90.0%"),
        "the summary is the record's own numbers anyway:\n{screen}"
    );
}

// — improved-ui M3: the range picker and the picked run's menu —

fn shift_key(code: KeyCode) -> KeyEvent {
    let mut key = KeyEvent::from(code);
    key.modifiers = KeyModifiers::SHIFT;
    key
}

#[test]
fn the_picker_marks_the_span_between_its_cursors() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", None);
    app.on_key(KeyCode::Char('r').into());
    app.on_key(KeyCode::Down.into()); // start on P1
    app.on_key(shift_key(KeyCode::Down)); // end on P2
    let screen = render(&app);
    assert!(
        screen.contains(" pick a range · one "),
        "the page names the text:\n{screen}"
    );
    assert!(
        screen.contains("C1") && screen.contains("P1") && screen.contains("P2"),
        "the node list mirrors the page sidebar:\n{screen}"
    );
    assert!(
        screen.contains("▸") && screen.contains("▪"),
        "the two cursors:\n{screen}"
    );
    assert!(
        screen.contains("enter runs 2 slices · 4 words"),
        "the foot counts the span:\n{screen}"
    );
    assert!(
        screen.contains("[↑/↓] start") && screen.contains("[shift-↑/↓] end"),
        "the footer teaches the two cursors:\n{screen}"
    );
}

#[test]
fn the_quick_menu_swaps_the_walk_for_the_way_back() {
    // A picked run: the panel and the footer trade `n`/`p` for `b`.
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", None);
    app.on_key(KeyCode::Char('r').into());
    app.on_key(KeyCode::Enter.into()); // the C1 span starts
    app.on_key(KeyCode::Esc.into()); // the quick menu over it
    let screen = render(&app);
    assert!(
        screen.contains("b back to the text"),
        "the way out:\n{screen}"
    );
    assert!(
        !screen.contains("n next text"),
        "no walk over a pick:\n{screen}"
    );
    assert!(
        screen.contains("[b] back to the text"),
        "the footer too:\n{screen}"
    );
    assert!(!screen.contains("[n] next text"), "and no [n]:\n{screen}");

    // The recommender's own run keeps the walk and shows no `b`.
    let back = app_fixture();
    let mut recommender = back;
    recommender.on_key(KeyCode::Esc.into());
    let screen = render(&recommender);
    assert!(
        screen.contains("n next text · p back"),
        "the walk stays:\n{screen}"
    );
    assert!(!screen.contains("[b]"), "nothing to go back to:\n{screen}");
}

#[test]
fn the_finished_pick_says_enter_goes_back() {
    let mut app = named_app("aa bb\n\ncc dd", CHAPTER);
    app.goto_texts_text("books/en/one", Some((0, 5)));
    app.on_key(KeyCode::Char('r').into()); // P1 at once
    for c in "aa bb".chars() {
        app.on_key(KeyCode::Char(c).into());
    }
    assert!(app.session.is_finished());
    let screen = render(&app);
    assert!(
        screen.contains("[enter] back to the text"),
        "the end screen walks home, not on:\n{screen}"
    );
    assert!(
        !screen.contains("[enter] next text"),
        "no walk promised:\n{screen}"
    );
    assert!(
        screen.contains("[t] this text") && screen.contains("[s] its stats"),
        "the crosslinks stay:\n{screen}"
    );
}

// — improved-ui M4: the race reading and its labels —

/// The three race inks, asserted straight off the style rule (the
/// screen's ghost comes off a real clock, so the renderer is tested at
/// the seam the clock feeds).
#[test]
fn the_race_paints_the_lead_and_the_gap_and_the_ghost_cursor() {
    // Ahead of the recording: text typed past the ghost darkens.
    let mut app = app_on("abcdefghij");
    type_all(&mut app, "abcde"); // hands at 5, all correct
    let th = &app.theme;
    assert_eq!(
        race_style(&app.session, 4, 2, th).fg,
        app.theme.race_ahead().fg,
        "a char typed ahead of the recording wears the lead ink"
    );
    assert!(
        race_style(&app.session, 4, 2, th)
            .add_modifier
            .contains(Modifier::BOLD),
        "the lead is heavier than plain correct text"
    );
    assert_eq!(
        race_style(&app.session, 0, 2, th).fg,
        app.theme.ok().fg,
        "text the recording also reached stays plain correct"
    );

    // Behind the recording: a gap it crossed but the hands did not.
    let mut app = app_on("abcdefghij");
    type_all(&mut app, "a"); // hands at 1, ghost at 5
    assert_eq!(
        race_style(&app.session, 3, 5, th).fg,
        app.theme.race_ghost().fg,
        "the recording reached this pending char — it reads as the gap"
    );
    assert_eq!(
        race_style(&app.session, 7, 5, th).fg,
        app.theme.faint().fg,
        "ahead of the recording, untyped text is still just faint"
    );

    // The recorded cursor: a yellow block once it sits far from the live one.
    let st = race_style(&app.session, 6, 6, th);
    assert_eq!(
        st.bg,
        app.theme.race_cursor().bg,
        "the far recorded cursor shows as a block of its own"
    );
    // Nearer than the threshold it merges with the hands — no block.
    let mut app = app_on("abcdefghij");
    type_all(&mut app, "abcd"); // hands at 4, ghost at 6 (2 away)
    assert_ne!(
        race_style(&app.session, 6, 6, &app.theme).bg,
        app.theme.race_cursor().bg,
        "a nearby recorded cursor is not drawn as a block"
    );
}

/// A race says so in its headline, and its quick menu names the way
/// back as the stats list, not the text.
#[test]
fn a_race_is_labelled_as_a_race_back_to_the_stats() {
    use typetrainer_stats::history::KeyRecord;
    let mut app = app_on("hello world");
    app.attempts.push(crate::app::tests::stored_attempt(
        "books/en/t",
        2_000_000_000,
        60.0,
        vec![KeyRecord::correct(0.0, 0)],
    ));
    app.screen = Screen::Stats;
    app.on_key(KeyCode::Char('r').into());
    assert_eq!(app.screen, Screen::Practice);
    let screen = render(&app);
    assert!(
        screen.contains("Race · t"),
        "the headline wears the race: {screen}"
    );

    app.on_key(KeyCode::Esc.into());
    let screen = render(&app);
    assert!(
        screen.contains("b back to the stats"),
        "the menu names the list it returns to:\n{screen}"
    );
    assert!(
        !screen.contains("n next text"),
        "no walk over a race:\n{screen}"
    );
    assert!(
        screen.contains("[b] back to the stats"),
        "the footer agrees:\n{screen}"
    );
}
