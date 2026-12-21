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

/// `rgb` with its hue rotated by `deg` degrees, saturation and
/// brightness kept — the classic HSL round-trip, hue only. Together
/// with [`hue_raw`] and [`toward`] this hand-rolled HSL trio serves
/// only [`Theme::slice_ink`]: rotating a hue a known number of degrees
/// is what makes two variants of one family read apart without leaving
/// it, and a full colour-space crate would be far more than three
/// small functions asking for the hue and a blend target.
fn shift_hue(rgb: (u8, u8, u8), deg: f64) -> (u8, u8, u8) {
    let (max, min) = (rgb.0.max(rgb.1).max(rgb.2), rgb.0.min(rgb.1).min(rgb.2));
    if max == min {
        return rgb;
    }
    let chroma = f64::from(max - min);
    // Rebuild the colour from hue + chroma + min: the rotated hue
    // picks the sector, the sector picks where the full chroma and
    // its partial `part` land, and `min` lifts every channel back.
    let hue = (hue_raw(rgb) * 60.0 + deg).rem_euclid(360.0);
    let sector = hue / 60.0;
    let part = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector.floor() as u8 {
        0 => (chroma, part, 0.0),
        1 => (part, chroma, 0.0),
        2 => (0.0, chroma, part),
        3 => (0.0, part, chroma),
        4 => (part, 0.0, chroma),
        _ => (chroma, 0.0, part),
    };
    let base = f64::from(min);
    let at = |v: f64| ((v + base).round().clamp(0.0, 255.0)) as u8;
    (at(r), at(g), at(b))
}

/// The unnormalised hue sector `0.0..6.0` of an RGB colour (greys: 0),
/// the value [`shift_hue`] rotates.
fn hue_raw(rgb: (u8, u8, u8)) -> f64 {
    let (r, g, b) = (rgb.0, rgb.1, rgb.2);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = f64::from(max - min);
    if max == min {
        return 0.0;
    }
    if max == r {
        (f64::from(g) - f64::from(b)) / chroma
    } else if max == g {
        (f64::from(b) - f64::from(r)) / chroma + 2.0
    } else {
        (f64::from(r) - f64::from(g)) / chroma + 4.0
    }
}

