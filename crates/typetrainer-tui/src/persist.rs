//! Attempt-log and configuration persistence: path resolution,
//! load-at-startup and append-on-finish.
//!
//! The env-sensitive resolution and the file-touching functions are split
//! so every rule is testable without touching the real environment:
//! [`resolve_named`] takes an injected env lookup and a profile name,
//! [`load_store`]/[`append_store`] take an explicit path. Attempts live in
//! a **binary store directory** — one `YYYY-MM-DD.bin` file per UTC day,
//! rows appended (plan `history-binary`): `$TYPETRAINER_HISTORY_DIR`, else
//! `history/` beside the legacy log. `$TYPETRAINER_HISTORY` now names only
//! the **v1 JSONL file**, read once at startup by the migration and then
//! renamed `.v1.bak`. The saved recommendation configuration follows the
//! same rules under `$TYPETRAINER_CONFIG` / `recommendation.json`.
//!
//! **Profiles** (plan `profiles`): every persisted surface resolves under
//! the selected profile's root — the default profile IS the data
//! directory, exactly today's layout, and every other profile lives in
//! `profiles/<name>/` beside it, so profiles share no data or
//! configuration. `$TYPETRAINER_ROOT` **is** the data dir when set: the
//! whole layout (every profile included) moves under it, and it combines
//! with `-p` by design. The file/dir overrides (`$TYPETRAINER_HISTORY`,
//! `_HISTORY_DIR`, `$TYPETRAINER_CONFIG`, `$TYPETRAINER_KEYBOARD`) stay
//! absolute escape hatches that ignore the profile — the CLI refuses an
//! explicit `-p` together with any of them.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use typetrainer_core::engine::{KeyStamp, Session};
use typetrainer_core::select::Settings;
use typetrainer_core::trial::{Trial, TrialMode};
use typetrainer_stats::history::{self, Attempt, KeyRecord, ModeTag, binary};
use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::reduction_lab;

/// Env override for the legacy v1 history file — the migration's input
/// only (tests and dev).
const ENV_HISTORY: &str = "TYPETRAINER_HISTORY";

/// Env override for the binary history store directory (tests and dev).
const ENV_HISTORY_DIR: &str = "TYPETRAINER_HISTORY_DIR";

/// Name of the store directory inside the data dir.
const STORE_DIR_NAME: &str = "history";

/// Env override for the keyboard-layout file (tests and dev).
const ENV_KEYBOARD: &str = "TYPETRAINER_KEYBOARD";

/// Env override for the profile-layout root: when set it **is** the data
/// dir (plan `profiles`, M4) — default-profile files sit directly in it,
/// other profiles under `profiles/<name>/` inside it. The one path
/// override that combines with `-p`, since it *defines* their shared root.
pub const ENV_ROOT: &str = "TYPETRAINER_ROOT";

/// The file/dir overrides an explicit `--profile` must not be combined
/// with (`cli::conflicting_env`) — each would pull a profile's file out
/// of its root and split the profile across roots. `$TYPETRAINER_ROOT` is
/// deliberately absent: it moves the root itself, so it and `-p` are the
/// intended pair.
pub const ENV_PROFILE_CONFLICTS: [&str; 4] =
    [ENV_HISTORY, ENV_HISTORY_DIR, ENV_CONFIG, ENV_KEYBOARD];

/// Unix seconds right now — the one wall-clock read the app needs (the
/// engine and stats stay clock-free).
#[must_use]
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        })
}

/// The profile in force with no `-p`: the data directory's root, so every
/// path is exactly what it was before profiles existed.
pub const DEFAULT_PROFILE: &str = "default";

/// Profile name rule (plan `profiles`): non-empty `[A-Za-z0-9_-]+`. The
/// charset excludes `.` `..` and `/` by construction, so a valid name is
/// always exactly one directory under `profiles/`, never a traversal.
/// Used as clap `value_parser` in `cli` (a bad name is a usage error, exit
/// 2) and here to tell real profile directories apart from foreign ones
/// when the layout is scanned (lives in `persist` so the dependency
/// direction stays `cli -> persist`).
pub fn valid_profile_name(name: &str) -> Result<String, String> {
    let clean = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if clean {
        Ok(name.to_owned())
    } else {
        Err(format!(
            "'{name}' must be non-empty and use only a-z, A-Z, 0-9, '_' or '-'"
        ))
    }
}

