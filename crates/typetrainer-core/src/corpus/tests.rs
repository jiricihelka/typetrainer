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
    assert!(entry.meta.slices.is_empty(), "no `slices` key: no tree");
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

fn meta_of(category: &str, language: &str, tags: &[&str]) -> Metadata {
    Metadata {
        id: format!("{category}/{language}/x"),
        title: "t".into(),
        language: language.into(),
        category: category.into(),
        author: None,
        year: None,
        source: None,
        license: None,
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        slices: Vec::new(),
    }
}

#[test]
fn kind_rule_reads_the_shipped_shape() {
    assert_eq!(meta_of("books", "en", &[]).kind(), Kind::Prose);
    assert_eq!(meta_of("songs", "de", &[]).kind(), Kind::Prose);
    assert_eq!(
        meta_of("tech-docs", "en", &[]).kind(),
        Kind::Prose,
        "the CSS reference is read like English — stays prose (owner, 2026-12-16)"
    );
    assert_eq!(
        meta_of("algorithms", "en", &[]).kind(),
        Kind::Code,
        "the algorithms category wins even in a natural language"
    );
    assert_eq!(meta_of("algorithms", "rust", &[]).kind(), Kind::Code);
    assert_eq!(
        meta_of("algorithms", "c", &[]).kind(),
        Kind::Code,
        "one-letter `c` is not an ISO 639-1 code"
    );
    assert_eq!(
        meta_of("books", "bash", &[]).kind(),
        Kind::Code,
        "a four-letter language is programming, wherever it sits"
    );
    assert_eq!(
        meta_of("tech-docs", "en", &["code"]).kind(),
        Kind::Code,
        "the tag escape hatch"
    );
    assert_eq!(
        meta_of("algorithms", "rust", &["prose"]).kind(),
        Kind::Prose,
        "the tag wins both ways"
    );
}

fn entry_of(category: &str, language: &str) -> TextEntry {
    TextEntry {
        meta: meta_of(category, language, &[]),
        text: "one two".into(),
        word_count: 2,
        avg_word_len: 3.0,
    }
}

#[test]
fn value_tallies_are_busiest_first_then_alphabetical() {
    let corpus = Corpus::for_tests(vec![
        entry_of("books", "en"),
        entry_of("books", "en"),
        entry_of("songs", "en"),
        entry_of("algorithms", "rust"),
        entry_of("poetry", "de"),
    ]);
    assert_eq!(corpus.languages(), vec![("en", 3), ("de", 1), ("rust", 1)]);
    assert_eq!(
        corpus.categories(),
        vec![("books", 2), ("algorithms", 1), ("poetry", 1), ("songs", 1)]
    );
    let none: [(&str, usize); 0] = [];
    assert_eq!(Corpus::default().languages(), none);
}

/// Text of the slice-tree tests: "one two" (0..7), gap, "six seven" (9..18).
const SLICE_TEXT: &str = "one two\n\nsix seven";

fn slices_meta(slices: &str) -> String {
    format!(
        r#"{{"id":"books/en/x","title":"T","language":"en","category":"books",
            "license":"cc0-1.0","slices":{slices}}}"#
    )
}

fn slice_errors(slices: &str) -> Vec<String> {
    build_entry(&raw("books", "en", "x", &slices_meta(slices), SLICE_TEXT))
        .expect_err("the tree must be rejected")
}

#[test]
fn a_valid_slice_tree_loads() {
    let entry = build_entry(&raw(
        "books",
        "en",
        "x",
        &slices_meta(
            r#"[{"name":"P1","start":0,"len":7},
                {"name":"P2","start":9,"len":9,"slices":[{"name":"Lead","start":9,"len":3}]}]"#,
        ),
        SLICE_TEXT,
    ))
    .expect("valid entry");
    assert_eq!(entry.meta.slices.len(), 2);
    assert_eq!(entry.meta.slices[1].subs[0].name, "Lead");
}

#[test]
fn bad_slice_trees_are_reported_not_panicked() {
    let cases: &[(&str, &str)] = &[
        (r#"[{"name":"  ","start":0,"len":3}]"#, "name is empty"),
        (r#"[{"name":"A","start":0,"len":0}]"#, "zero length"),
        (r#"[{"name":"A","start":0,"len":19}]"#, "exceeds the text"),
        (
            r#"[{"name":"A","start":10,"len":3},{"name":"B","start":9,"len":2}]"#,
            "overlaps or precedes",
        ),
        (
            r#"[{"name":"A","start":0,"len":9,"slices":[{"name":"Kid","start":5,"len":6}]}]"#,
            "escapes parent",
        ),
    ];
    for (slices, want) in cases {
        let errors = slice_errors(slices);
        assert!(
            errors.iter().any(|e| e.contains(want)),
            "`{slices}` must report {want:?}, got {errors:?}"
        );
    }
}

#[test]
fn slice_tree_depth_and_size_are_capped() {
    // A → B → C → D each nest one level; D's child E crosses level 4.
    let mut deep = r#"{"name":"E","start":0,"len":18}"#.to_owned();
    for name in ["D", "C", "B", "A"] {
        deep = format!(r#"{{"name":"{name}","start":0,"len":18,"slices":[{deep}]}}"#);
    }
    assert!(
        slice_errors(&format!("[{deep}]"))
            .iter()
            .any(|e| e.contains("deeper than 4")),
        "five nesting levels must fail"
    );
    let big = (0..257)
        .map(|i| format!(r#"{{"name":"N{i}","start":0,"len":1}}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(
        slice_errors(&format!("[{big}]"))
            .iter()
            .any(|e| e.contains("more than 256 nodes")),
        "a pathological tree must fail"
    );
}
