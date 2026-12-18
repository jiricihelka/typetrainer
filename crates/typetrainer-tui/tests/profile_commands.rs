//! End-to-end tests of the profile-management subcommands (plan
//! `profiles`, M5/M6): they drive the REAL binary with `$TYPETRAINER_ROOT`
//! pointing at a throwaway layout, so resolution, prompts, exit codes and
//! output all run for real. Seeding writes day files through the same
//! codec the app uses.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};

use typetrainer_stats::history::{Attempt, KeyRecord, ModeTag, binary};

/// A throwaway data root, removed on drop (one per test, unique name).
struct Root(PathBuf);

impl Root {
    fn new(tag: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("typetrainer-e2e-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp root");
        Self(path)
    }

    fn join(&self, tail: &str) -> PathBuf {
        self.0.join(tail)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn attempt(id: &str, finished_at: i64) -> Attempt {
    Attempt {
        finished_at,
        text_id: id.to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: 11,
        dur_s: 3.2,
        wpm: 41.25,
        acc: 0.9,
        keys: vec![KeyRecord::correct(0.1, 0)],
    }
}

/// Seed a profile's binary store the way the app writes it: header once
/// per day file, encoded rows after.
fn seed_store(store_dir: &Path, attempts: &[Attempt]) {
    std::fs::create_dir_all(store_dir).expect("store dir");
    for a in attempts {
        let day = store_dir.join(format!("{}.bin", binary::day_name(a.finished_at)));
        let fresh = !day.exists();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(day)
            .expect("day file");
        if fresh {
            file.write_all(&binary::HEADER).expect("header");
        }
        file.write_all(&binary::encode_row(a)).expect("row");
    }
}

/// Run the real binary against this root, feeding `input` to the process.
/// A refused command may exit before reading stdin, so a broken pipe is
/// simply accepted — the assertions look at output and exit code.
fn run(root: &Root, args: &[&str], input: &str) -> (Output, ExitStatus) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_typetrainer"))
        .args(args)
        .env_clear()
        .env("TYPETRAINER_ROOT", &root.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn typetrainer");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child.wait_with_output().expect("wait");
    let status = output.status;
    (output, status)
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Seed the layout every scenario shares: default with runs on two UTC
/// days, profile `drill` with one run, empty profile `alpha`, plus two
/// entries that are not profiles.
fn seed_layout(root: &Root) {
    seed_store(
        &root.join("history"),
        &[
            attempt("books/en/one", 1_766_000_000),
            attempt("books/en/two", 1_767_000_000),
        ],
    );
    seed_store(
        &root.join("profiles/drill/history"),
        &[attempt("books/en/three", 1_766_500_000)],
    );
    std::fs::create_dir_all(root.join("profiles/alpha")).expect("alpha dir");
    std::fs::create_dir_all(root.join("profiles/bad.name")).expect("junk dir");
    std::fs::write(root.join("profiles/stray.txt"), "x").expect("junk file");
}

#[test]
fn list_profiles_prints_every_profile_with_runs_and_days() {
    let root = Root::new("list");
    seed_layout(&root);
    let (output, status) = run(&root, &["list-profiles"], "");
    assert!(status.success(), "list is read-only: {}", err(&output));
    let text = out(&output);
    let rows: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.starts_with("profile"))
        .skip(1)
        .map(|l| l.split_whitespace().next().unwrap_or_default())
        .collect();
    assert_eq!(
        rows,
        ["default", "alpha", "drill"],
        "default first, named sorted, junk ignored\n{text}"
    );
    assert!(
        text.contains("2025-12-17") && text.contains("2025-12-29"),
        "default's days are the store's min/max: {text}"
    );
    let drill = text
        .lines()
        .find(|l| l.starts_with("drill"))
        .expect("drill row");
    assert!(
        drill.contains('1') && drill.contains("2025-12-23"),
        "{drill}"
    );
    let alpha = text
        .lines()
        .find(|l| l.starts_with("alpha"))
        .expect("alpha row");
    assert!(
        alpha.contains('0') && alpha.contains('—'),
        "empty profile: no runs, no days: {alpha}"
    );
    assert!(text.contains(&format!("profiles under {}", root.0.display())));
}

#[test]
fn list_profiles_works_on_a_never_used_root() {
    let root = Root::new("listempty");
    std::fs::remove_dir_all(&root.0).expect("remove root");
    let (output, status) = run(&root, &["list-profiles"], "");
    assert!(status.success(), "an absent root lists an empty default");
    let text = out(&output);
    assert!(
        text.contains("default") && text.contains("—"),
        "the default profile is always listed: {text}"
    );
}

#[test]
fn delete_profile_requires_typing_the_name() {
    let root = Root::new("delconfirm");
    seed_layout(&root);
    let (output, status) = run(&root, &["delete-profile", "drill"], "nope\n");
    assert_eq!(status.code(), Some(1), "a wrong name aborts");
    assert!(
        out(&output).contains("confirmation did not match") && root.join("profiles/drill").is_dir(),
        "nothing was deleted\n{}",
        out(&output)
    );
    // EOF is not a confirmation either.
    let (output, status) = run(&root, &["delete-profile", "drill"], "");
    assert_eq!(status.code(), Some(1), "EOF aborts: {}", err(&output));
    assert!(root.join("profiles/drill").is_dir());
    // The summary is printed before asking, so the user sees what goes.
    assert!(
        out(&output).contains("1 runs") && out(&output).contains("2025-12-23"),
        "{}",
        out(&output)
    );
    // Typed name: gone — store, config, everything under the profile root.
    std::fs::write(root.join("profiles/drill/recommendation.json"), "{}").expect("file");
    let (output, status) = run(&root, &["delete-profile", "drill"], "drill\n");
    assert!(status.success(), "{}", err(&output));
    assert!(
        !root.join("profiles/drill").exists(),
        "the whole root is gone"
    );
    assert!(out(&output).contains("deleted profile 'drill'"));
    // And the rest of the layout survived.
    assert!(root.join("history").is_dir() && root.join("profiles/alpha").is_dir());
}

#[test]
fn delete_profile_force_skips_the_prompt() {
    let root = Root::new("delforce");
    seed_layout(&root);
    let (output, status) = run(&root, &["delete-profile", "alpha", "-f"], "");
    assert!(status.success(), "{}", err(&output));
    assert!(!root.join("profiles/alpha").exists());
    assert!(out(&output).contains("deleted profile 'alpha'"));
    assert!(root.join("profiles/drill").is_dir(), "only alpha went away");
}

#[test]
fn delete_refuses_default_and_missing_profiles() {
    let root = Root::new("delrefuse");
    seed_layout(&root);
    let (output, status) = run(&root, &["delete-profile", "default"], "default\n");
    assert_eq!(status.code(), Some(2), "default is the data dir itself");
    assert!(err(&output).contains("cannot be deleted"));
    assert!(
        root.0.is_dir() && root.join("history").is_dir(),
        "root untouched"
    );
    let (output, status) = run(&root, &["delete-profile", "ghost", "-f"], "");
    assert_eq!(status.code(), Some(2), "nothing to delete");
    assert!(err(&output).contains("no profile 'ghost'"));
    let (_, status) = run(&root, &["delete-profile", "a b"], "");
    assert_eq!(status.code(), Some(2), "the name rule applies here too");
}

#[test]
fn one_shot_actions_and_subcommands_do_not_mix() {
    let root = Root::new("mixflags");
    let (_, status) = run(&root, &["-p", "drill", "list-profiles"], "");
    assert_eq!(status.code(), Some(2), "clap refuses -p with a subcommand");
    // `-p typo --reset-history` never reaches the create prompt: a reset
    // creates nothing, so there is nothing to confirm (and it runs).
    let (output, status) = run(&root, &["-p", "typo", "--reset-history"], "");
    assert!(status.success(), "{}", err(&output));
    assert!(out(&output).contains("no history"));
    assert!(
        !root.join("profiles/typo").exists(),
        "no profile was created"
    );
}
