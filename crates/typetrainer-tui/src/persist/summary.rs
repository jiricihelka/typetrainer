//! Per-profile summaries for the profile-management subcommands (plan
//! `profiles`, M5): how many runs a profile holds and the days of its
//! first and last run.
//!
//! Summaries read the **binary day store** through [`super::load_store`],
//! never [`super::load_history`] — listing profiles must not migrate a
//! legacy log as a hidden side effect. A legacy-only store therefore
//! reports zero runs until the next app start performs the migration.

use std::path::Path;

use typetrainer_stats::history::binary;

use super::{DEFAULT_PROFILE, STORE_DIR_NAME, load_store, valid_profile_name};

/// One profile's practice summary, shaped for the table both
/// `list-profiles` and `delete-profile` print.
#[derive(Debug, PartialEq, Eq)]
pub struct ProfileSummary {
    /// Profile name as listed.
    pub name: String,
    /// Finished attempts in the store.
    pub runs: usize,
    /// UTC day (`YYYY-MM-DD`) of the earliest run, `None` = no runs.
    pub first: Option<String>,
    /// UTC day (`YYYY-MM-DD`) of the latest run, `None` = no runs.
    pub last: Option<String>,
}

/// Summarise one profile by its root directory (read-only, see the module
/// doc). A missing or empty store is simply zero runs and no dates.
#[must_use]
pub fn profile_summary_at(name: &str, profile_dir: &Path) -> ProfileSummary {
    let (attempts, _note) = load_store(&profile_dir.join(STORE_DIR_NAME));
    ProfileSummary {
        name: name.to_owned(),
        runs: attempts.len(),
        first: attempts
            .iter()
            .map(|a| a.finished_at)
            .min()
            .map(binary::day_name),
        last: attempts
            .iter()
            .map(|a| a.finished_at)
            .max()
            .map(binary::day_name),
    }
}

/// Every profile under a data root: `default` first — its root is the
/// data dir itself and it is listed even when empty — then the named
/// profile directories present, alphabetically. Entries that are not
/// directories or fail [`valid_profile_name`] are not profiles and are
/// ignored.
#[must_use]
pub fn profile_summaries(root: &Path) -> Vec<ProfileSummary> {
    let mut named: Vec<ProfileSummary> = std::fs::read_dir(root.join("profiles"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| {
                    let dir = entry.path();
                    if !dir.is_dir() {
                        return None;
                    }
                    let scanned = dir.file_name()?.to_string_lossy().into_owned();
                    let name = valid_profile_name(&scanned).ok()?;
                    Some(profile_summary_at(&name, &dir))
                })
                .collect()
        })
        .unwrap_or_default();
    named.sort_by(|a, b| a.name.cmp(&b.name));
    let mut all = vec![profile_summary_at(DEFAULT_PROFILE, root)];
    all.extend(named);
    all
}