/// The data directory — root of the profile layout: `$TYPETRAINER_ROOT`
/// wins outright (it IS the dir, no `typetrainer/` subdir appended), else
/// `$XDG_DATA_HOME/typetrainer`, else `$HOME/.local/share/typetrainer`;
/// `None` = none of them is set. With a root set, every profile — the
/// default included — lives inside it, which is exactly what a dev or CI
/// isolation run wants.
fn data_root(get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(root) = get(ENV_ROOT)
        && !root.is_empty()
    {
        return Some(PathBuf::from(root));
    }
    let dir = match get("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => get("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| PathBuf::from(home).join(".local/share"))?,
    };
    Some(dir.join("typetrainer"))
}

/// The data directory from the real environment — root of the whole
/// profile layout, `None` = no data dir is configured anywhere. The
/// profile-management subcommands (plan `profiles`, M5) resolve through
/// the layout alone; the file/dir overrides never apply to them.
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    data_root(|key| std::env::var_os(key))
}

/// A profile's root directory from the real environment: the default
/// profile is the data dir itself, every other name `profiles/<name>`
/// inside it (present or not — the root is lazy, created by the first
/// write, so existence is what makes a profile real).
#[must_use]
pub fn profile_root_for(profile: &str) -> Option<PathBuf> {
    profile_root(|key| std::env::var_os(key), profile)
}

/// A profile's private root (plan `profiles`): the default profile IS the
/// data directory; every other profile lives in `profiles/<name>/` beside
/// it and shares nothing with any other. Names are validated at the CLI to
/// `[A-Za-z0-9_-]+`, which excludes `.` `..` and `/` — one name is always
/// exactly one directory, never a traversal.
fn profile_root(get: impl Fn(&str) -> Option<OsString>, profile: &str) -> Option<PathBuf> {
    let root = data_root(get)?;
    if profile == DEFAULT_PROFILE {
        Some(root)
    } else {
        Some(root.join("profiles").join(profile))
    }
}

/// The path rules with the env lookup injected (tests pass a map):
/// `$TYPETRAINER_<NAME>` wins — an absolute escape hatch that ignores the
/// profile — else `<profile root>/<default name>`.
fn resolve_named(
    get: impl Fn(&str) -> Option<OsString>,
    env_var: &str,
    default_name: &str,
    profile: &str,
) -> Option<PathBuf> {
    if let Some(path) = get(env_var)
        && !path.is_empty()
    {
        return Some(PathBuf::from(path));
    }
    Some(profile_root(get, profile)?.join(default_name))
}

/// Legacy-log path rules for a profile (free function so the persist tests
/// inject an env map).
fn resolve_path(get: impl Fn(&str) -> Option<OsString>, profile: &str) -> Option<PathBuf> {
    resolve_named(get, ENV_HISTORY, "history.jsonl", profile)
}

/// Where the profile's LEGACY v1 attempt log lives (`None` = nowhere to
/// migrate from). Consulted by the migration and `--reset-history` only —
/// new attempts go to [`history_dir_for`].
#[must_use]
pub fn history_path_for(profile: &str) -> Option<PathBuf> {
    resolve_path(|key| std::env::var_os(key), profile)
}

/// Store-directory rules for a profile: `$TYPETRAINER_HISTORY_DIR` wins,
/// else a `history/` directory beside the profile's legacy file — the
/// defaults land it inside the profile root, and a lone
/// `$TYPETRAINER_HISTORY` override still redirects the whole store (one
/// env var isolates a dev run, whatever the profile says).
fn resolve_dir(get: impl Fn(&str) -> Option<OsString>, profile: &str) -> Option<PathBuf> {
    if let Some(dir) = get(ENV_HISTORY_DIR)
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    Some(resolve_path(get, profile)?.parent()?.join(STORE_DIR_NAME))
}

/// Where the profile's binary attempt store lives (`None` = nowhere to
/// persist).
#[must_use]
pub fn history_dir_for(profile: &str) -> Option<PathBuf> {
    resolve_dir(|key| std::env::var_os(key), profile)
}

/// Where the legacy log goes once read: `history.jsonl` gains a
/// `.v1.bak` suffix — the user's backup, never re-parsed.
fn bak_path(legacy: &Path) -> PathBuf {
    let mut name = legacy
        .file_name()
        .map_or_else(OsString::new, std::ffi::OsStr::to_os_string);
    name.push(".v1.bak");
    legacy.with_file_name(name)
}

/// Where the profile's keyboard-layout file lives (`$TYPETRAINER_KEYBOARD`,
/// else `keyboard.json` inside the profile root). `None` = no data dir
/// configured, so only the built-in default applies.
fn keyboard_path_for(profile: &str) -> Option<PathBuf> {
    resolve_named(
        |key| std::env::var_os(key),
        ENV_KEYBOARD,
        "keyboard.json",
        profile,
    )
}