/// `rgb` blended `f` of the way toward `to`, both channels of it.
fn toward(rgb: (u8, u8, u8), to: (u8, u8, u8), f: f64) -> (u8, u8, u8) {
    let at = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * f) as u8;
    (at(rgb.0, to.0), at(rgb.1, to.1), at(rgb.2, to.2))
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
    race_ahead: Ink,
    race_ghost: Ink,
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
    // The race's own inks (plan `improved-ui` M4): the ghost cursor and the
    // text the recording reached wear the warn yellow — the one hue the
    // practice screen never spends on typing state — while a char typed
    // *ahead* of the recording darkens the correct green, so a lead reads
    // as a lead. The 16-colour column keeps the roles apart (yellow vs
    // green) exactly as the truecolour half does.
    const RACE_AHEAD: Ink = Ink::new((80, 159, 103), Color::Green); // 509f67
    const RACE_GHOST: Ink = Ink::new((249, 226, 175), Color::Yellow); // f9e2af

    /// The per-identifier hues (owner, round 10: "Text languages and
    /// types should also have their respective color"): a hash of the
    /// stored id picks one of these, so `en` wears the same colour in the
    /// sidebar row and the runs table's language column. Mid luminances
    /// in the palette's family; the ANSI column keeps eight names apart.
    const TINTS: [Ink; 8] = [
        Ink::new((203, 166, 247), Color::Magenta), // mauve    cba6f7
        Ink::new((148, 226, 213), Color::Cyan),    // teal     94e2d5
        Ink::new((250, 179, 135), Color::Yellow),  // peach    fab387
        Ink::new((137, 180, 250), Color::Blue),    // blue     89b4fa
        Ink::new((166, 227, 161), Color::Green),   // green    a6e3a1
        Ink::new((243, 139, 169), Color::Red),     // red      f38ba8
        Ink::new((180, 190, 254), Color::LightMagenta), // lavender b4befe
        Ink::new((245, 194, 231), Color::LightCyan), // pink     f5c2e7
    ];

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
            race_ahead: Self::RACE_AHEAD,
            race_ghost: Self::RACE_GHOST,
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

    /// A char typed *ahead* of the recording in a race (plan
    /// `improved-ui` M4): the correct green darkened and bolded, so the
    /// lead stands out from ordinary correct text without leaving its
    /// family.
    #[must_use]
    pub const fn race_ahead(&self) -> Style {
        Style::new()
            .fg(self.race_ahead.at(self.depth))
            .add_modifier(Modifier::BOLD)
    }

    /// The race's ghost: text the recording has reached but the hands
    /// have not, and the recorded cursor itself when it sits far away
    /// (plan `improved-ui` M4). Yellow — the one hue the practice screen
    /// never spends on typing state.
    #[must_use]
    pub const fn race_ghost(&self) -> Style {
        Style::new().fg(self.race_ghost.at(self.depth))
    }

    /// The recording's own cursor in a race, when it sits more than a
    /// few chars from the live one (plan `improved-ui` M4): a reversed
    /// yellow block, the mirror of the bold reversed live cursor, so the
    /// two hands-in-motion are told apart at a glance.
    #[must_use]
    pub const fn race_cursor(&self) -> Style {
        Style::new()
            .fg(Color::Black)
            .bg(self.race_ghost.at(self.depth))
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

    /// The stable hue for one stored identifier — a language code, a
    /// kind, a whole text id (round 10): FNV-1a over the id keeps the
    /// same identifier the same colour wherever it is named.
    #[must_use]
    pub const fn tint(&self, ident: &str) -> Color {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let bytes = ident.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            i += 1;
        }
        Self::TINTS[(hash % Self::TINTS.len() as u64) as usize].at(self.depth)
    }

    /// One section's ink in the viewer's slice map (plan `named-slices`
    /// M8) — the recursive *family* palette. A top-level node takes its
    /// hue from the [`Theme::TINTS`] ring (successive hues per sibling);
    /// each node's children then split **their** parent's hue into two
    /// variants of it — one lighter and nudged a few degrees toward
    /// blue, one darker and nudged toward yellow, alternating by child
    /// index — so neighbours never share a colour while the split
    /// parts still read as the parent's one colour. The variant splits
    /// the same way one level further (level three) — and no further:
    /// level four and below keep their level-three colour. `path` is
    /// the node's index trail from the root (`[sibling]` alone is a
    /// top-level node). The ANSI palette cannot express families, so
    /// the fallback walks the ring two steps per level and swaps twins
    /// for their opposites.
    #[must_use]
    pub fn slice_ink(&self, path: &[usize]) -> Color {
        let ring = Self::TINTS.len();
        let root = *path.first().unwrap_or(&0) % ring;
        let mut levels = 0_usize;
        let mut split = 0.0_f64;
        for &child in path.iter().skip(1).take(2) {
            levels += 1;
            // A child halves its parent's offset and adds its own full
            // step, so twins always sit two steps apart while every
            // colour stays inside the family.
            split = split / 2.0 + if child % 2 == 1 { 1.0 } else { -1.0 };
        }
        if self.depth == Depth::Ansi16 {
            let twin = usize::from(split > 0.0) * (ring / 2);
            return Self::TINTS[(root + twin + levels * 2) % ring].at(self.depth);
        }
        let tint = Self::TINTS[root].rgb;
        let white = (242, 243, 248);
        let faint = Self::FAINT.rgb;
        // A variant is *two* small steps, so pastels still read apart:
        // the hue rotates a few degrees toward blue for the lighter
        // twin and toward yellow for the darker one (at most 12°/14°,
        // a nudge that keeps the family one colour), then the colour
        // blends toward white (at most 35 %) or the faint ink (at most
        // 50 %), which also softens it like a real shade does.
        let bend = if split >= 0.0 { -12.0 } else { 14.0 };
        let rotated = shift_hue(tint, split * (bend / 1.5));
        let (back, f) = if split >= 0.0 {
            (white, split * (0.35 / 1.5))
        } else {
            (faint, -split * (0.5 / 1.5))
        };
        let (r, g, b) = toward(rotated, back, f);
        Color::Rgb(r, g, b)
    }

    /// The grade ink for a run's wpm or accuracy: `t` in `0.0..=1.0`
    /// walks the theme's red ▸ peach ▸ green ramp (round 10, owner: "the
    /// WPM and accuracy stats in the rows should be colorcoded (green to
    /// red gradient)" — `1.0` is the best of the scope, `0.0` the worst;
    /// the caller normalises over the scope's extremes). The warm middle
    /// keeps a truecolour blend from going muddy; 16 colours grade in
    /// three honest bands.
    #[must_use]
    pub fn grade(&self, t: f64) -> Color {
        let t = t.clamp(0.0, 1.0);
        if self.depth == Depth::Ansi16 {
            return if t < 1.0 / 3.0 {
                Color::Red
            } else if t < 2.0 / 3.0 {
                Color::Yellow
            } else {
                Color::Green
            };
        }
        let mix = |a: (u8, u8, u8), b: (u8, u8, u8), at: f64| {
            let c = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * at) as u8;
            (c(a.0, b.0), c(a.1, b.1), c(a.2, b.2))
        };
        let peach = (250, 179, 135);
        let rgb = if t < 0.5 {
            mix(Self::ERROR.rgb, peach, t * 2.0)
        } else {
            mix(peach, Self::OK.rgb, t * 2.0 - 1.0)
        };
        Color::Rgb(rgb.0, rgb.1, rgb.2)
    }

    /// The ink for a chart cell where `count` runs stacked (round 10,
    /// owner: "brightness should be utilized to show stacked dots"): one
    /// run stays the faint dot colour, and each further run mixes the
    /// ink toward white; 16 colours stack in `DarkGray` ▸ `Gray` ▸ `White`.
    #[must_use]
    pub fn chart_stack(&self, count: usize) -> Color {
        if self.depth == Depth::Ansi16 {
            return match count {
                0 | 1 => Color::DarkGray,
                2..=4 => Color::Gray,
                _ => Color::White,
            };
        }
        let base = self.chart_dot.rgb;
        let white = (242, 243, 248);
        let at = f64::from(count.saturating_sub(1).min(8) as u8) / 8.0;
        let c = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * at) as u8;
        Color::Rgb(c(base.0, white.0), c(base.1, white.1), c(base.2, white.2))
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

    #[test]
    fn top_level_hues_stay_distinct_at_both_depths() {
        // The palette is the slice map's separator (plan `named-slices`
        // M8): no two top-level siblings may share a colour.
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            let th = Theme::at(depth);
            let hues: std::collections::HashSet<Color> =
                (0..8).map(|s| th.slice_ink(&[s])).collect();
            assert_eq!(hues.len(), 8, "top-level siblings share a hue at {depth:?}");
        }
    }

    #[test]
    fn children_split_their_parent_hue_into_a_family() {
        // The recursion is a *family*: a node's children are variants
        // of its own colour, the two twins light and dark clearly
        // apart — and everything below still belongs to the root's
        // hue, at both depths.
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            let th = Theme::at(depth);
            for root in 0..8 {
                let parent = th.slice_ink(&[root]);
                let dark = th.slice_ink(&[root, 0]);
                let light = th.slice_ink(&[root, 1]);
                assert_ne!(dark, light, "twins share a colour at {depth:?} root {root}");
                assert_ne!(dark, parent, "a child wears its parent's colour");
                assert_ne!(light, parent, "a child wears its parent's colour");
                // One level further the same split recurses, and the
                // twins there are distinct too.
                assert_ne!(
                    th.slice_ink(&[root, 0, 0]),
                    th.slice_ink(&[root, 0, 1]),
                    "level-three twins share a colour at {depth:?}"
                );
            }
        }
    }

    #[test]
    fn a_zero_rotation_keeps_the_colour() {
        // The round-trip must change nothing when nothing is rotated
        // (and nothing across a full turn): every mis-derived
        // `shift_hue` in this palette's history failed here first.
        for rgb in [
            (148, 226, 213),
            (203, 166, 247),
            (250, 179, 135),
            (90, 90, 90),
        ] {
            assert_eq!(shift_hue(rgb, 0.0), rgb, "{rgb:?} at zero");
            assert_eq!(shift_hue(rgb, 360.0), rgb, "{rgb:?} at a full turn");
        }
    }

    #[test]
    fn the_variants_separate_in_hue_as_well_as_lightness() {
        // Brightness alone barely reads apart on pastels (owner note on
        // the first family palette), so the twins rotate a little hue
        // too — enough to tell apart, never enough to leave the
        // family. Measured as plain channel distance, truecolour only:
        // the fallback has no families to split.
        let th = Theme::at(Depth::Truecolour);
        for root in 0..8 {
            let Color::Rgb(d0, d1, d2) = th.slice_ink(&[root, 0]) else {
                panic!("truecolour inks are rgb");
            };
            let Color::Rgb(l0, l1, l2) = th.slice_ink(&[root, 1]) else {
                panic!("truecolour inks are rgb");
            };
            let apart = (i32::from(d0) - i32::from(l0)).abs()
                + (i32::from(d1) - i32::from(l1)).abs()
                + (i32::from(d2) - i32::from(l2)).abs();
            assert!(apart >= 50, "twins barely differ at root {root}: {apart}");
        }
    }

    #[test]
    fn the_palette_freezes_below_level_three() {
        // The owner's limit: level four and deeper keep their
        // level-three colour — depth past three recolsours nothing.
        for depth in [Depth::Truecolour, Depth::Ansi16] {
            let th = Theme::at(depth);
            let three = th.slice_ink(&[0, 0, 0]);
            assert_eq!(th.slice_ink(&[0, 0, 0, 3, 1]), three);
            assert_eq!(th.slice_ink(&[0, 0, 0, 0, 0, 0, 0]), three);
        }
    }
}
