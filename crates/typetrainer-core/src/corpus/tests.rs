//! Unit tests for [`super::corpus`].

use super::*;

fn raw<'a>(
    category: &'a str,
    language: &'a str,
    name: &'a str,
    metadata_json: &'a str,
    content: &'a str,
) -> RawSource<'a> {
    RawSource {
        location: format!("{category}/{language}/{name}"),
        category,
        language,
        name,
        metadata_json,
        content,
    }
}

fn meta_json(id_tail: &str) -> String {
    format!(
        r#"{{"id":"books/en/{id_tail}","title":"T","language":"en","category":"books",
            "license":"cc0-1.0"}}"#
    )
}

#[test]
fn good_entry_loads_with_metrics() {
    let json = meta_json("hello");
    let entry =
        build_entry(&raw("books", "en", "hello", &json, "one two\n\nsix")).expect("valid entry");
    assert_eq!(entry.meta.id, "books/en/hello");
    assert_eq!(entry.word_count, 3);
    assert!((entry.avg_word_len - 3.0).abs() < f64::EPSILON);
}

#[test]
fn text_is_trimmed_on_load() {
    let json = meta_json("hello");
    let entry = build_entry(&raw(
        "books",
        "en",
        "hello",
        &json,
        "\n\n  one two\nsix  \n",
    ))
    .expect("valid");
    assert_eq!(entry.text, "one two\nsix", "no whitespace at either end");
}

#[test]
fn bad_json_is_one_error_not_a_panic() {
    let errors = build_entry(&raw("books", "en", "x", "{ not json", "abc"))
        .expect_err("entry must be invalid");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("metadata"));
}

#[test]
fn mismatches_are_reported_together() {
    let json = r#"{"id":"wrong/id/here","title":"","language":"de","category":"songs",
                   "license":"cc0-1.0"}"#;
    let errors =
        build_entry(&raw("books", "en", "x", json, "abc")).expect_err("entry must be invalid");
    // empty title, language dir mismatch, category dir mismatch, id mismatch
    assert_eq!(errors.len(), 4, "{errors:?}");
}

#[test]
fn empty_content_and_missing_source_are_errors() {
    let json = r#"{"id":"books/en/x","title":"T","language":"en","category":"books",
                   "license":"public-domain"}"#;
    let errors =
        build_entry(&raw("books", "en", "x", json, "  \n ")).expect_err("entry must be invalid");
    assert_eq!(errors.len(), 2, "{errors:?}"); // empty text + missing source
}

#[test]
fn cc0_may_omit_source_and_bad_slugs_rejected() {
    let json = meta_json("ok");
    assert!(build_entry(&raw("books", "en", "ok", &json, "abc")).is_ok());
    let errors = build_entry(&raw("Books", "EN", "Bad Name", &json, "abc"))
        .expect_err("entry must be invalid");
    assert!(errors.iter().any(|e| e.contains("slug")));
}

#[test]
fn later_source_overrides_same_id() {
    let json = meta_json("dup");
    let (corpus, errors) = Corpus::from_sources([
        raw("books", "en", "dup", &json, "first text"),
        raw("books", "en", "dup", &json, "second text"),
    ]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(corpus.entries().len(), 1);
    assert_eq!(corpus.entries()[0].text, "second text");
}

#[test]
fn broken_entry_is_skipped_but_others_survive() {
    let json = meta_json("good");
    let (corpus, errors) = Corpus::from_sources([
        raw("books", "en", "good", &json, "fine"),
        raw("books", "en", "bad", "{oops", "text"),
    ]);
    assert_eq!(corpus.entries().len(), 1);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("bad"));
}

#[test]
fn find_prefers_exact_then_prefix() {
    let json = meta_json("alice");
    let (corpus, _) = Corpus::from_sources([raw("books", "en", "alice", &json, "a b")]);
    assert!(corpus.find("books/en/alice").is_some());
    assert!(corpus.find("books/en").is_some());
    assert!(corpus.find("nope").is_none());
    assert!(!corpus.is_empty());
}