/// Load the keyboard layout at startup for a profile: the layout in use
/// plus an optional warning (a broken override file must fall back to
/// US-QWERTY, never brick selection). An absent file is the plain default,
/// no note.
#[must_use]
pub fn keyboard_profile(profile: &str) -> (KeyboardProfile, Option<String>) {
    keyboard_profile_at(keyboard_path_for(profile).as_deref())
}

/// [`keyboard_profile`] from an explicit path (`None` = no file).
#[must_use]
pub fn keyboard_profile_at(path: Option<&Path>) -> (KeyboardProfile, Option<String>) {
    let Some(path) = path else {
        return (KeyboardProfile::default_us(), None);
    };
    match std::fs::read_to_string(path) {
        Ok(src) => match KeyboardProfile::from_json(&src) {
            Ok(profile) => (profile, None),
            Err(err) => (
                KeyboardProfile::default_us(),
                Some(format!("{}: {err} — using us-qwerty", path.display())),
            ),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => (KeyboardProfile::default_us(), None),
        Err(err) => (
            KeyboardProfile::default_us(),
            Some(format!(
                "{}: keyboard unreadable: {err} — using us-qwerty",
                path.display()
            )),
        ),
    }
}

/// Env override for the saved recommendation configuration (tests and dev).
const ENV_CONFIG: &str = "TYPETRAINER_CONFIG";

/// Where the profile's saved criteria live (`$TYPETRAINER_CONFIG`, else
/// `recommendation.json` beside the profile's store). `None` = no data
/// dir, so a tuned configuration lives for one run.
fn config_path_for(profile: &str) -> Option<PathBuf> {
    resolve_named(
        |key| std::env::var_os(key),
        ENV_CONFIG,
        "recommendation.json",
        profile,
    )
}

/// Load the saved settings at startup: criteria plus pool selection, with
/// an optional one-line note for the footer. An absent file is a fresh user,
/// and a broken one falls back to the same defaults — a typo in a preference
/// must never keep the trainer from starting. The format itself (versioned,
/// fully defaulted) is `Settings::from_json` in core.
#[must_use]
pub fn load_settings(profile: &str) -> (Settings, Option<String>) {
    settings_at(config_path_for(profile).as_deref())
}

/// [`load_settings`] from an explicit path (`None` = no file).
#[must_use]
pub fn settings_at(path: Option<&Path>) -> (Settings, Option<String>) {
    let Some(path) = path else {
        return (Settings::default(), None);
    };
    match std::fs::read_to_string(path) {
        Ok(src) => match Settings::from_json(&src) {
            Ok(settings) => (settings, None),
            Err(err) => (
                Settings::default(),
                Some(format!(
                    "{}: {err} — using the default criteria",
                    path.display()
                )),
            ),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => (Settings::default(), None),
        Err(err) => (
            Settings::default(),
            Some(format!(
                "{}: configuration unreadable: {err} — using the default criteria",
                path.display()
            )),
        ),
    }
}

/// Write the settings, as soon as the configuration screen applies a change
/// (a killed process loses nothing). `None` = written; `Some(note)` is a
/// footer warning — settings that cannot be saved are still in effect for
/// this run.
#[must_use]
pub fn save_settings(settings: &Settings, profile: &str) -> Option<String> {
    let Some(path) = config_path_for(profile) else {
        return Some("settings not saved: $XDG_DATA_HOME/$HOME unset".to_owned());
    };
    save_settings_to(&path, settings)
        .err()
        .map(|err| format!("{}: settings not saved: {err}", path.display()))
}

/// [`save_settings`] to an explicit path, creating parent dirs lazily (the
/// file appears on the first applied configuration).
pub fn save_settings_to(path: &Path, settings: &Settings) -> io::Result<()> {
    let text = settings.to_json().map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// Load a profile's history at startup: migrate its legacy log if one
/// exists, then read every day file of its store. Attempts come out
/// oldest-first; the optional warning (migration report or damage) is one
/// footer line. An absent store is a fresh user, not a warning.
#[must_use]
pub fn load_history(profile: &str) -> (Vec<Attempt>, Option<String>) {
    let Some(dir) = history_dir_for(profile) else {
        return (
            Vec::new(),
            Some("history disabled: $XDG_DATA_HOME/$HOME unset".to_owned()),
        );
    };
    let mut notes: Vec<String> = Vec::new();
    if let Some(legacy) = history_path_for(profile) {
        notes.extend(migrate_at(&legacy, &dir));
    }
    let (attempts, store_note) = load_store(&dir);
    notes.extend(store_note);
    (attempts, one_line(notes))
}

/// One-shot v1 migration (plan `history-binary`, "read once, rename old"):
/// parse the legacy JSONL log with the kept v1 reader, append every
/// attempt to its day file, then rename the log to `.v1.bak` — the rename
/// is what makes this once-only. A crash between appending and renaming
/// replays the log next start, which is exactly what the loader's dedup
/// absorbs. A half-written migration stops at the first failing append and
/// leaves the log in place. Returns the footer note; `None` when no log
/// exists (the steady state after the first migrated start).
#[must_use]
pub fn migrate_at(legacy: &Path, dir: &Path) -> Option<String> {
    let text = match std::fs::read_to_string(legacy) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return None,
        Err(err) => {
            return Some(format!("{}: history not migrated: {err}", legacy.display()));
        }
    };
    let (attempts, skipped) = history::parse_log(&text);
    let mut notes: Vec<String> = skipped
        .map(|note| format!("migration: {note}"))
        .into_iter()
        .collect();
    for attempt in &attempts {
        if let Err(err) = append_store(dir, attempt) {
            notes.push(format!(
                "{}: migration stopped: {err}; the log stays where it is",
                legacy.display()
            ));
            return one_line(notes);
        }
    }
    if let Err(err) = std::fs::rename(legacy, bak_path(legacy)) {
        notes.push(format!(
            "{}: migrated but not retired: {err}",
            legacy.display()
        ));
    }
    if !attempts.is_empty() {
        notes.push(format!(
            "history: migrated {} attempt(s) from {}",
            attempts.len(),
            legacy.display()
        ));
    }
    one_line(notes)
}

/// Append one attempt to its UTC day file of the profile's store (the
/// directory, the file and its header all appear on the first finished
/// trial — a new profile materialises there, lazily).
pub fn append_attempt(attempt: &Attempt, profile: &str) -> io::Result<()> {
    let dir = history_dir_for(profile).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no history dir: set $XDG_DATA_HOME or $HOME",
        )
    })?;
    append_store(&dir, attempt)
}

