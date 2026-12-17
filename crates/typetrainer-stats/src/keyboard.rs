//! The static keyboard input: which finger, hand and key position type
//! each character.
//!
//! Feeds both main knobs as data, never as code: `identify` may consult
//! it for a coarser reduction, `sim` for its keyboard feature dims. The
//! default is the US-QWERTY touch-typing table as const data — zero
//! configuration for English. Unmapped characters land in the `Unknown`
//! finger bucket with no position, so non-English corpora degrade into a
//! distinct similarity class instead of crashing.

use std::collections::HashMap;

/// Touch-typing finger owning a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Finger {
    /// Left hand, pinky.
    LeftPinky,
    /// Left hand, ring.
    LeftRing,
    /// Left hand, middle.
    LeftMiddle,
    /// Left hand, index.
    LeftIndex,
    /// Right hand, index.
    RightIndex,
    /// Right hand, middle.
    RightMiddle,
    /// Right hand, ring.
    RightRing,
    /// Right hand, pinky.
    RightPinky,
    /// Space bar.
    Thumb,
    /// No assignment on this layout.
    Unknown,
}

/// The hand owning a finger; `None` = ambiguous (thumb, unknown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand {
    /// Left hand.
    Left,
    /// Right hand.
    Right,
}

impl Finger {
    /// The hand this finger belongs to (`None` for thumb/unknown).
    #[must_use]
    pub const fn hand(self) -> Option<Hand> {
        match self {
            Self::LeftPinky | Self::LeftRing | Self::LeftMiddle | Self::LeftIndex => {
                Some(Hand::Left)
            }
            Self::RightIndex | Self::RightMiddle | Self::RightRing | Self::RightPinky => {
                Some(Hand::Right)
            }
            Self::Thumb | Self::Unknown => None,
        }
    }
}

/// Where and how one character is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyInfo {
    /// The touch-typing finger.
    pub finger: Finger,
    /// Key grid column (0 = leftmost on its row); `-1` = unknown.
    pub col: i16,
    /// Key grid row (0 = digits, 1 = top letters, …); `-1` = unknown.
    pub row: i16,
}

impl KeyInfo {
    /// The fallback for characters absent from the layout.
    pub const UNKNOWN: Self = Self {
        finger: Finger::Unknown,
        col: -1,
        row: -1,
    };
}

/// Finger ownership per char, US-QWERTY (positions filled per row below).
const US_KEYS: &[(char, Finger)] = &[
    // Left pinky
    ('`', Finger::LeftPinky),
    ('~', Finger::LeftPinky),
    ('1', Finger::LeftPinky),
    ('!', Finger::LeftPinky),
    ('q', Finger::LeftPinky),
    ('a', Finger::LeftPinky),
    ('z', Finger::LeftPinky),
    // Left ring
    ('2', Finger::LeftRing),
    ('@', Finger::LeftRing),
    ('w', Finger::LeftRing),
    ('s', Finger::LeftRing),
    ('x', Finger::LeftRing),
    // Left middle
    ('3', Finger::LeftMiddle),
    ('#', Finger::LeftMiddle),
    ('e', Finger::LeftMiddle),
    ('d', Finger::LeftMiddle),
    ('c', Finger::LeftMiddle),
    // Left index
    ('4', Finger::LeftIndex),
    ('$', Finger::LeftIndex),
    ('5', Finger::LeftIndex),
    ('%', Finger::LeftIndex),
    ('r', Finger::LeftIndex),
    ('t', Finger::LeftIndex),
    ('f', Finger::LeftIndex),
    ('g', Finger::LeftIndex),
    ('v', Finger::LeftIndex),
    ('b', Finger::LeftIndex),
    // Right index
    ('6', Finger::RightIndex),
    ('^', Finger::RightIndex),
    ('7', Finger::RightIndex),
    ('&', Finger::RightIndex),
    ('y', Finger::RightIndex),
    ('u', Finger::RightIndex),
    ('h', Finger::RightIndex),
    ('j', Finger::RightIndex),
    ('n', Finger::RightIndex),
    ('m', Finger::RightIndex),
    // Right middle
    ('8', Finger::RightMiddle),
    ('*', Finger::RightMiddle),
    ('i', Finger::RightMiddle),
    ('k', Finger::RightMiddle),
    (',', Finger::RightMiddle),
    ('<', Finger::RightMiddle),
    // Right ring
    ('9', Finger::RightRing),
    ('(', Finger::RightRing),
    ('o', Finger::RightRing),
    ('l', Finger::RightRing),
    ('.', Finger::RightRing),
    ('>', Finger::RightRing),
    // Right pinky
    ('0', Finger::RightPinky),
    (')', Finger::RightPinky),
    ('p', Finger::RightPinky),
    (';', Finger::RightPinky),
    (':', Finger::RightPinky),
    ('\'', Finger::RightPinky),
    ('"', Finger::RightPinky),
    ('[', Finger::RightPinky),
    ('{', Finger::RightPinky),
    (']', Finger::RightPinky),
    ('}', Finger::RightPinky),
    ('-', Finger::RightPinky),
    ('_', Finger::RightPinky),
    ('=', Finger::RightPinky),
    ('+', Finger::RightPinky),
    ('\\', Finger::RightPinky),
    ('|', Finger::RightPinky),
    ('/', Finger::RightPinky),
    ('?', Finger::RightPinky),
    // Thumb
    (' ', Finger::Thumb),
];

