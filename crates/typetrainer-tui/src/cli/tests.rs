//! CLI parsing tests: the profile name rule and the env-conflict refusal.

use std::collections::HashMap;
use std::ffi::OsString;

use clap::Parser;

use super::*;
use crate::persist::valid_profile_name;

fn env(map: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, String> = map
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).map(OsString::from)
}

#[test]
fn profile_names_accept_the_documented_charset() {
    for ok in ["default", "rust-drill", "A_b-9", "x"] {
        assert_eq!(valid_profile_name(ok), Ok(ok.to_owned()), "{ok} is fine");
    }
    for bad in ["", ".", "..", "a/b", "a b", "a.b", "~/x", "drillé"] {
        assert!(valid_profile_name(bad).is_err(), "{bad} is not a name");
    }
}

#[test]
fn the_flag_parses_and_validates() {
    let cli = Cli::try_parse_from(["tt"]).expect("plain start");
    assert_eq!(cli.profile, None, "no flag: the implicit default profile");
    let cli = Cli::try_parse_from(["tt", "-p", "drill"]).expect("short form");
    assert_eq!(cli.profile.as_deref(), Some("drill"));
    let cli = Cli::try_parse_from(["tt", "--profile", "drill-2"]).expect("long form");
    assert_eq!(cli.profile.as_deref(), Some("drill-2"));
    let err = Cli::try_parse_from(["tt", "-p", "../escape"]).expect_err("traversal is refused");
    assert_eq!(err.kind(), clap::error::ErrorKind::ValueValidation);
}

#[test]
fn only_an_explicit_profile_conflicts_with_the_overrides() {
    for var in persist::ENV_PROFILE_CONFLICTS {
        assert_eq!(
            conflicting_env(true, env(&[(var, "/tmp/x")])),
            Some(var),
            "-p plus ${var} would split the profile across roots"
        );
        assert_eq!(
            conflicting_env(false, env(&[(var, "/tmp/x")])),
            None,
            "without the flag the override keeps working as always"
        );
        assert_eq!(
            conflicting_env(true, env(&[(var, "")])),
            None,
            "an empty override counts as unset"
        );
    }
    assert_eq!(
        conflicting_env(true, env(&[("TYPETRAINER_TEXTS", "/tmp/t")])),
        None,
        "the corpus root is input, not profile data"
    );
    assert_eq!(
        conflicting_env(true, env(&[(persist::ENV_ROOT, "/tmp/rt")])),
        None,
        "the root IS the layout root — `-p` and it are the intended pair"
    );
    assert!(
        !persist::ENV_PROFILE_CONFLICTS.contains(&persist::ENV_ROOT),
        "and it is not in the conflict list"
    );
    assert_eq!(conflicting_env(true, env(&[])), None);
}

#[test]
fn the_management_subcommands_parse() {
    let cli = Cli::try_parse_from(["tt", "list-profiles"]).expect("list");
    assert!(
        matches!(cli.command, Some(Command::ListProfiles)),
        "kebab-case from the variant name"
    );
    let cli = Cli::try_parse_from(["tt", "delete-profile", "drill"]).expect("delete");
    match cli.command {
        Some(Command::DeleteProfile { ref name }) => assert_eq!(name, "drill"),
        other => panic!("expected delete-profile, got {other:?}"),
    }
    let err = Cli::try_parse_from(["tt", "delete-profile", "../escape"]).expect_err("name rule");
    assert_eq!(err.kind(), clap::error::ErrorKind::ValueValidation);
    assert!(
        Cli::try_parse_from(["tt", "delete-profile"]).is_err(),
        "the name is required"
    );
}

#[test]
fn subcommands_run_alone_not_with_session_flags() {
    for args in [
        ["tt", "-p", "drill", "list-profiles"],
        ["tt", "--reset-history", "delete-profile", "x"],
        ["tt", "--stats-lab", "/tmp/f", "list-profiles"],
    ] {
        let err = Cli::try_parse_from(args).expect_err("a subcommand runs alone");
        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::ArgumentConflict,
            "{args:?}"
        );
    }
    let cli = Cli::try_parse_from(["tt", "delete-profile", "x", "-f"]).expect("-f after");
    assert!(cli.force, "global: -f reads naturally after the subcommand");
    let err = Cli::try_parse_from(["tt", "-f", "list-profiles"]).expect_err("before: still a flag");
    assert_eq!(
        err.kind(),
        clap::error::ErrorKind::ArgumentConflict,
        "the guard keeps its word: with a subcommand, no flag precedes it"
    );
}

#[test]
fn create_prompt_matrix() {
    assert_eq!(
        create_decision(true, false, true),
        Gate::Proceed,
        "an existing profile never asks"
    );
    assert_eq!(create_decision(true, false, false), Gate::Proceed);
    assert_eq!(
        create_decision(false, true, true),
        Gate::Proceed,
        "-f never asks"
    );
    assert_eq!(create_decision(false, true, false), Gate::Proceed);
    assert_eq!(
        create_decision(false, false, true),
        Gate::Ask,
        "a typo on a terminal is caught"
    );
    assert_eq!(
        create_decision(false, false, false),
        Gate::CreateQuietly,
        "non-TTY always creates (owner rule)"
    );
}

#[test]
fn confirmations_answer_only_on_their_exact_shape() {
    for yes in ["y", "Y", "yes", "Yes", "  y  \n"] {
        assert!(answered_yes(Some(yes)), "'{yes}' is a yes");
    }
    for no in ["", "\n", "n", "no", "yep", "y es"] {
        assert!(!answered_yes(Some(no)), "'{no}' is not a yes");
    }
    assert!(!answered_yes(None), "EOF is not a yes");
    assert!(
        confirm_name(Some("drill\n"), "drill"),
        "typing the name confirms"
    );
    assert!(confirm_name(Some("  drill "), "drill"));
    for wrong in ["drill2", "Drill", "y", "", "default"] {
        assert!(
            !confirm_name(Some(wrong), "drill"),
            "'{wrong}' is not 'drill'"
        );
    }
    assert!(!confirm_name(None, "drill"), "EOF deletes nothing");
}
