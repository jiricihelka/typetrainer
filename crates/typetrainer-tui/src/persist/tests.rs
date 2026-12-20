//! Unit tests for [`super::persist`] — env rules via injected lookups,
//! file round-trips via a temp dir (never the real `$HOME`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use typetrainer_core::engine::Session;
use typetrainer_core::select::{Dial, RecoConfig, RowSet, Settings, Sources, Weight};
use typetrainer_core::trial::{Trial, TrialMode};
use typetrainer_stats::history::{Attempt, KeyRecord, ModeTag};

use super::*;

struct TempFile(PathBuf);

impl TempFile {
    fn new(tag: &str) -> Self {
        Self::with_ext(tag, "jsonl")
    }

    /// Same, with a chosen extension (the configuration file is `.json`).
    fn with_ext(tag: &str, ext: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "typetrainer-persist-{tag}-{}-{n}.{ext}",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn env(map: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, String> = map
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |key| map.get(key).map(OsString::from)
}

#[test]
fn env_var_wins_over_xdg_and_home() {
    let path = resolve_path(
        env(&[
            ("TYPETRAINER_HISTORY", "/tmp/h.jsonl"),
            ("XDG_DATA_HOME", "/tmp/xdg"),
            ("HOME", "/tmp/home"),
        ]),
        DEFAULT_PROFILE,
    )
    .expect("resolved");
    assert_eq!(path, PathBuf::from("/tmp/h.jsonl"));
}

#[test]
fn xdg_data_home_is_the_primary_default() {
    let path =
        resolve_path(env(&[("XDG_DATA_HOME", "/tmp/xdg")]), DEFAULT_PROFILE).expect("resolved");
    assert_eq!(path, PathBuf::from("/tmp/xdg/typetrainer/history.jsonl"));
}

#[test]
fn home_falls_back_to_local_share() {
    let path = resolve_path(env(&[("HOME", "/tmp/home")]), DEFAULT_PROFILE).expect("resolved");
    assert_eq!(
        path,
        PathBuf::from("/tmp/home/.local/share/typetrainer/history.jsonl")
    );
}

#[test]
fn empty_env_vars_do_not_count_and_none_means_nowhere() {
    assert_eq!(
        resolve_path(
            env(&[("XDG_DATA_HOME", ""), ("HOME", "/tmp/home")]),
            DEFAULT_PROFILE
        ),
        Some(PathBuf::from(
            "/tmp/home/.local/share/typetrainer/history.jsonl"
        ))
    );
    assert_eq!(resolve_path(env(&[]), DEFAULT_PROFILE), None);
}

fn attempt(id: &str) -> Attempt {
    Attempt {
        finished_at: 1_766_000_000,
        text_id: id.to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: 11,
        dur_s: 3.2,
        wpm: 41.25,
        acc: 0.909_090_909_090_909,
        keys: vec![
            KeyRecord::correct(0.1, 0),
            KeyRecord::wrong(0.2, 1, 'x'),
            KeyRecord::correct(0.3, 1),
        ],
    }
}

/// Write attempts as a v1 JSONL log — the migration's input.
fn write_v1(path: &Path, attempts: &[Attempt]) {
    let lines: Vec<String> = attempts
        .iter()
        .map(|a| history::encode_line(a).expect("json"))
        .collect();
    std::fs::write(path, format!("{}\n", lines.join("\n"))).expect("write v1 log");
}

#[test]
fn a_migrated_log_and_new_trials_read_back_intact() {
    let store = TempStore::new("restart");
    let legacy = TempFile::new("restart");
    write_v1(
        &legacy.0,
        &[attempt("books/en/one"), attempt("books/en/two")],
    );
    let _ = migrate_at(&legacy.0, &store.0);
    // Run 2: a new trial lands in the migrated day file…
    append_store(&store.0, &attempt("books/en/three")).expect("append 3");
    // …and Run 3 loads all three back, oldest first.
    let (attempts, warning) = load_store(&store.0);
    assert!(warning.is_none(), "clean store: {warning:?}");
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[0], attempt("books/en/one"));
    assert_eq!(attempts[2].text_id, "books/en/three");
}

#[test]
fn append_creates_parent_dirs_lazily() {
    let base = TempStore::new("nested");
    let dir = base.0.join("deep/deeper/history");
    append_store(&dir, &attempt("books/en/one")).expect("append into new dirs");
    let (attempts, _) = load_store(&dir);
    assert_eq!(attempts.len(), 1);
}

#[test]
fn a_migration_survives_a_corrupt_v1_tail_and_says_so() {
    let store = TempStore::new("migrjunk");
    let legacy = TempFile::new("migrjunk");
    let good = history::encode_line(&attempt("books/en/one")).expect("json");
    std::fs::write(&legacy.0, format!("{good}\n{{\"v\":1,\"t\":17")).expect("write");
    let note = migrate_at(&legacy.0, &store.0).expect("the skip is reported");
    assert!(
        note.contains("migration:") && note.contains("1 line(s) skipped"),
        "{note}"
    );
    assert!(!legacy.0.exists(), "even a half-readable log retires…");
    assert!(bak_path(&legacy.0).is_file(), "…into the backup");
    let (loaded, note) = load_store(&store.0);
    assert_eq!(loaded.len(), 1, "the good line made it across");
    assert_eq!(note, None);
    let _ = std::fs::remove_file(bak_path(&legacy.0));
}

#[test]
fn record_adapts_a_driven_session() {
    let trial = Trial {
        text_id: "books/en/one".to_owned(),
        title: "one".to_owned(),
        text: "abc".to_owned(),
        start: 0,
        mode: TrialMode::TimeTrial { secs: 30 },
        slice_label: None,
    };
    let mut session = Session::new("abc");
    session.on_char('a');
    session.on_char('q'); // miss at pos 1, cursor advances (engine rule)
    session.on_backspace();
    session.on_char('b'); // retry pos 1
    session.on_char('c'); // finish
    assert!(session.is_finished());

    let attempt = record(&trial, &session, 4242);
    assert_eq!(attempt.text_id, "books/en/one");
    assert_eq!(attempt.mode, ModeTag::TimeTrial { secs: 30 });
    assert_eq!((attempt.start, attempt.len), (0, 3));
    assert_eq!(attempt.finished_at, 4242);
    assert!((attempt.acc - 0.75).abs() < 1e-9, "4 keys, 3 hits");
    assert!(attempt.wpm > 0.0, "frozen at finish");
    let positions: Vec<usize> = attempt.keys.iter().map(|k| k.pos).collect();
    assert_eq!(positions, [0, 1, 1, 2]);
    assert_eq!(attempt.keys[1].typed, Some('q'));
    assert!(attempt.keys.iter().all(|k| k.typed.is_none() == k.ok));
}

#[test]
fn record_shifts_positions_through_the_slice_start() {
    // A slice of a longer text typed as "abc" must be recorded against
    // the FULL text so attribution walks one sequence for all slices (M3).
    let trial = Trial {
        text_id: "books/en/one".to_owned(),
        title: "one".to_owned(),
        text: "abc".to_owned(),
        start: 4,
        mode: TrialMode::Whole,
        slice_label: None,
    };
    let mut session = Session::new("abc");
    session.on_char('a');
    session.on_char('b');
    session.on_char('c');
    let attempt = record(&trial, &session, 7);
    assert_eq!((attempt.start, attempt.len), (4, 3));
    assert_eq!(
        attempt.keys.iter().map(|k| k.pos).collect::<Vec<_>>(),
        [4, 5, 6],
        "positions address the full text"
    );
}

#[test]
fn keyboard_path_follows_the_same_env_rules() {
    let path = resolve_named(
        env(&[
            ("TYPETRAINER_KEYBOARD", "/tmp/kbd.json"),
            ("XDG_DATA_HOME", "/tmp/xdg"),
        ]),
        ENV_KEYBOARD,
        "keyboard.json",
        DEFAULT_PROFILE,
    )
    .expect("env wins");
    assert_eq!(path, PathBuf::from("/tmp/kbd.json"));
    let path = resolve_named(
        env(&[("XDG_DATA_HOME", "/tmp/xdg")]),
        ENV_KEYBOARD,
        "keyboard.json",
        DEFAULT_PROFILE,
    )
    .expect("default name under the data dir");
    assert_eq!(path, PathBuf::from("/tmp/xdg/typetrainer/keyboard.json"));
    assert_eq!(
        resolve_named(
            env(&[("TYPETRAINER_KEYBOARD", "")]),
            ENV_KEYBOARD,
            "keyboard.json",
            DEFAULT_PROFILE,
        ),
        None,
        "an empty override is no override"
    );
}

#[test]
fn keyboard_profile_at_reads_valid_files() {
    let file = TempFile::new("kbd-ok");
    std::fs::write(&file.0, r#"{"name": "mine", "keys": {"b": "left-index"}}"#)
        .expect("write layout");
    let (profile, warning) = keyboard_profile_at(Some(file.0.as_path()));
    assert_eq!(profile.name(), "mine");
    assert!(warning.is_none(), "a valid file is silent");
}

#[test]
fn keyboard_profile_at_falls_back_broken_and_absent() {
    let file = TempFile::new("kbd-broken");
    std::fs::write(&file.0, "{ not json").expect("write junk");
    let (profile, warning) = keyboard_profile_at(Some(file.0.as_path()));
    assert_eq!(
        profile.name(),
        "us-qwerty",
        "broken file cannot brick selection"
    );
    let warning = warning.expect("a broken file warns");
    assert!(
        warning.contains("keyboard layout"),
        "names the failure: {warning}"
    );

    let (profile, warning) = keyboard_profile_at(None);
    assert_eq!(profile.name(), "us-qwerty");
    assert!(
        warning.is_none(),
        "absent file is the plain default, no note"
    );
}

#[test]
fn lab_feed_exports_a_temp_history_intact() {
    let hist = TempFile::new("feed-hist");
    let feed = TempFile::new("feed-out");
    write_v1(
        &hist.0,
        &[
            attempt("books/en/one"),
            attempt("books/en/gone"),
            attempt("books/en/one"),
        ],
    );
    let text = std::fs::read_to_string(&hist.0).expect("read log");
    let (attempts, warning) = history::parse_log(&text);
    assert!(warning.is_none(), "clean history: {warning:?}");
    let texts = [("books/en/one", "aa bb\n\ncc dd")];
    let export = export_lab(&feed.0, &attempts, |id| {
        texts
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, t)| (*t).to_owned())
    })
    .expect("export");
    assert_eq!(export.summary.attempts, 3);
    assert_eq!(export.summary.texts, 1, "each referenced text once");
    assert_eq!(export.summary.missing, vec!["books/en/gone".to_owned()]);
    let src = std::fs::read_to_string(&feed.0).expect("read feed");
    let parsed = reduction_lab::parse_feed(&src);
    assert!(parsed.exported_at > 0, "the header stamps the clock");
    assert_eq!(
        parsed.texts,
        vec![("books/en/one".to_owned(), "aa bb\n\ncc dd".to_owned())]
    );
    assert_eq!(parsed.attempts, attempts, "records survive bit-exactly");
}

