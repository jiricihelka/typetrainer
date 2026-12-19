//! Colour, owned here. Every other module asks for a **role** and gets a
//! [`Style`]; nothing outside this file names a [`Color`] variant, so the whole
//! palette can be retuned in one place (`plans/ui-modern.md`, M2).
//!
//! Roles are named for what a thing *is* on screen, never for the colour it
//! happens to have: [`Theme::error`] is the wrong keystroke, [`Theme::muted`]
//! the label next to a value, [`Theme::rule`] the line around a panel.
//!
//! # Two depths
//!
//! The hex values are written for a dark terminal and stay readable on a light
//! one, but they only reach the screen when the terminal claims truecolour
//! (`COLORTERM=truecolor` / `24bit`). Everywhere else each role resolves to the
//! nearest of the 16 ANSI colours, listed beside its hex in [`Ink`] — a table
//! that is part of the design, not a conversion computed at runtime, because a
//! plain terminal still has to tell right from wrong and a label from a value.
//! So: roles that must never be confused get different ANSI colours
//! (`ui/tests.rs` pins that invariant for both depths), and no state in the app
//! is carried by colour alone — modifiers, glyphs and words say it too.

use ratatui::style::{Color, Modifier, Style};

/// What the terminal in front of us claims it can render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// `COLORTERM=truecolor` / `24bit`: the hex palette is used as written.
    Truecolour,
    /// Anything else, including `TERM=dumb`: the 16 named ANSI colours. The
    /// conservative reading — assuming more than the terminal claimed is how
    /// text turns into noise.
    Ansi16,
}

impl Depth {
    /// The depth of the terminal this process is attached to. Read once, at
    /// startup, into [`App::theme`](crate::app::App::theme).
    #[must_use]
    pub fn detect() -> Self {
        Self::parse(std::env::var("COLORTERM").ok().as_deref())
    }

    /// The rule [`Depth::detect`] applies to a `COLORTERM` value.
    #[must_use]
    pub fn parse(colorterm: Option<&str>) -> Self {
        match colorterm {
            Some(v) if v.eq_ignore_ascii_case("truecolor") || v.eq_ignore_ascii_case("24bit") => {
                Self::Truecolour
            }
            _ => Self::Ansi16,
        }
    }

    /// The depth in words, for the help screen: someone reporting "the colours
    /// look flat" can say which palette the app saw without describing hexes.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Truecolour => "24-bit palette",
            Self::Ansi16 => "16-colour palette",
        }
    }
}

/// One role's ink: the hex value for a truecolour terminal, and the ANSI colour
/// named beside it (see the table's comments) for every other one.
#[derive(Debug, Clone, Copy)]
struct Ink {
    rgb: (u8, u8, u8),
    ansi: Color,
}

impl Ink {
    const fn new(rgb: (u8, u8, u8), ansi: Color) -> Self {
        Self { rgb, ansi }
    }

    const fn at(self, depth: Depth) -> Color {
        match depth {
            Depth::Truecolour => Color::Rgb(self.rgb.0, self.rgb.1, self.rgb.2),
            Depth::Ansi16 => self.ansi,
        }
    }
}

/// The resolved palette: one [`Style`] getter per role, all of them plain
/// foreground colours unless the role says otherwise.
///
/// Obtain it with [`Theme::detect`] (the running terminal) or [`Theme::at`]
/// (a fixed depth, for tests and for judging the fallback by screenshot).
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    depth: Depth,
    /// Body text: the terminal's own foreground, deliberately not a hex (see
    /// [`Theme::text`]).
    text: Color,
    muted: Ink,
    faint: Ink,
    accent: Ink,
    ok: Ink,
    warn: Ink,
    error: Ink,
    rule: Ink,
    gauge_fill: Ink,
    gauge_track: Ink,
    chart_speed: Ink,
    chart_avg: Ink,
    chart_dot: Ink,
    table_date: Ink,
    table_tag: Ink,
    table_slice: Ink,
}

