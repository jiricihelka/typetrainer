//! Unit tests for [`super::loader`] — the embedded corpus and root pairing.

use super::*;

#[test]
fn embedded_corpus_validates_completely() {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_embedded(&mut entries, &mut warnings);
    assert!(warnings.is_empty(), "bundled corpus warnings: {warnings:?}");
    assert_eq!(entries.len(), 7, "seven seed texts ship with the binary");

    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    assert!(errors.is_empty(), "bundled corpus rejected: {errors:?}");
    for id in [
        "books/en/alice",
        "books/en/sherlock",
        "books/en/pride",
        "songs/en/scarborough",
        "recipes/en/pancakes",
        "encyclopedic-entries/en/honeybee",
        "algorithms/rust/quicksort",
    ] {
        assert!(corpus.find(id).is_some(), "missing {id}");
    }
}

#[test]
fn missing_root_is_a_warning_not_a_failure() {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_dir(
        Path::new("/definitely-not-a-corpus-42"),
        &mut entries,
        &mut warnings,
    );
    assert!(entries.is_empty());
    assert_eq!(warnings.len(), 1, "one warning for the unreadable root");
}

#[test]
fn later_root_overrides_same_id() {
    let root = std::env::temp_dir().join(format!("typetrainer-loader-test-{}", std::process::id()));
    let dir = root.join("books/en");
    std::fs::create_dir_all(&dir).expect("fixture dirs");
    std::fs::write(
        dir.join("alice.json"),
        r#"{"id":"books/en/alice","title":"Override","language":"en",
            "category":"books","license":"cc0-1.0"}"#,
    )
    .expect("write sidecar");
    std::fs::write(dir.join("alice.txt"), "override text").expect("write text");

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_embedded(&mut entries, &mut warnings);
    collect_dir(&root, &mut entries, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");

    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        corpus.find("books/en/alice").expect("alice").meta.title,
        "Override",
        "the --texts root wins over the embedded one"
    );

    std::fs::remove_dir_all(&root).expect("fixture cleanup");
}
