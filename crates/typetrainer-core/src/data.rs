//! Built-in practice texts. Embedded for now; user-provided word lists and
//! difficulty levels are planned (see `doc/architecture.md`).

/// The built-in practice texts, in display order.
#[must_use]
pub fn sample_texts() -> &'static [&'static str] {
    &[
        "the quick brown fox jumps over the lazy dog while a typewriter hums",
        "practice at a steady rhythm, accuracy first, speed follows",
        "sphinx of black quartz, judge my vow; pack my box with five dozen liquor jugs",
    ]
}