/// Load every day file of the store, oldest day first: file names are UTC
/// dates, so sorting by name sorts by time. Damaged files yield
/// everything readable and fold into one footer note (first note, `+n
/// more`). Attempts repeated across files — the fingerprint of a migration
/// that crashed before its rename — are deduplicated, first copy wins.
#[must_use]
pub fn load_store(dir: &Path) -> (Vec<Attempt>, Option<String>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return (Vec::new(), None),
        Err(err) => {
            return (
                Vec::new(),
                Some(format!("{}: history unreadable: {err}", dir.display())),
            );
        }
    };
    let mut days: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bin"))
        .collect();
    days.sort();
    let mut attempts = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for day in days {
        let name = day.file_name().map_or_else(
            || day.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        match std::fs::read(&day) {
            Ok(bytes) => {
                let (rows, note) = binary::decode_rows(&bytes);
                attempts.extend(rows);
                if let Some(note) = note {
                    notes.push(format!("{name}: {note}"));
                }
            }
            Err(err) => notes.push(format!("{name}: {err}")),
        }
    }
    let dupes = dedup(&mut attempts);
    if dupes > 0 {
        notes.push(format!("history: {dupes} duplicate attempt(s) dropped"));
    }
    let note = one_line(notes);
    (attempts, note)
}

/// Drop attempts whose `(finished_at, text_id, start, len)` repeats an
/// earlier one (first wins — the copies are the same trial migrated
/// twice); returns how many went away.
fn dedup(attempts: &mut Vec<Attempt>) -> usize {
    let before = attempts.len();
    let mut seen = std::collections::HashSet::with_capacity(before);
    attempts.retain(|attempt| {
        let key = (
            attempt.finished_at,
            attempt.text_id.clone(),
            attempt.start,
            attempt.len,
        );
        seen.insert(key)
    });
    before - attempts.len()
}

/// Fold footer notes into the single line the footer has room for.
fn one_line(notes: Vec<String>) -> Option<String> {
    let count = notes.len();
    let first = notes.into_iter().next()?;
    if count == 1 {
        Some(first)
    } else {
        Some(format!("{first} (+{} more)", count - 1))
    }
}

/// Append one attempt to its UTC day file, header included when the file
/// is created and the store directory made lazily — the first finished
/// trial materialises the store.
pub fn append_store(dir: &Path, attempt: &Attempt) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.bin", binary::day_name(attempt.finished_at)));
    let mut bytes = Vec::new();
    if !path.exists() {
        bytes.extend_from_slice(&binary::HEADER);
    }
    bytes.extend_from_slice(&binary::encode_row(attempt));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(&bytes)
}