/// Physical grid position per char (shifted glyphs sit on their base key).
const US_POS: &[(char, i16, i16)] = &[
    ('`', 0, 0),
    ('1', 1, 0),
    ('2', 2, 0),
    ('3', 3, 0),
    ('4', 4, 0),
    ('5', 5, 0),
    ('6', 6, 0),
    ('7', 7, 0),
    ('8', 8, 0),
    ('9', 9, 0),
    ('0', 10, 0),
    ('-', 11, 0),
    ('=', 12, 0),
    ('q', 0, 1),
    ('w', 1, 1),
    ('e', 2, 1),
    ('r', 3, 1),
    ('t', 4, 1),
    ('y', 5, 1),
    ('u', 6, 1),
    ('i', 7, 1),
    ('o', 8, 1),
    ('p', 9, 1),
    ('[', 10, 1),
    (']', 11, 1),
    ('a', 0, 2),
    ('s', 1, 2),
    ('d', 2, 2),
    ('f', 3, 2),
    ('g', 4, 2),
    ('h', 5, 2),
    ('j', 6, 2),
    ('k', 7, 2),
    ('l', 8, 2),
    (';', 9, 2),
    ('\'', 10, 2),
    ('z', 0, 3),
    ('x', 1, 3),
    ('c', 2, 3),
    ('v', 3, 3),
    ('b', 4, 3),
    ('n', 5, 3),
    ('m', 6, 3),
    (',', 7, 3),
    ('.', 8, 3),
    ('/', 9, 3),
    (' ', 5, 4),
];

/// A layout description: per-char key info plus optional bigram finger
/// overrides ("what fingers for what combination").
#[derive(Debug, Clone)]
pub struct KeyboardProfile {
    name: String,
    keys: HashMap<char, KeyInfo>,
    bigrams: HashMap<[char; 2], (Finger, Finger)>,
}

impl Default for KeyboardProfile {
    fn default() -> Self {
        Self::default_us()
    }
}

impl KeyboardProfile {
    /// The US-QWERTY touch-typing default.
    #[must_use]
    pub fn default_us() -> Self {
        let mut keys = HashMap::new();
        for &(c, finger) in US_KEYS {
            let (col, row) = position_of(c);
            keys.insert(c, KeyInfo { finger, col, row });
        }
        Self {
            name: "us-qwerty".to_owned(),
            keys,
            bigrams: HashMap::new(),
        }
    }

    /// Layout name (cache-key material alongside the content).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Key info for a character; uppercase folds to its lowercase key,
    /// unmapped characters get [`KeyInfo::UNKNOWN`].
    #[must_use]
    pub fn key(&self, c: char) -> KeyInfo {
        let lower = c.to_lowercase().next().unwrap_or(c);
        self.keys
            .get(&c)
            .or_else(|| self.keys.get(&lower))
            .copied()
            .unwrap_or(KeyInfo::UNKNOWN)
    }

    /// The fingers typing a `(prev, target)` pair: the bigram override
    /// when present, else the per-char assignment.
    #[must_use]
    pub fn fingers(&self, prev: char, target: char) -> (Finger, Finger) {
        if let Some(&(pf, tf)) = self.bigrams.get(&[prev, target]) {
            return (pf, tf);
        }
        (self.key(prev).finger, self.key(target).finger)
    }

    /// A copy with extra bigram overrides (tests, JSON loader in M3).
    #[must_use]
    pub fn with_bigram(mut self, prev: char, target: char, fingers: (Finger, Finger)) -> Self {
        self.bigrams.insert([prev, target], fingers);
        self
    }