#[test]
fn config_path_follows_the_history_rules() {
    assert_eq!(
        resolve_named(
            env(&[
                ("TYPETRAINER_CONFIG", "/tmp/reco.json"),
                ("XDG_DATA_HOME", "/tmp/xdg"),
            ]),
            ENV_CONFIG,
            "recommendation.json",
            DEFAULT_PROFILE,
        ),
        Some(PathBuf::from("/tmp/reco.json")),
        "the override wins"
    );
    assert_eq!(
        resolve_named(
            env(&[("XDG_DATA_HOME", "/tmp/xdg")]),
            ENV_CONFIG,
            "recommendation.json",
            DEFAULT_PROFILE,
        ),
        Some(PathBuf::from("/tmp/xdg/typetrainer/recommendation.json")),
        "beside the attempt log"
    );
    assert_eq!(
        resolve_named(
            env(&[("HOME", "/tmp/home")]),
            ENV_CONFIG,
            "recommendation.json",
            DEFAULT_PROFILE,
        ),
        Some(PathBuf::from(
            "/tmp/home/.local/share/typetrainer/recommendation.json"
        ))
    );
    assert_eq!(
        resolve_named(env(&[]), ENV_CONFIG, "recommendation.json", DEFAULT_PROFILE),
        None,
        "no data dir: a configuration lives for one run"
    );
}