impl Theme {
    // The palette. Hex values follow Catppuccin Mocha, whose mid luminances
    // also survive a light background; the ANSI column keeps the four roles
    // that carry meaning apart (green / red / yellow / cyan) and spends the
    // greys on everything quiet.
    const MUTED: Ink = Ink::new((138, 143, 163), Color::DarkGray); // 8a8fa3
    const FAINT: Ink = Ink::new((108, 112, 134), Color::DarkGray); // 6c7086
    const ACCENT: Ink = Ink::new((137, 180, 250), Color::Cyan); // 89b4fa
    const OK: Ink = Ink::new((166, 227, 161), Color::Green); // a6e3a1
    const WARN: Ink = Ink::new((249, 226, 175), Color::Yellow); // f9e2af
    const ERROR: Ink = Ink::new((243, 139, 169), Color::Red); // f38ba8
    const RULE: Ink = Ink::new((88, 91, 112), Color::DarkGray); // 585b70
    const GAUGE_FILL: Ink = Ink::new((137, 180, 250), Color::Cyan); // 89b4fa
    const GAUGE_TRACK: Ink = Ink::new((88, 91, 112), Color::DarkGray); // 585b70
    const CHART_SPEED: Ink = Ink::new((148, 226, 213), Color::Green); // 94e2d5
    const CHART_AVG: Ink = Ink::new((249, 226, 175), Color::Yellow); // f9e2af
    const CHART_DOT: Ink = Ink::new((108, 112, 134), Color::DarkGray); // 6c7086
    // The runs table's column accents: quiet hues, one per column family,
    // never louder than the wpm value they sit beside.
    const TABLE_DATE: Ink = Ink::new((116, 199, 236), Color::Blue); // 74c7ec
    const TABLE_TAG: Ink = Ink::new((148, 226, 213), Color::Green); // 94e2d5
    const TABLE_SLICE: Ink = Ink::new((225, 178, 190), Color::Red); // e1b2be

    /// Palette for the terminal this process is attached to.
    #[must_use]
    pub fn detect() -> Self {
        Self::at(Depth::detect())
    }

    /// Palette at a fixed depth.
    #[must_use]
    pub const fn at(depth: Depth) -> Self {
        Self {
            depth,
            text: Color::Reset,
            muted: Self::MUTED,
            faint: Self::FAINT,
            accent: Self::ACCENT,
            ok: Self::OK,
            warn: Self::WARN,
            error: Self::ERROR,
            rule: Self::RULE,
            gauge_fill: Self::GAUGE_FILL,
            gauge_track: Self::GAUGE_TRACK,
            chart_speed: Self::CHART_SPEED,
            chart_avg: Self::CHART_AVG,
            chart_dot: Self::CHART_DOT,
            table_date: Self::TABLE_DATE,
            table_tag: Self::TABLE_TAG,
            table_slice: Self::TABLE_SLICE,
        }
    }

    /// Which depth this palette was resolved for (the help screen says so in
    /// words, so a "the colours look flat" report comes with its cause).
    #[must_use]
    pub const fn depth(&self) -> Depth {
        self.depth
    }

    /// Foreground text: the terminal's *own* default, at both depths. Body copy
    /// must not fight the user's theme — a light terminal with a light palette
    /// would swallow even a well-chosen hex.
    #[must_use]
    pub const fn text(&self) -> Style {
        Style::new().fg(self.text)
    }

    /// The quieter half of a line: labels, provenance, hints, untyped distance.
    #[must_use]
    pub const fn muted(&self) -> Style {
        Style::new().fg(self.muted.at(self.depth))
    }

    /// Text that is present but not the point: what has not been typed yet.
    #[must_use]
    pub const fn faint(&self) -> Style {
        Style::new().fg(self.faint.at(self.depth))
    }

    /// The one brand colour: focus, targets, the accent of a control.
    #[must_use]
    pub const fn accent(&self) -> Style {
        Style::new().fg(self.accent.at(self.depth))
    }

    /// Correct, finished, personal best, a clean run.
    #[must_use]
    pub const fn ok(&self) -> Style {
        Style::new().fg(self.ok.at(self.depth))
    }

    /// Something the user should notice that is not a mistake: caps lock, a
    /// paused clock, a store warning, a trial about to end.
    #[must_use]
    pub const fn warn(&self) -> Style {
        Style::new().fg(self.warn.at(self.depth))
    }

    /// A wrong keystroke and anything that counts one.
    #[must_use]
    pub const fn error(&self) -> Style {
        Style::new().fg(self.error.at(self.depth))
    }

    /// Panel borders and separator rules: structure that should recede.
    #[must_use]
    pub const fn rule(&self) -> Style {
        Style::new().fg(self.rule.at(self.depth))
    }

    /// The rule colour as a *fill*: the background a browser tab is cut
    /// from, and the notch it punches in the panel border below it.
    #[must_use]
    pub fn rule_fill(&self) -> Style {
        Style::new().bg(self.rule().fg.unwrap_or(Color::DarkGray))
    }

    /// The filled part of a bar or gauge (the same ink as [`Theme::accent`],
    /// kept as its own role so a bar can be retuned without moving focus).
    #[must_use]
    pub const fn gauge_fill(&self) -> Style {
        Style::new().fg(self.gauge_fill.at(self.depth))
    }

    /// The empty half of a gauge: the track a needle crosses, the segments a
    /// weight has not reached. It recedes so the gauge reads as a shape
    /// before it reads as text.
    #[must_use]
    pub const fn gauge_track(&self) -> Style {
        Style::new().fg(self.gauge_track.at(self.depth))
    }

