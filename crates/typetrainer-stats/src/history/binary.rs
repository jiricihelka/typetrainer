//! Binary row codec for the day-file history store (plan `history-binary`).
//!
//! A store *file* is a header — ASCII `TTH1` plus a version byte — followed
//! by rows appended one finished trial at a time. Each row is a `u32`
//! little-endian payload length, then the payload, all little-endian:
//!
//! ```text
//! i64 finished_at · u8 mode (0 whole, 1 time + u16 secs)
//! u32 start · u32 len · f64 dur_s · f64 wpm · f64 acc
//! u16 id_len + UTF-8 text_id
//! u32 key_count · per key { f64 at · u32 pos · u8 ok · u32 typed (0 = none) }
//! ```
//!
//! Floats keep their exact `f64` bit patterns, so a round trip never shifts
//! a number. The reader is as tolerant as the JSONL one: an unknown version
//! rejects the whole file, but a damaged *tail* row — the realistic result
//! of a crash mid-append — drops only itself and everything after it.

use super::{Attempt, KeyRecord, ModeTag};

/// The magic every store file starts with.
const MAGIC: &[u8; 4] = b"TTH1";

/// The store version this build reads and writes.
pub const STORE_VERSION: u8 = 1;

/// The exact bytes a freshly created store file begins with.
pub const HEADER: [u8; 5] = [MAGIC[0], MAGIC[1], MAGIC[2], MAGIC[3], STORE_VERSION];

/// Encode one attempt as one complete row (length prefix included).
///
/// Corpus facts (char indices, byte-lengths of ids) are far below
/// `u32`/`u16`; the conversion saturates rather than failing, and such a
/// row could only come from a text gigabytes long.
#[must_use]
pub fn encode_row(attempt: &Attempt) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&attempt.finished_at.to_le_bytes());
    match attempt.mode {
        ModeTag::Whole => payload.push(0),
        ModeTag::TimeTrial { secs } => {
            payload.push(1);
            payload.extend_from_slice(&secs.to_le_bytes());
        }
    }
    payload.extend_from_slice(&wide(attempt.start));
    payload.extend_from_slice(&wide(attempt.len));
    for v in [attempt.dur_s, attempt.wpm, attempt.acc] {
        payload.extend_from_slice(&v.to_le_bytes());
    }
    let id = attempt.text_id.as_bytes();
    let id_len = id.len().min(usize::from(u16::MAX));
    payload.extend_from_slice(&(id_len as u16).to_le_bytes());
    payload.extend_from_slice(&id[..id_len]);
    payload.extend_from_slice(&wide(attempt.keys.len()));
    for key in &attempt.keys {
        payload.extend_from_slice(&key.at.to_le_bytes());
        payload.extend_from_slice(&wide(key.pos));
        payload.push(u8::from(key.ok));
        let typed = key.typed.map_or(0, u32::from);
        payload.extend_from_slice(&typed.to_le_bytes());
    }
    let mut row = Vec::with_capacity(payload.len() + 4);
    row.extend_from_slice(&wide(payload.len()));
    row.extend_from_slice(&payload);
    row
}

/// A `usize` counter as its 4-byte field (saturating, see [`encode_row`]).
fn wide(v: usize) -> [u8; 4] {
    u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes()
}

