//! Command-line arguments: corpus roots, initial text/mode, filter seeds.

use std::path::PathBuf;

use clap::{Parser, ValueEnum};
use typetrainer_core::select::Filter;
use typetrainer_core::trial::TrialMode;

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