    /// The run's own speed trace.
    #[must_use]
    pub const fn chart_speed(&self) -> Style {
        Style::new().fg(self.chart_speed.at(self.depth))
    }

    /// The average-WPM reference line drawn over it.
    #[must_use]
    pub const fn chart_avg(&self) -> Style {
        Style::new().fg(self.chart_avg.at(self.depth))
    }

    /// One finished run, plotted where it happened: the year chart's raw
    /// marks, deliberately the quietest ink so a dense year stays readable.
    #[must_use]
    pub const fn chart_dot(&self) -> Style {
        Style::new().fg(self.chart_dot.at(self.depth))
    }

    /// The runs table's date column: a soft blue, quiet under the headline.
    #[must_use]
    pub const fn table_date(&self) -> Style {
        Style::new().fg(self.table_date.at(self.depth))
    }

    /// The runs table's language and kind columns: a sage accent, the same
    /// family as the chart's speed trace.
    #[must_use]
    pub const fn table_tag(&self) -> Style {
        Style::new().fg(self.table_tag.at(self.depth))
    }

    /// The runs table's slice column: a dusty rose, distinct from both the
    /// green tags and the blue dates at every depth.
    #[must_use]
    pub const fn table_slice(&self) -> Style {
        Style::new().fg(self.table_slice.at(self.depth))
    }

    /// A value standing out from its label: text, bold.
    #[must_use]
    pub const fn value(&self) -> Style {
        self.text().add_modifier(Modifier::BOLD)
    }

    /// A wrong keystroke: the mistake ink, made heavier so it holds the eye in
    /// a terminal that renders `Red` and `DarkGray` almost the same.
    #[must_use]
    pub const fn mistake(&self) -> Style {
        self.error().add_modifier(Modifier::BOLD)
    }

    /// A wrong keystroke **on whitespace**: a wrong character can be coloured,
    /// but a wrong *space* would be coloured ink on empty paper — invisible.
    /// The mistake therefore moves to the background: a filled block with a
    /// dark glyph on it, legible at both depths.
    #[must_use]
    pub const fn wrong_block(&self) -> Style {
        Style::new().fg(Color::Black).bg(self.error.at(self.depth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four roles that carry meaning must be told apart in *both* depths —
    /// a 16-colour terminal and a colour-blind user get the same promise.
    #[test]
    fn meaningful_roles_never_share_a_colour_at_either_depth() {
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            let th = Theme::at(depth);
            let roles = [th.ok().fg, th.error().fg, th.warn().fg, th.accent().fg];
            for (i, a) in roles.iter().enumerate() {
                assert!(a.is_some(), "a role must name a colour");
                for b in &roles[i + 1..] {
                    assert_ne!(a, b, "{depth:?} collides {a:?} with {b:?}");
                }
            }
        }
    }

    /// The three runs-table column accents must stay tellable apart, at both
    /// depths: the table's colour coding is decoration, but three columns in
    /// one colour would be no coding at all.
    #[test]
    fn the_table_accents_are_distinct_at_both_depths() {
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            let th = Theme::at(depth);
            let roles = [th.table_date().fg, th.table_tag().fg, th.table_slice().fg];
            for (i, a) in roles.iter().enumerate() {
                assert!(a.is_some(), "a role must name a colour");
                for b in &roles[i + 1..] {
                    assert_ne!(a, b, "{depth:?} collides {a:?} with {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_quiet_roles_are_the_dullest_ones_at_the_fallback_depth() {
        // In the fallback the whole quiet half has to live inside one colour:
        // that is the point of keeping it away from the four meaningful roles.
        let th = Theme::at(Depth::Ansi16);
        for quiet in [
            th.muted().fg,
            th.faint().fg,
            th.rule().fg,
            th.gauge_track().fg,
        ] {
            assert_eq!(quiet, Some(Color::DarkGray));
        }
    }

    #[test]
    fn text_defers_to_the_terminals_own_foreground_at_both_depths() {
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            assert_eq!(Theme::at(depth).text().fg, Some(Color::Reset));
        }
    }

    #[test]
    fn truecolour_is_claimed_by_its_two_spellings_in_any_case() {
        for claimed in ["truecolor", "24bit", "TrueColor", "24BIT"] {
            assert_eq!(
                Depth::parse(Some(claimed)),
                Depth::Truecolour,
                "{claimed:?}"
            );
        }
    }

    #[test]
    fn nothing_else_claims_truecolour() {
        // `yes` (some older terminals) and `256` mean "more than 8 colours",
        // not "24-bit" — guessing 24-bit there would print colours the terminal
        // turns into noise.
        for unclaimed in [
            None,
            Some(""),
            Some("yes"),
            Some("xterm"),
            Some("256"),
            Some("truecolor24"),
        ] {
            assert_eq!(Depth::parse(unclaimed), Depth::Ansi16, "{unclaimed:?}");
        }
    }
}