    /// Parse a layout description from JSON, layered on top of the
    /// US-QWERTY default (file entries override; keys absent from the
    /// file keep their US assignment). Positions always come from the
    /// physical US grid — the file re-assigns *fingers*, not keys.
    ///
    /// ```
    /// # use typetrainer_stats::keyboard::{Finger, KeyboardProfile};
    /// let p = KeyboardProfile::from_json(
    ///     r#"{ "name": "mine",
    ///          "keys": { "b": "right-index" },
    ///          "bigrams": { "qu": ["left-pinky", "right-index"] } }"#,
    /// )
    /// .expect("valid layout");
    /// assert_eq!(p.name(), "mine");
    /// assert_eq!(p.key('b').finger, Finger::RightIndex);
    /// assert_eq!(p.fingers('q', 'u'), (Finger::LeftPinky, Finger::RightIndex));
    /// ```
    ///
    /// # Errors
    ///
    /// A `String` naming the offending field when the JSON is malformed,
    /// a key/bigram key is not one/two chars, or a finger name is unknown.
    pub fn from_json(src: &str) -> Result<Self, String> {
        let layout: LayoutJson =
            serde_json::from_str(src).map_err(|e| format!("keyboard layout: {e}"))?;
        let mut profile = Self::default_us();
        profile.name = layout.name.unwrap_or_else(|| "custom".to_owned());
        for (key, finger) in layout.keys {
            let c = single_char(&key, "keys")?;
            let finger = parse_finger(&finger)?;
            let (col, row) = position_of(c);
            profile.keys.insert(c, KeyInfo { finger, col, row });
        }
        for (pair, fingers) in layout.bigrams {
            let chars: Vec<char> = pair.chars().collect();
            if chars.len() != 2 {
                return Err(format!(
                    "keyboard layout: bigram key {pair:?} needs 2 chars"
                ));
            }
            profile.bigrams.insert(
                [chars[0], chars[1]],
                (parse_finger(&fingers[0])?, parse_finger(&fingers[1])?),
            );
        }
        Ok(profile)
    }
}

/// Wire shape of [`KeyboardProfile::from_json`].
#[derive(serde::Deserialize)]
struct LayoutJson {
    name: Option<String>,
    #[serde(default)]
    keys: HashMap<String, String>,
    #[serde(default)]
    bigrams: HashMap<String, [String; 2]>,
}

/// A JSON object key that must be exactly one character.
fn single_char(s: &str, ctx: &str) -> Result<char, String> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(format!("keyboard layout: {ctx} key {s:?} needs 1 char")),
    }
}

/// Finger name, case- and separator-insensitive: `left-pinky`,
/// `LeftPinky`, `LEFT_PINKY` all name [`Finger::LeftPinky`].
fn parse_finger(s: &str) -> Result<Finger, String> {
    let norm: String = s
        .chars()
        .filter(char::is_ascii_alphabetic)
        .flat_map(char::to_lowercase)
        .collect();
    Ok(match norm.as_str() {
        "leftpinky" => Finger::LeftPinky,
        "leftring" => Finger::LeftRing,
        "leftmiddle" => Finger::LeftMiddle,
        "leftindex" => Finger::LeftIndex,
        "rightindex" => Finger::RightIndex,
        "rightmiddle" => Finger::RightMiddle,
        "rightring" => Finger::RightRing,
        "rightpinky" => Finger::RightPinky,
        "thumb" => Finger::Thumb,
        "unknown" => Finger::Unknown,
        other => return Err(format!("keyboard layout: unknown finger {other:?}")),
    })
}

/// Position of a char on the US grid (shifted chars folded to base).
fn position_of(c: char) -> (i16, i16) {
    let base = match c {
        '~' => '`',
        '!' => '1',
        '@' => '2',
        '#' => '3',
        '$' => '4',
        '%' => '5',
        '^' => '6',
        '&' => '7',
        '*' => '8',
        '(' => '9',
        ')' => '0',
        '_' => '-',
        '+' => '=',
        '{' => '[',
        '}' => ']',
        ':' => ';',
        '"' => '\'',
        '<' => ',',
        '>' => '.',
        '?' => '/',
        '|' => '\\',
        other => other,
    };
    US_POS
        .iter()
        .find(|(k, _, _)| *k == base)
        .map_or((-1, -1), |&(_, col, row)| (col, row))
}

#[cfg(test)]
mod tests;