/// Outcome of `--reset-history`.
#[derive(Debug)]
pub enum ResetOutcome {
    /// The store and/or a legacy log was there and is gone.
    Removed(PathBuf),
    /// Nothing was at the resolved locations.
    WasAbsent(PathBuf),
    /// No data dir configured — nothing was ever written here.
    NoDataDir,
}

/// Delete the profile's attempt store AND its legacy log AND that log's
/// `.v1.bak` — a wipe is a wipe, and it never reaches into another
/// profile (deliberate CLI action; the TUI never offers a destructive
/// key). The reported path is the store directory.
pub fn reset_history(profile: &str) -> io::Result<ResetOutcome> {
    let Some(dir) = history_dir_for(profile) else {
        return Ok(ResetOutcome::NoDataDir);
    };
    reset_at(&dir, history_path_for(profile).as_deref())
}

/// [`reset_history`] from explicit locations (tests).
pub fn reset_at(dir: &Path, legacy: Option<&Path>) -> io::Result<ResetOutcome> {
    let mut gone = false;
    match std::fs::remove_dir_all(dir) {
        Ok(()) => gone = true,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    if let Some(legacy) = legacy {
        for path in [legacy.to_path_buf(), bak_path(legacy)] {
            match std::fs::remove_file(&path) {
                Ok(()) => gone = true,
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
        }
    }
    Ok(if gone {
        ResetOutcome::Removed(dir.to_owned())
    } else {
        ResetOutcome::WasAbsent(dir.to_owned())
    })
}

/// The trial mode as a history tag.
#[must_use]
pub const fn mode_tag(mode: TrialMode) -> ModeTag {
    match mode {
        TrialMode::Whole => ModeTag::Whole,
        TrialMode::TimeTrial { secs } => ModeTag::TimeTrial { secs },
    }
}

/// Adapt a finished engine session to the persisted record.
///
/// `start` is the trial's char offset inside the full text, `len` the
/// practiced slice; key positions are shifted through `trial.start` so
/// they address the FULL text — one attribution walk then sees events
/// from any slice alike (plan `practice-stats`, M3).
#[must_use]
pub fn record(trial: &Trial, session: &Session, finished_at: i64) -> Attempt {
    Attempt {
        finished_at,
        text_id: trial.text_id.clone(),
        mode: mode_tag(trial.mode),
        start: trial.start,
        len: session.text().chars().count(),
        dur_s: session.elapsed_secs(),
        wpm: session.final_wpm(),
        acc: session.accuracy(),
        keys: session
            .keylog()
            .iter()
            .map(|stamp| key_record(stamp, trial.start))
            .collect(),
    }
}

/// One engine stamp → one persisted key record, its position shifted by
/// the trial's slice offset.
#[must_use]
pub fn key_record(stamp: &KeyStamp, offset: usize) -> KeyRecord {
    let pos = stamp.pos + offset;
    if stamp.correct {
        KeyRecord::correct(stamp.at_secs, pos)
    } else {
        // Engine invariant: a miss always stores what was pressed; the
        // default is an unreachable safety net, never a silent wrong.
        KeyRecord::wrong(stamp.at_secs, pos, stamp.typed.unwrap_or_default())
    }
}

/// Summary of a written tuning feed (what `--stats-lab` prints).
#[derive(Debug)]
pub struct LabExport {
    /// Where the feed was written.
    pub path: PathBuf,
    /// Counts and unresolved ids from the encoding pass.
    pub summary: reduction_lab::FeedSummary,
}

/// Write the reduction-lab tuning feed (plan `practice-stats`, M4): the
/// attempt log plus the content of every corpus text it references, so
/// the lab rerun never depends on the corpus being unchanged. `text_of`
/// resolves ids (the corpus lookup). Export-and-exit like
/// `--reset-history` — the tuning protocol lives in `doc/practice-stats.md`.
pub fn export_lab(
    path: &Path,
    attempts: &[Attempt],
    text_of: impl Fn(&str) -> Option<String>,
) -> io::Result<LabExport> {
    let (feed, summary) = reduction_lab::encode_feed(attempts, now_unix(), text_of);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, feed)?;
    Ok(LabExport {
        path: path.to_owned(),
        summary,
    })
}

mod summary;
pub use summary::{profile_summaries, profile_summary_at};

#[cfg(test)]
mod tests;
