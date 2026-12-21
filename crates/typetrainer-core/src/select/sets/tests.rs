//! Unit tests for [`super::sets`] — node membership and the set store.

use super::*;
use crate::select::Settings;

fn set(nodes: &[&str]) -> TextSet {
    TextSet {
        name: "winter".into(),
        nodes: nodes.iter().map(|n| (*n).to_owned()).collect(),
    }
}

#[test]
fn a_node_covers_its_subtree_and_nothing_beside_it() {
    let s = set(&["songs/en"]);
    assert!(s.contains("songs/en"), "the node is its own member");
    assert!(s.contains("songs/en/carol"), "every text below joins");
    assert!(!s.contains("songs/enx"), "a prefix is not a directory");
    assert!(!s.contains("songs/de/carol"), "the sibling stays out");
    assert!(!s.contains("songs"), "an ancestor is not a member");
    assert!(s.covers("songs/en/carol"), "a member text is wholly in");
    assert!(!s.covers("songs"), "partly covered is not covered");
    assert!(
        !TextSet::default().covers("songs/en"),
        "an empty set covers nothing, not even its own emptiness"
    );
}

#[test]
fn add_keeps_the_stored_paths_minimal() {
    let mut s = set(&["songs/en"]);
    s.add("songs/en/carol");
    assert_eq!(
        s.nodes,
        ["songs/en"],
        "a path under a stored one adds nothing"
    );
    s.add("books");
    assert!(s.contains("books/en/dune") && s.contains("songs/en/carol"));
    s.add("songs");
    assert_eq!(
        s.nodes,
        ["books", "songs"],
        "a parent swallows its children"
    );
}

#[test]
fn remove_takes_the_subtree_out_and_splits_an_ancestor() {
    let mut s = set(&["songs/en", "books"]);
    s.remove("songs/en", |_| vec![]);
    assert_eq!(s.nodes, ["books"], "the exactly stored path is simply out");

    // A cut through a stored ancestor replaces it with the branches
    // beside the cut, level by level, as the corpus enumerates them.
    let mut s = set(&["songs"]);
    s.remove("songs/en", |dir| match dir {
        "songs" => vec!["en".into(), "de".into()],
        _ => vec![],
    });
    assert_eq!(s.nodes, ["songs/de"], "only the cut branch went");
    assert!(s.contains("songs/de/x") && !s.contains("songs/en/y"));

    // A cut several levels deep spares siblings on every level.
    let mut s = set(&["songs"]);
    s.remove("songs/en/carol", |dir| match dir {
        "songs" => vec!["en".into(), "de".into()],
        "songs/en" => vec!["carol".into(), "dune".into()],
        _ => vec![],
    });
    assert!(
        s.contains("songs/de/a") && s.contains("songs/en/dune") && !s.contains("songs/en/carol/p1"),
        "{:?}",
        s.nodes
    );

    // With nothing to enumerate an ancestor's unlisted siblings are
    // unrecoverable — but an explicitly stored deeper path survives.
    let mut s = set(&["songs", "songs/en/carol/sheet2"]);
    s.remove("songs/en/carol", |_| vec![]);
    assert_eq!(s.nodes, ["songs/en/carol/sheet2"]);
}

#[test]
fn toggle_moves_a_whole_part_in_and_out() {
    let mut s = set(&["songs/en"]);
    assert!(
        !s.toggle("songs/en", |_| vec![]),
        "covered means the toggle takes it out"
    );
    assert!(s.nodes.is_empty(), "the toggle took the covered part out");
    assert!(
        s.toggle("songs", |_| vec![]),
        "and puts the whole subtree back in"
    );
    assert_eq!(s.nodes, ["songs"]);
    assert!(
        !s.toggle("songs", |_| vec![]),
        "the second press empties it"
    );
}

#[test]
fn the_store_refuses_reserved_duplicate_and_blank_names() {
    let mut sets = TextSets::default();
    assert!(!sets.add_set("default"), "the reserved name is locked");
    assert!(!sets.add_set("  "), "a blank name names nothing");
    assert!(sets.add_set(" winter "), "a real name trims in");
    assert_eq!(sets.sets[0].name, "winter");
    assert!(!sets.add_set("winter"), "names are unique");
}

