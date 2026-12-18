//! Command-line arguments: corpus roots, initial text/mode, filter seeds,
//! and the data profile.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use typetrainer_core::select::Filter;
use typetrainer_core::trial::TrialMode;

use crate::persist;

/// Starting trial mode selectable from the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    /// Practice a whole run (no clock); long texts are cut to the window.
    Whole,
    /// Practice against the clock (`--seconds`).
    Time,
}

#[derive(Debug, Parser)]
#[command(about = "practice typing on real texts", version)]
pub struct Cli {
    /// Extra corpus root to scan; repeatable, later roots win per id.
    /// `$TYPETRAINER_TEXTS` adds more (platform path list).
    #[arg(long = "texts", value_name = "DIR")]
    pub texts: Vec<PathBuf>,
    /// Start on this text id, exact or prefix (e.g. books/en/alice).
    #[arg(long)]
    pub id: Option<String>,
    /// Initial trial mode.
    #[arg(long, value_enum, default_value_t = ModeArg::Whole)]
    pub mode: ModeArg,
    /// Seconds on the time-trial clock.
    #[arg(long, default_value_t = 60)]
    pub seconds: u16,
    /// Target run length, in words: the ceiling on a slice in either mode
    /// (and the length criterion while that row is off).
    #[arg(long, default_value_t = 60)]
    pub window_words: usize,
    /// Only these categories (repeatable); default: all.
    #[arg(long)]
    pub category: Vec<String>,
    /// Only these languages (repeatable); default: all.
    #[arg(long)]
    pub language: Vec<String>,
    /// Drop these id prefixes (repeatable).
    #[arg(long)]
    pub exclude: Vec<String>,
    /// Isolated data and configuration profile (plan `profiles`): its own
    /// attempt store, `recommendation.json` and `keyboard.json`. Without
    /// the flag the default profile is the data directory's root — exactly
    /// the pre-profiles behaviour; any other name gets a private
    /// `<data>/profiles/<name>/`. Names: a-z, A-Z, 0-9, `_`, `-`.
    #[arg(
        short = 'p',
        long = "profile",
        value_name = "NAME",
        value_parser = valid_profile_name
    )]
    pub profile: Option<String>,
    /// Delete the attempt store (and any legacy log) and exit
    /// (deliberate — the TUI has no destructive key).
    #[arg(long)]
    pub reset_history: bool,
    /// Write the reduction-lab tuning feed (attempt log + referenced
    /// text contents) to this file and exit — the export half of the
    /// post-merge tuning protocol, `doc/practice-stats.md`.
    #[arg(long = "stats-lab", value_name = "PATH")]
    pub stats_lab: Option<PathBuf>,
}

impl Cli {
    /// Absolute part of the initial filter; the weighted criteria come from
    /// the saved configuration (or its defaults).
    #[must_use]
    pub fn filter(&self) -> Filter {
        Filter {
            categories: self.category.clone(),
            languages: self.language.clone(),
            include: Vec::new(),
            exclude: self.exclude.clone(),
        }
    }

    /// Initial trial mode.
    #[must_use]
    pub fn trial_mode(&self) -> TrialMode {
        match self.mode {
            ModeArg::Whole => TrialMode::Whole,
            ModeArg::Time => TrialMode::TimeTrial { secs: self.seconds },
        }
    }
}

/// Profile name rule (plan `profiles`): non-empty `[A-Za-z0-9_-]+`. The
/// charset excludes `.` `..` and `/` by construction, so a valid name is
/// always exactly one directory under `profiles/`, never a traversal.
/// Wired as clap `value_parser`: a bad name is a usage error (exit 2),
/// never a path.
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

/// Startup refusal (plan `profiles`): an **explicit** `--profile` together
/// with a non-empty file/dir `$TYPETRAINER_*` override would split one
/// profile's files across two roots — stop loudly instead of silently
/// half-isolating. Returns the first conflicting variable's name; `None`
/// when the combination may start. `$TYPETRAINER_ROOT` is exempt: it is
/// the layout root, so `-p` and it are the intended pair. Without the
/// flag the overrides keep working exactly as before. The env lookup is
/// injected (mirrors `persist::resolve_named`) so the rule is testable.
#[must_use]
pub fn conflicting_env(
    explicit_profile: bool,
    get: impl Fn(&str) -> Option<OsString>,
) -> Option<&'static str> {
    if !explicit_profile {
        return None;
    }
    persist::ENV_PROFILE_CONFLICTS
        .into_iter()
        .find(|var| get(var).is_some_and(|value| !value.is_empty()))
}

#[cfg(test)]
mod tests;
