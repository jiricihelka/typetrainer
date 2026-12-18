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
    let path = resolve_path(env(&[
        ("TYPETRAINER_HISTORY", "/tmp/h.jsonl"),
        ("XDG_DATA_HOME", "/tmp/xdg"),
        ("HOME", "/tmp/home"),
    ]))
    .expect("resolved");
    assert_eq!(path, PathBuf::from("/tmp/h.jsonl"));
}

#[test]
fn xdg_data_home_is_the_primary_default() {
    let path = resolve_path(env(&[("XDG_DATA_HOME", "/tmp/xdg")])).expect("resolved");
    assert_eq!(path, PathBuf::from("/tmp/xdg/typetrainer/history.jsonl"));
}

#[test]
fn home_falls_back_to_local_share() {
    let path = resolve_path(env(&[("HOME", "/tmp/home")])).expect("resolved");
    assert_eq!(
        path,
        PathBuf::from("/tmp/home/.local/share/typetrainer/history.jsonl")
    );
}

#[test]
fn empty_env_vars_do_not_count_and_none_means_nowhere() {
    assert_eq!(
        resolve_path(env(&[("XDG_DATA_HOME", ""), ("HOME", "/tmp/home")])),
        Some(PathBuf::from(
            "/tmp/home/.local/share/typetrainer/history.jsonl"
        ))
    );
    assert_eq!(resolve_path(env(&[])), None);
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

#[test]
fn appended_lines_survive_repeated_restarts() {
    let file = TempFile::new("append");
    // Run 1: two trials finished, each appended one line.
    append_to(&file.0, &attempt("books/en/one")).expect("append 1");
    append_to(&file.0, &attempt("books/en/two")).expect("append 2");
    // Run 2 (fresh process simulation): both lines load back intact.
    let (attempts, warning) = load_from(&file.0);
    assert!(warning.is_none(), "clean file: {warning:?}");
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0], attempt("books/en/one"));
    assert_eq!(attempts[1].text_id, "books/en/two");
    // Run 2 appends too — three lines, in order.
    append_to(&file.0, &attempt("books/en/three")).expect("append 3");
    let (attempts, _) = load_from(&file.0);
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[2].text_id, "books/en/three");
}

#[test]
fn append_creates_parent_dirs_lazily() {
    let nested = TempFile::new("nested");
    let path = nested.0.parent().expect("temp dir").join(format!(
        "typetrainer-nested-{} dirs/hi.jsonl",
        std::process::id()
    ));
    append_to(&path, &attempt("books/en/one")).expect("append into new dirs");
    assert!(Path::new(&path).is_file());
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn absent_file_is_not_a_warning() {
    let (attempts, warning) = load_from(Path::new("/nonexistent-dir-42/hist.jsonl"));
    assert_eq!(attempts, Vec::new(), "fresh user, no attempts");
    assert!(warning.is_none(), "fresh user, no warning: {warning:?}");
}

#[test]
fn corrupt_tail_warns_but_keeps_the_good_lines() {
    let file = TempFile::new("corrupt");
    let good = history::encode_line(&attempt("books/en/one")).expect("json");
    std::fs::write(&file.0, format!("{good}\n{{\"v\":1,\"t\":17")).expect("write");
    let (attempts, warning) = load_from(&file.0);
    assert_eq!(attempts.len(), 1);
    assert!(warning.expect("warning").contains("1 line"));
}

#[test]
fn record_adapts_a_driven_session() {
    let trial = Trial {
        text_id: "books/en/one".to_owned(),
        title: "one".to_owned(),
        text: "abc".to_owned(),
        start: 0,
        mode: TrialMode::TimeTrial { secs: 30 },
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
    )
    .expect("env wins");
    assert_eq!(path, PathBuf::from("/tmp/kbd.json"));
    let path = resolve_named(
        env(&[("XDG_DATA_HOME", "/tmp/xdg")]),
        ENV_KEYBOARD,
        "keyboard.json",
    )
    .expect("default name under the data dir");
    assert_eq!(path, PathBuf::from("/tmp/xdg/typetrainer/keyboard.json"));
    assert_eq!(
        resolve_named(
            env(&[("TYPETRAINER_KEYBOARD", "")]),
            ENV_KEYBOARD,
            "keyboard.json"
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
    append_to(&hist.0, &attempt("books/en/one")).expect("append 1");
    append_to(&hist.0, &attempt("books/en/gone")).expect("append 2");
    append_to(&hist.0, &attempt("books/en/one")).expect("append 3");
    let (attempts, warning) = load_from(&hist.0);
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
            "recommendation.json"
        ),
        Some(PathBuf::from("/tmp/reco.json")),
        "the override wins"
    );
    assert_eq!(
        resolve_named(
            env(&[("XDG_DATA_HOME", "/tmp/xdg")]),
            ENV_CONFIG,
            "recommendation.json"
        ),
        Some(PathBuf::from("/tmp/xdg/typetrainer/recommendation.json")),
        "beside the attempt log"
    );
    assert_eq!(
        resolve_named(
            env(&[("HOME", "/tmp/home")]),
            ENV_CONFIG,
            "recommendation.json"
        ),
        Some(PathBuf::from(
            "/tmp/home/.local/share/typetrainer/recommendation.json"
        ))
    );
    assert_eq!(
        resolve_named(env(&[]), ENV_CONFIG, "recommendation.json"),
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
    };
    save_settings_to(&file.0, &want).expect("write");
    let (got, note) = settings_at(Some(&file.0));
    assert_eq!(got, want, "criteria and source selection survive the file");
    assert_eq!(note, None, "a readable file says nothing");
    let src = std::fs::read_to_string(&file.0).expect("read");
    assert!(
        src.contains("\"v\": 2"),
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