#[test]
fn rename_follows_the_gate_and_default_stays_locked() {
    let mut sets = TextSets::default();
    assert!(sets.add_set("winter") && sets.add_set("spring"));
    sets.active = "winter".into();
    assert!(sets.rename("winter", "xmas"), "the active set can move");
    assert_eq!(sets.active, "xmas", "and the gate follows its name");
    assert!(!sets.rename("xmas", "spring"), "a taken name is refused");
    assert!(!sets.rename("xmas", "default"), "so is the reserved one");
    assert!(!sets.rename("default", "anything"), "default has no entry");
    assert!(!sets.rename("ghost", "x"), "and neither has a missing set");
    assert_eq!(sets.active, "xmas", "a refused rename changes nothing");
}

#[test]
fn deleting_the_active_set_releases_the_gate() {
    let mut sets = TextSets::default();
    assert!(sets.add_set("winter"));
    sets.active = "winter".into();
    assert!(!sets.remove_set("default"), "default cannot be deleted");
    assert!(!sets.remove_set("ghost"), "so can nothing");
    assert!(sets.remove_set("winter"));
    assert!(sets.is_default(), "the pool releases when its gate dies");
    assert!(sets.is_empty(), "and the store reads as untouched again");
}

#[test]
fn the_default_set_gates_nothing_else_gates_its_members() {
    let mut sets = TextSets::default();
    assert!(
        sets.contains("anything/at/all"),
        "default admits everything"
    );
    assert!(sets.add_set("winter"));
    sets.active = "winter".into();
    assert!(
        !sets.contains("songs/en/carol"),
        "an empty set admits nothing"
    );
    let s = sets.find_mut("winter").expect("just created");
    s.add("songs/en");
    assert!(sets.contains("songs/en/carol"));
    assert!(!sets.contains("songs/de/carol"));
    assert!(sets.active_set().is_some());
    sets.active = TextSets::DEFAULT.into();
    assert!(sets.active_set().is_none(), "default has no set behind it");
    assert!(sets.contains("songs/de/carol"), "and lets it all back in");
}

#[test]
fn a_broken_store_sanitizes_to_what_it_can_stand() {
    let dirty = TextSets {
        sets: vec![
            TextSet {
                name: String::new(),
                nodes: vec!["songs".into()],
            },
            TextSet {
                name: "default".into(),
                nodes: vec![],
            },
            TextSet {
                name: "winter".into(),
                nodes: vec!["songs".into()],
            },
            TextSet {
                name: "winter".into(),
                nodes: vec![],
            },
        ],
        active: "ghost".into(),
    };
    let clean = dirty.sanitized();
    assert_eq!(clean.sets.len(), 1, "nameless, reserved, duplicates: out");
    assert_eq!(clean.active, TextSets::DEFAULT, "a dangling gate drops");
    assert!(clean.is_default());
}

#[test]
fn the_file_holds_the_two_v3_members_or_says_nothing() {
    // A plain file stays the v2 shape: neither member is written.
    let plain = Settings::default().to_json().expect("json");
    assert!(!plain.contains("sets"), "{plain}");
    assert!(!plain.contains("active"), "{plain}");

    // A set written to disk rides under `sets`, the gate under `active`.
    let mut sets = TextSets::default();
    assert!(sets.add_set("winter"));
    sets.find_mut("winter")
        .expect("just created")
        .add("songs/en");
    sets.active = "winter".into();
    let want = Settings {
        sets,
        ..Settings::default()
    };
    let text = want.to_json().expect("json");
    assert!(
        text.contains("\"winter\"") && text.contains("\"songs/en\""),
        "{text}"
    );
    assert_eq!(Settings::from_json(&text).expect("round trip"), want);

    // A v2 file (neither member) loads as no sets, gate default.
    let old = Settings::from_json(r#"{"v":2,"profiles":{"prose":{}}}"#).expect("v2");
    assert!(old.sets.is_empty() && old.sets.is_default());

    // Garbage in the members is swallowed, not fatal — even a dangling
    // gate falls back to the open pool.
    let junk = Settings::from_json(r#"{"sets":"not a list","active":"ghost"}"#)
        .expect("garbage is tolerated");
    assert!(junk.sets.is_empty() && junk.sets.is_default());
    let dangling =
        Settings::from_json(r#"{"sets":[{"name":"winter","nodes":[]}],"active":"winter-x"}"#)
            .expect("a misspelled gate");
    assert_eq!(dangling.sets.sets.len(), 1, "the set itself survives");
    assert!(dangling.sets.is_default(), "the gate does not");
}