#[test]
fn criteria_round_trip_through_the_file() {
    let file = TempFile::with_ext("cfg", "json");
    let want = Settings {
        config: RecoConfig {
            prose: RowSet {
                length: Dial {
                    weight: Weight::Requirement,
                    target: 120.0,
                },
                novelty: Dial {
                    weight: Weight::Advice,
                    target: 0.0,
                },
                ..RowSet::default()
            },
            ..RecoConfig::default()
        },
        sources: Sources {
            languages: vec!["en".into()],
            categories: vec!["songs".into()],
        },
        ..Settings::default()
    };
    save_settings_to(&file.0, &want).expect("write");
    let (got, note) = settings_at(Some(&file.0));
    assert_eq!(got, want, "criteria and source selection survive the file");
    assert_eq!(note, None, "a readable file says nothing");
    let src = std::fs::read_to_string(&file.0).expect("read");
    assert!(
        src.contains("\"v\": 3"),
        "the file names its version: {src}"
    );
    assert!(src.contains('\n'), "pretty-printed for a human: {src}");
}

#[test]
fn an_absent_config_is_the_plain_defaults() {
    let (cfg, note) = settings_at(None);
    assert_eq!(cfg, Settings::default());
    assert_eq!(note, None, "a fresh user is not a warning");
    let missing = TempFile::with_ext("cfggone", "json");
    let (cfg, note) = settings_at(Some(&missing.0));
    assert_eq!(cfg, Settings::default());
    assert_eq!(note, None, "the file appearing later is normal");
}

