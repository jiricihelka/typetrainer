//! CLI parsing tests: the profile name rule and the env-conflict refusal.

use std::collections::HashMap;
use std::ffi::OsString;

use clap::Parser;

use super::*;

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