/// A byte cursor over one row payload; `None` once it runs past the end.
struct Cur<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cur<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Option<i64> {
        let b = self.take(8)?;
        Some(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f64(&mut self) -> Option<f64> {
        let b = self.take(8)?;
        Some(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn usize(&mut self) -> Option<usize> {
        usize::try_from(self.u32()?).ok()
    }

    fn done(&self) -> bool {
        self.at == self.bytes.len()
    }
}

/// Decode one row payload (the bytes after its length prefix).
fn decode_row(payload: &[u8]) -> Result<Attempt, String> {
    let mut c = Cur::new(payload);
    let finished_at = c.i64().ok_or("short: no finished_at")?;
    let mode = match c.u8() {
        Some(0) => ModeTag::Whole,
        Some(1) => ModeTag::TimeTrial {
            secs: c.u16().ok_or("short: no trial seconds")?,
        },
        Some(tag) => return Err(format!("unknown mode tag {tag}")),
        None => return Err("short: no mode tag".to_owned()),
    };
    let start = c.usize().ok_or("short: no start")?;
    let len = c.usize().ok_or("short: no len")?;
    let dur_s = c.f64().ok_or("short: no dur_s")?;
    let wpm = c.f64().ok_or("short: no wpm")?;
    let acc = c.f64().ok_or("short: no acc")?;
    let id_len = c.u16().ok_or("short: no id length")?;
    let id = c
        .take(usize::from(id_len))
        .ok_or("short: truncated text id")?;
    let text_id = String::from_utf8(id.to_vec()).map_err(|_| "text id is not UTF-8")?;
    let key_count = c.u32().ok_or("short: no key count")?;
    let mut keys = Vec::new();
    for i in 0..key_count {
        let at = c.f64().ok_or(format!("short: key {i} at"))?;
        let pos = c.usize().ok_or(format!("short: key {i} pos"))?;
        let ok = match c.u8() {
            Some(0) => false,
            Some(1) => true,
            _ => return Err(format!("key {i} ok flag is not 0/1")),
        };
        let typed = match c.u32().ok_or(format!("short: key {i} typed"))? {
            0 => None,
            cp => Some(char::from_u32(cp).ok_or(format!("key {i} typed is no char"))?),
        };
        keys.push(KeyRecord { at, pos, ok, typed });
    }
    if !c.done() {
        return Err("row has trailing bytes".to_owned());
    }
    Ok(Attempt {
        finished_at,
        text_id,
        mode,
        start,
        len,
        dur_s,
        wpm,
        acc,
        keys,
    })
}

/// Decode a whole store file (header plus rows) into attempts, file order.
///
/// Returns an optional one-line note for the startup footer: foreign
/// versions and bad magic yield no attempts at all; a damaged tail row
/// yields everything read before it. The caller prefixes the note with the
/// file it came from.
#[must_use]
pub fn decode_rows(bytes: &[u8]) -> (Vec<Attempt>, Option<String>) {
    if bytes.is_empty() {
        return (Vec::new(), None);
    }
    if bytes.len() < HEADER.len() {
        return (Vec::new(), Some("store shorter than its header".to_owned()));
    }
    if !bytes.starts_with(MAGIC) {
        return (
            Vec::new(),
            Some("not a typetrainer history store".to_owned()),
        );
    }
    let version = bytes[HEADER.len() - 1];
    if version != STORE_VERSION {
        return (
            Vec::new(),
            Some(format!(
                "unsupported store version {version} (this build reads v{STORE_VERSION})"
            )),
        );
    }
    let mut attempts = Vec::new();
    let mut rest = &bytes[HEADER.len()..];
    let mut dropped = None;
    let mut index = 0_usize;
    while !rest.is_empty() {
        index += 1;
        if rest.len() < 4 {
            dropped = Some(format!("row {index}: truncated length prefix"));
            break;
        }
        let size = usize::try_from(u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]))
            .unwrap_or(usize::MAX);
        if size > rest.len() - 4 {
            dropped = Some(format!("row {index}: truncated row"));
            break;
        }
        match decode_row(&rest[4..4 + size]) {
            Ok(attempt) => attempts.push(attempt),
            Err(reason) => {
                dropped = Some(format!("row {index}: {reason}"));
                break;
            }
        }
        rest = &rest[4 + size..];
    }
    let note = dropped.map(|d| format!("history: {d}; it and anything after it were dropped"));
    (attempts, note)
}

/// The UTC calendar day of a unix timestamp as `YYYY-MM-DD` — the store's
/// file-name stem. Days count whole 86 400 s periods since the epoch
/// (`div_euclid`, so pre-epoch stamps land on the right side), converted
/// with Hinnant's days-from-civil algorithm.
///
/// ```
/// # use typetrainer_stats::history::binary::day_name;
/// assert_eq!(day_name(0), "1970-01-01");
/// assert_eq!(day_name(-1), "1969-12-31");
/// assert_eq!(day_name(1_709_164_800), "2024-02-29");
/// ```
#[must_use]
pub fn day_name(finished_at: i64) -> String {
    let (year, month, day) = civil_from_days(finished_at.div_euclid(86_400));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 → `(year, month, day)` (Howard Hinnant's
/// `civil_from_days`, public-domain; proleptic Gregorian).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // day of era, [0, 146 096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year, [0, 365]
    let mp = (5 * doy + 2) / 153; // shifted month, [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    // In-range by construction; the fallbacks only keep the casts honest.
    (
        year,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests;
