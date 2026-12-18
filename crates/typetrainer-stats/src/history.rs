//! Attempt records and the JSONL codec — pure string↔record conversion.
//!
//! One JSONL line per *finished* trial, schema-tagged:
//!
//! ```text
//! {"v":1,"t":1766000000,"id":"songs/en/annie","mode":"time:60",
//!  "start":1810,"len":420,"dur_s":58.9,"wpm":41.2,"acc":0.94,
//!  "keys":[[0.31,4,true],[0.55,5,false,"y"],[0.80,5,true]]}
//! ```
//!
//! (`0.80` renders as `0.8` in JSON — numbers round-trip exactly.)
//!
//! `keys` is the full keylog `(elapsed_secs, pos, correct[, typed])`;
//! `typed` appears only on failures (a correct keystroke pressed the
//! expected char). `start`/`len` are the char range of the practiced slice
//! (whole-text trials: `0..len`). `mode`/`wpm`/`acc` are denormalized for
//! cheap display — `keys` is truth. All timestamps are derived, never
//! stored per key: a key event happened at `t - dur_s + at`.

use std::fmt;

use serde::de::{self, Error as DeError, SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Current on-disk schema version, written into every encoded line.
pub const SCHEMA_V: u32 = 1;

/// The trial mode as persisted in the `"mode"` tag: `"whole"` or
/// `"time:<secs>"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeTag {
    /// Whole-text trial.
    Whole,
    /// Time trial of the given length.
    TimeTrial {
        /// Clock seconds.
        secs: u16,
    },
}

impl ModeTag {
    /// Parse the persisted tag (`"whole"`, `"time:60"`).
    #[must_use]
    pub fn parse(tag: &str) -> Option<Self> {
        match tag {
            "whole" => Some(Self::Whole),
            other => other
                .strip_prefix("time:")
                .and_then(|secs| secs.parse().ok())
                .map(|secs| Self::TimeTrial { secs }),
        }
    }
}

impl fmt::Display for ModeTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole => f.write_str("whole"),
            Self::TimeTrial { secs } => write!(f, "time:{secs}"),
        }
    }
}

impl Serialize for ModeTag {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ModeTag {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct TagVisitor;
        impl de::Visitor<'_> for TagVisitor {
            type Value = ModeTag;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("\"whole\" or \"time:<secs>\"")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                ModeTag::parse(v).ok_or_else(|| E::invalid_value(de::Unexpected::Str(v), &self))
            }
        }
        d.deserialize_str(TagVisitor)
    }
}

/// One logged keystroke: at `at` seconds into the trial, at whole-text
/// char index `pos`, hit (`ok`) or missed (`typed` = what was pressed).
///
/// Construct with [`KeyRecord::correct`] / [`KeyRecord::wrong`] so the
/// storage invariant holds: `typed` is `Some` only for misses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyRecord {
    /// Seconds since the trial's first keystroke (pauses excluded).
    pub at: f64,
    /// Whole-text index of the *expected* char this keystroke faced.
    pub pos: usize,
    /// Whether the expected char was hit.
    pub ok: bool,
    /// What was pressed — recorded only on a miss.
    pub typed: Option<char>,
}

impl KeyRecord {
    /// A hit keystroke (the typed char is implied by the text).
    #[must_use]
    pub const fn correct(at: f64, pos: usize) -> Self {
        Self {
            at,
            pos,
            ok: true,
            typed: None,
        }
    }

    /// A missed keystroke; `typed` is the char actually pressed.
    #[must_use]
    pub const fn wrong(at: f64, pos: usize, typed: char) -> Self {
        Self {
            at,
            pos,
            ok: false,
            typed: Some(typed),
        }
    }
}

impl Serialize for KeyRecord {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let len = if self.typed.is_some() { 4 } else { 3 };
        let mut seq = s.serialize_seq(Some(len))?;
        seq.serialize_element(&self.at)?;
        seq.serialize_element(&self.pos)?;
        seq.serialize_element(&self.ok)?;
        if let Some(typed) = self.typed {
            seq.serialize_element(&typed)?;
        }
        seq.end()
    }
}

/// One element of a key array, heterogeneous by position.
#[derive(Deserialize)]
#[serde(untagged)]
enum Elem {
    Num(serde_json::Number),
    Bool(bool),
    Chr(char),
}

impl Elem {
    fn into_f64(self) -> Option<f64> {
        match self {
            Self::Num(n) => n.as_f64(),
            Self::Bool(_) | Self::Chr(_) => None,
        }
    }

    fn into_index(self) -> Option<usize> {
        match self {
            Self::Num(n) => n.as_u64().and_then(|v| usize::try_from(v).ok()),
            Self::Bool(_) | Self::Chr(_) => None,
        }
    }
}

struct KeyVisitor;

impl<'de> Visitor<'de> for KeyVisitor {
    type Value = KeyRecord;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("[at, pos, ok] or [at, pos, ok, typed]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<KeyRecord, A::Error> {
        let mut elems = Vec::new();
        while let Some(elem) = seq.next_element::<Elem>()? {
            elems.push(elem);
        }
        let mut it = elems.into_iter();
        let at = it
            .next()
            .and_then(Elem::into_f64)
            .ok_or_else(|| DeError::custom("key `at` is not a number"))?;
        let pos = it
            .next()
            .and_then(Elem::into_index)
            .ok_or_else(|| DeError::custom("key `pos` is not a char index"))?;
        let Some(Elem::Bool(ok)) = it.next() else {
            return Err(DeError::custom("key `ok` is not a bool"));
        };
        let typed = match it.next() {
            None => None,
            Some(Elem::Chr(c)) => Some(c),
            Some(_) => return Err(DeError::custom("key `typed` is not a char")),
        };
        if it.next().is_some() {
            return Err(DeError::custom("key array longer than 4"));
        }
        Ok(KeyRecord { at, pos, ok, typed })
    }
}

