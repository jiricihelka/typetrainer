//! Command-line arguments: corpus roots, initial text/mode, filter seeds,
//! the data profile, and the profile-management subcommands.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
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
#[command(
    about = "practice typing on real texts",
    version,
    args_conflicts_with_subcommands = true
)]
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
    /// Seed for the run-length target, in words: overrides the `length`
    /// row's target for this run (clamped onto its 20–200 axis). The row's
    /// target is what a run is cut to, whether or not the row pulls picks.
    #[arg(long)]
    pub window_words: Option<usize>,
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
        value_parser = persist::valid_profile_name
    )]
    pub profile: Option<String>,
    /// Skip interactive confirmations: create a missing `-p` profile
    /// without asking, delete a profile without typing its name
    /// (plan `profiles`, M5/M6 — for scripts).
    #[arg(short = 'f', long, global = true)]
    pub force: bool,
    /// Delete the attempt store (and any legacy log) and exit
    /// (deliberate — the TUI has no destructive key).
    #[arg(long)]
    pub reset_history: bool,
    /// Write the reduction-lab tuning feed (attempt log + referenced
    /// text contents) to this file and exit — the export half of the
    /// post-merge tuning protocol, `doc/practice-stats.md`.
    #[arg(long = "stats-lab", value_name = "PATH")]
    pub stats_lab: Option<PathBuf>,
    /// Profile-management commands (list/delete); cannot be combined with
    /// the flags above.
    #[command(subcommand)]
    pub command: Option<Command>,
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
            // The text-set gate rides in from the saved store (main),
            // never from the command line (plan `improved-config`).
            set_nodes: Vec::new(),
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

/// Profile-management subcommands (plan `profiles`, M5). They take no
/// session flags — `args_conflicts_with_subcommands` makes `-p` or an
/// action flag alongside one a usage error — and operate on the profile
/// layout under the resolved data root (`$TYPETRAINER_ROOT` honoured).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// List every profile with its runs and first/last run date, then exit.
    ListProfiles,
    /// Delete a profile and everything under it, then exit. Asks for
    /// confirmation by default: prints the profile's summary and requires
    /// typing its name (`-f` skips the prompt). `default` cannot be
    /// deleted — it is the data dir itself; use `--reset-history`.
    DeleteProfile {
        /// Named profile to delete (same name rule as `-p`).
        #[arg(value_parser = persist::valid_profile_name)]
        name: String,
    },
}

/// Whether starting with an explicit named profile must ask before
/// creating it (plan `profiles`, M6): the prompt exists to catch a typo'd
/// name before a fresh session silently accumulates under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// The profile exists, or `--force` was given — start normally.
    Proceed,
    /// Missing profile on a terminal — ask `create it? [y/N]` first.
    Ask,
    /// Missing profile with no terminal to ask on (CI, pipes) — scripts
    /// opted into the name by running at all, so create without asking.
    CreateQuietly,
}

/// The create-prompt decision, pure so the matrix is unit-tested.
#[must_use]
pub fn create_decision(exists: bool, force: bool, stdin_terminal: bool) -> Gate {
    if exists || force {
        Gate::Proceed
    } else if stdin_terminal {
        Gate::Ask
    } else {
        Gate::CreateQuietly
    }
}

/// A `[y/N]` answer is only yes on `y` or `yes` (any case); anything
/// else — including EOF (`None`) — confirms nothing.
#[must_use]
pub fn answered_yes(answer: Option<&str>) -> bool {
    answer.is_some_and(|line| matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// The delete confirmation: the input line must be exactly the profile's
/// name (surrounding whitespace aside) — typing a name is harder to hit
/// by accident than a bare `y`.
#[must_use]
pub fn confirm_name(answer: Option<&str>, name: &str) -> bool {
    answer.is_some_and(|line| line.trim() == name)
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
