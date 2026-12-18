//! Attempt-log and configuration persistence: path resolution,
//! load-at-startup and append-on-finish.
//!
//! The env-sensitive resolution and the file-touching functions are split
//! so every rule is testable without touching the real environment:
//! [`resolve_path`] takes an injected env lookup, [`append_to`]/[`load_from`]
//! take an explicit path. [`history_path`] reads `$TYPETRAINER_HISTORY`
//! (dev/test override, mirroring `TYPETRAINER_TEXTS`), else
//! `$XDG_DATA_HOME/typetrainer/history.jsonl`, else
//! `$HOME/.local/share/typetrainer/history.jsonl`. The saved recommendation
//! configuration follows the same rules under `$TYPETRAINER_CONFIG` /
//! `recommendation.json` ([`config_path`]), and the attempt log's directory
//! is where it lands by default.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use typetrainer_core::engine::{KeyStamp, Session};
use typetrainer_core::select::Settings;
use typetrainer_core::trial::{Trial, TrialMode};
use typetrainer_stats::history::{self, Attempt, KeyRecord, ModeTag};
use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::reduction_lab;

/// Env override for the history file (tests and dev).
const ENV_HISTORY: &str = "TYPETRAINER_HISTORY";

/// Env override for the keyboard-layout file (tests and dev).
const ENV_KEYBOARD: &str = "TYPETRAINER_KEYBOARD";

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

/// The path rules with the env lookup injected (tests pass a map):
/// `$TYPETRAINER_<NAME>` wins, else `<dir>/typetrainer/<default>`.
fn resolve_named(
    get: impl Fn(&str) -> Option<OsString>,
    env_var: &str,
    default_name: &str,
) -> Option<PathBuf> {
    if let Some(path) = get(env_var)
        && !path.is_empty()
    {
        return Some(PathBuf::from(path));
    }
    let dir = match get("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => get("HOME")
            .filter(|home| !home.is_empty())
            .map(|home| PathBuf::from(home).join(".local/share"))?,
    };
    Some(dir.join("typetrainer").join(default_name))
}

/// History path rules (kept as a free function so the persist tests that
/// inject an env map keep working unchanged).
fn resolve_path(get: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    resolve_named(get, ENV_HISTORY, "history.jsonl")
}

/// Where the attempt log lives (`None` = nowhere to persist).
#[must_use]
pub fn history_path() -> Option<PathBuf> {
    resolve_path(|key| std::env::var_os(key))
}

/// Where the keyboard-layout file lives (`$TYPETRAINER_KEYBOARD`, else
/// `$XDG_DATA_HOME/typetrainer/keyboard.json`, else `$HOME/.local/share/…`).
/// `None` = no data dir configured, so only the built-in default applies.
#[must_use]
pub fn keyboard_path() -> Option<PathBuf> {
    resolve_named(|key| std::env::var_os(key), ENV_KEYBOARD, "keyboard.json")
}

/// Load the keyboard layout at startup: the profile in use plus an
/// optional warning (a broken override file must fall back to US-QWERTY,
/// never brick selection). An absent file is the plain default, no note.
#[must_use]
pub fn keyboard_profile() -> (KeyboardProfile, Option<String>) {
    keyboard_profile_at(keyboard_path().as_deref())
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

/// Where the saved criteria live (`$TYPETRAINER_CONFIG`, else
/// `recommendation.json` next to the attempt log). `None` = no data dir, so a
/// tuned configuration lives for one run.
#[must_use]
pub fn config_path() -> Option<PathBuf> {
    resolve_named(
        |key| std::env::var_os(key),
        ENV_CONFIG,
        "recommendation.json",
    )
}

/// Load the saved settings at startup: criteria plus pool selection, with
/// an optional one-line note for the footer. An absent file is a fresh user,
/// and a broken one falls back to the same defaults — a typo in a preference
/// must never keep the trainer from starting. The format itself (versioned,
/// fully defaulted) is `Settings::from_json` in core.
#[must_use]
pub fn load_settings() -> (Settings, Option<String>) {
    settings_at(config_path().as_deref())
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
pub fn save_settings(settings: &Settings) -> Option<String> {
    let Some(path) = config_path() else {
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

/// Load the log at startup: attempts (file order) plus an optional
/// warning for the footer. An absent file is a fresh user, not a warning.
#[must_use]
pub fn load_history() -> (Vec<Attempt>, Option<String>) {
    let Some(path) = history_path() else {
        return (
            Vec::new(),
            Some("history disabled: $XDG_DATA_HOME/$HOME unset".to_owned()),
        );
    };
    load_from(&path)
}

/// [`load_history`] from an explicit file.
#[must_use]
pub fn load_from(path: &Path) -> (Vec<Attempt>, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => history::parse_log(&text),
        Err(err) if err.kind() == io::ErrorKind::NotFound => (Vec::new(), None),
        Err(err) => (
            Vec::new(),
            Some(format!("{}: history unreadable: {err}", path.display())),
        ),
    }
}

/// Append one attempt as a JSONL line, creating parent dirs lazily (the
/// file appears on the first finished trial).
pub fn append_attempt(attempt: &Attempt) -> io::Result<()> {
    let path = history_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no history path: set $XDG_DATA_HOME or $HOME",
        )
    })?;
    append_to(&path, attempt)
}

/// [`append_attempt`] to an explicit file (tests, overrides).
pub fn append_to(path: &Path, attempt: &Attempt) -> io::Result<()> {
    let line = history::encode_line(attempt).map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{line}")
}

/// Outcome of `--reset-history`.
#[derive(Debug)]
pub enum ResetOutcome {
    /// The file was there and is gone.
    Removed(PathBuf),
    /// Nothing to remove at the resolved path.
    WasAbsent(PathBuf),
    /// No data dir configured — nothing was ever written here.
    NoDataDir,
}

/// Delete the history file (deliberate CLI action; the TUI never offers a
/// destructive key).
pub fn reset_history() -> io::Result<ResetOutcome> {
    let Some(path) = history_path() else {
        return Ok(ResetOutcome::NoDataDir);
    };
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(ResetOutcome::Removed(path)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(ResetOutcome::WasAbsent(path)),
        Err(err) => Err(err),
    }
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

#[cfg(test)]
mod tests;