#[test]
fn a_junk_config_is_defaulted_and_reported() {
    let file = TempFile::with_ext("cfgjunk", "json");
    std::fs::write(&file.0, "{ not json").expect("write junk");
    let (cfg, note) = settings_at(Some(&file.0));
    assert_eq!(
        cfg,
        Settings::default(),
        "a broken preference never blocks the run"
    );
    let note = note.expect("the user is told why their rows reset");
    assert!(note.contains("default criteria"), "{note}");
    assert!(
        note.contains(&file.0.display().to_string()),
        "the note names the file: {note}"
    );
}

#[test]
fn saving_creates_the_data_dir() {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("typetrainer-cfgdir-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("typetrainer").join("recommendation.json");
    save_settings_to(&path, &Settings::default()).expect("the file creates its dir");
    let (got, note) = settings_at(Some(&path));
    assert_eq!(got, Settings::default());
    assert_eq!(note, None);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn a_v1_file_loads_into_the_prose_profile() {
    // Every file written before per-kind profiles is flat rows — a v1 body
    // read at startup must become the *prose* profile with code left at the
    // built-ins, not junk and not a warning.
    let file = TempFile::with_ext("cfgv1", "json");
    std::fs::write(
        &file.0,
        r#"{"v":1,"length":{"weight":"requirement","target":120},
            "novelty":{"weight":"advice"},"sources":{"languages":["de"]}}"#,
    )
    .expect("write a v1 file");
    let (got, note) = settings_at(Some(&file.0));
    assert_eq!(note, None, "the old shape is readable, not a note");
    assert_eq!(got.config.prose.length.weight, Weight::Requirement);
    assert_eq!(got.config.prose.length.target, 120.0);
    assert_eq!(got.config.prose.novelty.weight, Weight::Advice);
    assert_eq!(
        got.config.code,
        RecoConfig::default().code,
        "the code profile starts at the built-ins"
    );
    assert_eq!(got.sources.languages, ["de"], "the selection rode along");
}

/// Scratch store directory (auto-cleaned), same contract as [`TempFile`].
struct TempStore(PathBuf);

impl TempStore {
    fn new(tag: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "typetrainer-store-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }

    fn day_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .expect("store exists")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_store_dir_follows_the_env_rules() {
    assert_eq!(
        resolve_dir(
            env(&[
                ("TYPETRAINER_HISTORY_DIR", "/tmp/store"),
                ("XDG_DATA_HOME", "/tmp/xdg"),
            ]),
            DEFAULT_PROFILE,
        ),
        Some(PathBuf::from("/tmp/store")),
        "the dedicated override wins"
    );
    assert_eq!(
        resolve_dir(env(&[("XDG_DATA_HOME", "/tmp/xdg")]), DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/xdg/typetrainer/history")),
        "a directory beside the legacy log"
    );
    assert_eq!(
        resolve_dir(
            env(&[("TYPETRAINER_HISTORY", "/tmp/dev/h.jsonl")]),
            DEFAULT_PROFILE
        ),
        Some(PathBuf::from("/tmp/dev/history")),
        "one dev override redirects the whole store"
    );
    assert_eq!(
        resolve_dir(env(&[]), DEFAULT_PROFILE),
        None,
        "no data dir, no store"
    );
}

#[test]
fn each_utc_day_gets_its_own_file_oldest_first() {
    let store = TempStore::new("days");
    let today = attempt("books/en/one");
    let yesterday = Attempt {
        finished_at: today.finished_at - 86_400,
        ..attempt("books/en/two")
    };
    let later = Attempt {
        text_id: "books/en/three".to_owned(),
        ..attempt("unused")
    };
    append_store(&store.0, &today).expect("append today");
    append_store(&store.0, &yesterday).expect("append yesterday");
    append_store(&store.0, &later).expect("a second trial, same day");
    let expected = [
        format!("{}.bin", binary::day_name(yesterday.finished_at)),
        format!("{}.bin", binary::day_name(today.finished_at)),
    ];
    assert_eq!(store.day_names(), expected, "one file per UTC day");
    let bytes = std::fs::read(store.0.join(&expected[1])).expect("today's file");
    assert_eq!(
        bytes
            .windows(binary::HEADER.len())
            .filter(|w| *w == binary::HEADER)
            .count(),
        1,
        "the header is written once, not once per append"
    );
    let (loaded, note) = load_store(&store.0);
    assert_eq!(note, None, "a clean store is silent: {note:?}");
    assert_eq!(loaded.len(), 3);
    assert_eq!(loaded[0].text_id, "books/en/two", "oldest day first");
}

#[test]
fn an_absent_store_is_a_fresh_user() {
    let (attempts, note) = load_store(Path::new("/nonexistent-dir-42/history"));
    assert_eq!(attempts, Vec::new());
    assert_eq!(note, None, "fresh user, no warning");
}

#[test]
fn a_junk_day_is_named_and_the_others_still_load() {
    let store = TempStore::new("junk");
    std::fs::create_dir_all(&store.0).expect("dir");
    std::fs::write(store.0.join("2026-12-01.bin"), b"TTH1\x09").expect("future version");
    append_store(&store.0, &attempt("books/en/one")).expect("a good day");
    let (loaded, note) = load_store(&store.0);
    assert_eq!(loaded.len(), 1, "the readable day survives its neighbour");
    let note = note.expect("the broken day is reported");
    assert!(
        note.contains("2026-12-01.bin") && note.contains("version 9"),
        "{note}"
    );
}

#[test]
fn a_replicated_attempt_loads_once() {
    // The fingerprint of a migration that crashed before its rename: the
    // same trial sits in two day files. First copy wins, the note counts.
    let store = TempStore::new("dupes");
    let a = attempt("books/en/one");
    append_store(&store.0, &a).expect("original");
    let mut forged = binary::HEADER.to_vec();
    forged.extend_from_slice(&binary::encode_row(&a));
    std::fs::write(store.0.join("1999-01-01.bin"), forged).expect("forged day");
    let (loaded, note) = load_store(&store.0);
    assert_eq!(loaded, [a]);
    let note = note.expect("note");
    assert!(note.contains("1 duplicate"), "{note}");
}

#[test]
fn reset_clears_the_store_the_log_and_the_backup() {
    let store = TempStore::new("reset");
    append_store(&store.0, &attempt("books/en/one")).expect("row");
    let legacy = TempFile::new("reset");
    std::fs::write(&legacy.0, "v1 junk").expect("legacy file");
    let bak = bak_path(&legacy.0);
    std::fs::write(&bak, "old backup").expect("bak file");
    let outcome = reset_at(&store.0, Some(&legacy.0)).expect("reset");
    assert!(matches!(outcome, ResetOutcome::Removed(_)), "{outcome:?}");
    assert!(
        !store.0.exists() && !legacy.0.exists() && !bak.exists(),
        "a wipe is a wipe"
    );
    let outcome = reset_at(&store.0, Some(&legacy.0)).expect("reset again");
    assert!(matches!(outcome, ResetOutcome::WasAbsent(_)), "{outcome:?}");
    let _ = std::fs::remove_file(&bak);
}

#[test]
fn a_v1_log_migrates_once_into_day_files() {
    let store = TempStore::new("migrate");
    let legacy = TempFile::new("migrate");
    write_v1(
        &legacy.0,
        &[attempt("books/en/one"), attempt("books/en/two")],
    );

    let note = migrate_at(&legacy.0, &store.0).expect("the user is told");
    assert!(note.contains("2 attempt(s)"), "{note}");
    assert!(!legacy.0.exists(), "the old log retires…");
    assert!(
        bak_path(&legacy.0).is_file(),
        "…as the user's untouched backup"
    );
    assert_eq!(
        store.day_names(),
        [format!(
            "{}.bin",
            binary::day_name(attempt("x").finished_at)
        )]
    );
    let (loaded, note) = load_store(&store.0);
    assert_eq!(loaded.len(), 2, "the attempts live in the store now");
    assert_eq!(note, None);

    // A later start: no log, so nothing to migrate and nothing to add.
    assert_eq!(migrate_at(&legacy.0, &store.0), None);
    let (again, note) = load_store(&store.0);
    assert_eq!(again, loaded);
    assert_eq!(note, None, "steady starts are silent");

    // The crash window: a renamed-away log that exists again replays, and
    // the loader's dedup absorbs the copies.
    write_v1(&legacy.0, &[attempt("books/en/one")]);
    let _ = migrate_at(&legacy.0, &store.0);
    let (deduped, note) = load_store(&store.0);
    assert_eq!(deduped, loaded, "the replay changes nothing");
    let note = note.expect("but it is noticed");
    assert!(note.contains("1 duplicate"), "{note}");
    let _ = std::fs::remove_file(bak_path(&legacy.0));
}

// ---- profiles (plan `profiles`) ----

#[test]
fn the_default_profile_is_the_data_root_itself() {
    assert_eq!(
        profile_root(env(&[("XDG_DATA_HOME", "/tmp/xdg")]), DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/xdg/typetrainer")),
        "`default` adds no directory — exactly today's layout"
    );
    assert_eq!(
        profile_root(env(&[("HOME", "/tmp/home")]), DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/home/.local/share/typetrainer"))
    );
    assert_eq!(profile_root(env(&[]), "x"), None, "no data dir, no root");
}

#[test]
fn a_named_profile_lives_under_profiles_for_every_surface() {
    let xdg = || env(&[("XDG_DATA_HOME", "/tmp/xdg")]);
    let base = "/tmp/xdg/typetrainer/profiles/rust-drill";
    assert_eq!(profile_root(xdg(), "rust-drill"), Some(PathBuf::from(base)));
    assert_eq!(
        resolve_path(xdg(), "rust-drill"),
        Some(PathBuf::from(format!("{base}/history.jsonl")))
    );
    assert_eq!(
        resolve_dir(xdg(), "rust-drill"),
        Some(PathBuf::from(format!("{base}/history")))
    );
    assert_eq!(
        resolve_named(xdg(), ENV_CONFIG, "recommendation.json", "rust-drill"),
        Some(PathBuf::from(format!("{base}/recommendation.json")))
    );
    assert_eq!(
        resolve_named(xdg(), ENV_KEYBOARD, "keyboard.json", "rust-drill"),
        Some(PathBuf::from(format!("{base}/keyboard.json")))
    );
}

#[test]
fn env_overrides_ignore_the_profile() {
    // The absolute escape hatch: an override leaves the profile layout
    // entirely (the CLI refuses `-p` together with these, so this state
    // only ever arises with the implicit default profile).
    assert_eq!(
        resolve_path(env(&[("TYPETRAINER_HISTORY", "/tmp/h.jsonl")]), "x"),
        Some(PathBuf::from("/tmp/h.jsonl"))
    );
    assert_eq!(
        resolve_dir(env(&[("TYPETRAINER_HISTORY_DIR", "/tmp/store")]), "x"),
        Some(PathBuf::from("/tmp/store"))
    );
    assert_eq!(
        resolve_named(
            env(&[("TYPETRAINER_CONFIG", "/tmp/c.json")]),
            ENV_CONFIG,
            "recommendation.json",
            "x"
        ),
        Some(PathBuf::from("/tmp/c.json"))
    );
}

#[test]
fn profiles_never_see_each_others_attempts() {
    let base = TempStore::new("iso");
    let xdg = base.0.to_str().expect("utf-8 temp dir");
    let dir_a = resolve_dir(env(&[("XDG_DATA_HOME", xdg)]), "a").expect("resolved");
    assert!(dir_a.starts_with(base.0.join("typetrainer").join("profiles")));
    append_store(&dir_a, &attempt("books/en/one")).expect("append for a");
    for other in ["b", DEFAULT_PROFILE] {
        let dir = resolve_dir(env(&[("XDG_DATA_HOME", xdg)]), other).expect("resolved");
        let (loaded, note) = load_store(&dir);
        assert_eq!(
            loaded,
            [] as [Attempt; 0],
            "profile {other} cannot see a's trial"
        );
        assert_eq!(note, None, "an untouched profile is silent");
    }
    let (mine, _) = load_store(&dir_a);
    assert_eq!(mine.len(), 1, "…but profile a sees its own");
}

#[test]
fn reset_touches_only_the_selected_profile() {
    let base = TempStore::new("reset-iso");
    let xdg = base.0.to_str().expect("utf-8 temp dir");
    let a = resolve_dir(env(&[("XDG_DATA_HOME", xdg)]), "a").expect("dir a");
    let b = resolve_dir(env(&[("XDG_DATA_HOME", xdg)]), "b").expect("dir b");
    append_store(&a, &attempt("books/en/one")).expect("row a");
    append_store(&b, &attempt("books/en/two")).expect("row b");
    let legacy = resolve_path(env(&[("XDG_DATA_HOME", xdg)]), "a");
    reset_at(&a, legacy.as_deref()).expect("reset a");
    assert!(!a.exists(), "a is wiped");
    let (loaded, _) = load_store(&b);
    assert_eq!(loaded.len(), 1, "profile b keeps its history");
}

#[test]
fn each_profile_gets_its_own_config_file() {
    let base = TempStore::new("cfg-iso");
    let xdg = base.0.to_str().expect("utf-8 temp dir");
    let want = Settings {
        sources: Sources {
            languages: vec!["en".into()],
            categories: vec![],
        },
        ..Settings::default()
    };
    let drill = resolve_named(
        env(&[("XDG_DATA_HOME", xdg)]),
        ENV_CONFIG,
        "recommendation.json",
        "drill",
    )
    .expect("resolved");
    save_settings_to(&drill, &want).expect("save into the profile dir");
    let (own, note) = settings_at(Some(&drill));
    assert_eq!(own, want);
    assert_eq!(note, None);
    let plain = resolve_named(
        env(&[("XDG_DATA_HOME", xdg)]),
        ENV_CONFIG,
        "recommendation.json",
        DEFAULT_PROFILE,
    )
    .expect("resolved");
    assert!(
        !plain.exists(),
        "saving for drill does not touch the default root"
    );
    let (own, note) = settings_at(Some(&plain));
    assert_eq!(
        own,
        Settings::default(),
        "the default profile keeps its own file"
    );
    assert_eq!(note, None);
}

#[test]
fn the_root_env_var_is_the_data_dir_itself() {
    let root = || {
        env(&[
            ("TYPETRAINER_ROOT", "/tmp/rt"),
            ("XDG_DATA_HOME", "/tmp/xdg"),
        ])
    };
    assert_eq!(
        profile_root(root(), DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/rt")),
        "the root wins over XDG and adds no typetrainer/ subdir"
    );
    assert_eq!(
        resolve_path(root(), DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/rt/history.jsonl"))
    );
    assert_eq!(
        resolve_dir(root(), "drill"),
        Some(PathBuf::from("/tmp/rt/profiles/drill/history")),
        "named profiles move with the root"
    );
    assert_eq!(
        resolve_named(root(), ENV_CONFIG, "recommendation.json", DEFAULT_PROFILE),
        Some(PathBuf::from("/tmp/rt/recommendation.json"))
    );
    assert_eq!(
        resolve_path(
            env(&[("TYPETRAINER_ROOT", ""), ("XDG_DATA_HOME", "/tmp/xdg")]),
            DEFAULT_PROFILE
        ),
        Some(PathBuf::from("/tmp/xdg/typetrainer/history.jsonl")),
        "an empty root is no root"
    );
}

#[test]
fn a_root_run_needs_no_xdg_or_home() {
    assert_eq!(
        resolve_dir(env(&[(ENV_ROOT, "/tmp/rt")]), "solo"),
        Some(PathBuf::from("/tmp/rt/profiles/solo/history")),
        "one variable places any profile anywhere, data dir or not"
    );
}

#[test]
fn summaries_list_default_first_then_named_alphabetically() {
    let root = TempStore::new("sumroot");
    let on = |secs: i64| {
        let mut a = attempt("books/en/one");
        a.finished_at = secs;
        a
    };
    append_store(&root.0.join("history"), &on(1_766_000_000)).expect("default run 1");
    append_store(&root.0.join("history"), &on(1_767_000_000)).expect("default run 2");
    append_store(&root.0.join("profiles/drill/history"), &on(1_766_500_000)).expect("drill run");
    std::fs::create_dir_all(root.0.join("profiles/alpha")).expect("empty profile");
    std::fs::create_dir_all(root.0.join("profiles/bad.name")).expect("foreign dir");
    std::fs::write(root.0.join("profiles/stray.txt"), "x").expect("foreign file");
    let got = profile_summaries(&root.0);
    let names: Vec<&str> = got.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["default", "alpha", "drill"],
        "default first, named sorted, non-profiles ignored"
    );
    assert_eq!(got[0].runs, 2);
    assert_eq!(got[0].first.as_deref(), Some("2025-12-17"), "UTC days");
    assert_eq!(got[0].last.as_deref(), Some("2025-12-29"));
    assert_eq!(
        got[1],
        summary::ProfileSummary {
            name: "alpha".to_owned(),
            runs: 0,
            first: None,
            last: None,
        },
        "a profile without runs is still listed"
    );
    assert_eq!(got[2].runs, 1);
    assert_eq!(got[2].first, got[2].last, "one run: first == last");
}

#[test]
fn summaries_never_migrate_a_legacy_log() {
    let root = TempStore::new("sumlegacy");
    std::fs::create_dir_all(&root.0).expect("data root");
    write_v1(&root.0.join("history.jsonl"), &[attempt("books/en/one")]);
    let got = profile_summaries(&root.0);
    assert_eq!(
        got[0].runs, 0,
        "listing is read-only: the app migrates, not ls"
    );
    assert!(root.0.join("history.jsonl").exists(), "the log stays put");
    assert!(!root.0.join("history.jsonl.v1.bak").exists());
}