impl<'de> Deserialize<'de> for KeyRecord {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(KeyVisitor)
    }
}

/// One finished practice trial: the record behind one JSONL line.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    /// Unix seconds at which the trial finished (whole seconds — the
    /// sub-second position is carried by `dur_s` and the keylog).
    pub finished_at: i64,
    /// Corpus text id (e.g. `songs/en/annie`).
    pub text_id: String,
    /// Trial mode at finish.
    pub mode: ModeTag,
    /// First char index of the practiced slice in the whole text
    /// (paragraph-aligned once slicing lands; `0` before).
    pub start: usize,
    /// Length in chars of the practiced slice.
    pub len: usize,
    /// Typed duration in seconds (first keystroke to finish, pauses out).
    pub dur_s: f64,
    /// Final net WPM (denormalized for display; `keys` is truth).
    pub wpm: f64,
    /// Final accuracy in `0..=1` (denormalized).
    pub acc: f64,
    /// Full keystroke log, in order.
    pub keys: Vec<KeyRecord>,
}

impl Attempt {
    /// Unix seconds at which the trial's first keystroke happened.
    #[must_use]
    pub fn start_time(&self) -> f64 {
        self.finished_at as f64 - self.dur_s
    }

    /// Unix time of one logged keystroke: the trial finished at
    /// `finished_at`, its clock held `dur_s` seconds, and the key sits
    /// `at` seconds into that window.
    #[must_use]
    pub fn key_time(&self, key: &KeyRecord) -> f64 {
        self.start_time() + key.at
    }
}

/// The on-disk shape of one line (short keys, schema tag).
#[derive(Serialize, Deserialize)]
struct Wire {
    v: u32,
    #[serde(rename = "t")]
    t: i64,
    #[serde(rename = "id")]
    id: String,
    mode: ModeTag,
    start: usize,
    len: usize,
    #[serde(rename = "dur_s")]
    dur_s: f64,
    wpm: f64,
    acc: f64,
    keys: Vec<KeyRecord>,
}

/// Why one history line could not be read.
#[derive(Debug)]
pub enum DecodeError {
    /// The JSON of the line was malformed (crash-truncated tail).
    Json(serde_json::Error),
    /// The line carries a schema version this build cannot read.
    UnsupportedVersion {
        /// The `v` found on the line.
        v: u64,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "bad json: {err}"),
            Self::UnsupportedVersion { v } => {
                write!(
                    f,
                    "unsupported schema version {v} (this build reads v{SCHEMA_V})"
                )
            }
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<serde_json::Error> for DecodeError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

/// Encode one attempt as a single JSONL line (no trailing newline).
///
/// # Errors
///
/// [`serde_json::Error`] if serialization fails (it does not for the
/// record types at hand — the result keeps the API honest).
pub fn encode_line(attempt: &Attempt) -> Result<String, serde_json::Error> {
    let wire = Wire {
        v: SCHEMA_V,
        t: attempt.finished_at,
        id: attempt.text_id.clone(),
        mode: attempt.mode,
        start: attempt.start,
        len: attempt.len,
        dur_s: attempt.dur_s,
        wpm: attempt.wpm,
        acc: attempt.acc,
        keys: attempt.keys.clone(),
    };
    serde_json::to_string(&wire)
}

/// Decode one JSONL line, rejecting foreign schema versions.
///
/// # Errors
///
/// [`DecodeError::Json`] for malformed JSON,
/// [`DecodeError::UnsupportedVersion`] when the line's `v` is not
/// [`SCHEMA_V`].
pub fn decode_line(line: &str) -> Result<Attempt, DecodeError> {
    let wire: Wire = serde_json::from_str(line)?;
    if wire.v != SCHEMA_V {
        return Err(DecodeError::UnsupportedVersion {
            v: u64::from(wire.v),
        });
    }
    Ok(Attempt {
        finished_at: wire.t,
        text_id: wire.id,
        mode: wire.mode,
        start: wire.start,
        len: wire.len,
        dur_s: wire.dur_s,
        wpm: wire.wpm,
        acc: wire.acc,
        keys: wire.keys,
    })
}

/// Parse a whole JSONL document into attempts (file order).
///
/// Unparsable lines are **skipped**, never fatal — the append-only file's
/// realistic failure mode is a truncated last line after a crash. Returns
/// an optional single-line warning summarizing what was skipped (for the
/// startup footer).
#[must_use]
pub fn parse_log(text: &str) -> (Vec<Attempt>, Option<String>) {
    let mut attempts = Vec::new();
    let mut skipped = 0_usize;
    let mut first = String::from("?");
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match decode_line(line) {
            Ok(attempt) => attempts.push(attempt),
            Err(err) => {
                skipped += 1;
                if skipped == 1 {
                    first = format!("line {}: {err}", i + 1);
                }
            }
        }
    }
    let warning = (skipped > 0).then(|| {
        format!("history: {skipped} line(s) skipped (unreadable or newer schema); first: {first}")
    });
    (attempts, warning)
}

pub mod binary;

#[cfg(test)]
mod tests;
