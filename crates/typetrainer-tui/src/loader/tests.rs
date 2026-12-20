//! Unit tests for [`super::loader`] — the embedded corpus and root pairing.

use super::*;

#[test]
fn embedded_corpus_validates_completely() {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_embedded(&mut entries, &mut warnings);
    assert!(warnings.is_empty(), "bundled corpus warnings: {warnings:?}");

    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    assert!(errors.is_empty(), "bundled corpus rejected: {errors:?}");
    assert!(
        entries.len() >= 7,
        "the original seven seed texts ship with the binary"
    );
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

/// Char whitelist for seed-corpus texts: every character must be directly
/// typeable on the standard keyboard of the text's language. The seed
/// corpus is English-only, so this is printable ASCII plus newline. The
/// typographic extras editors insert for you (curly quotes, en/em dashes,
/// the ellipsis ligature, accented letters) are rejected outright — the
/// corpus types them as `'`, `"`, `--`, `---` and `...`. A future
/// non-English category would extend this per language (e.g. `é` for fr).
fn seed_char_ok(c: char) -> bool {
    c == '\n' || ('\u{20}'..='\u{7e}').contains(&c)
}

/// True when a line is *nothing but* a bracketed label: a song section marker
/// (`[Verse 1]`, `[Chorus 2X]`, `[Chorus:]`, `[Hook]`, `[Repeat]`) or a stage
/// direction. Such a line is transcription scaffolding, not practice copy —
/// you would be asked to type a label nobody wrote.
///
/// Deliberately a heuristic about *shape*, because the corpus contains code:
/// a label is short, starts with a capital letter and holds only letters,
/// digits, spaces, hyphens, apostrophes and dots, with an optional trailing
/// colon. That keeps a Python line ending a list comprehension on its own
/// (`[value for value in row]`), a shell test (`[ -f file ]`) and a citation
/// (`[1] A footnote`) out, which a "starts with `[`, ends with `]`" rule would
/// not.
fn section_tag(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(inner) = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .map(str::trim)
    else {
        return false;
    };
    let label = inner.trim_end_matches(':').trim();
    (3..=24).contains(&label.len())
        && label.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '.' | '\''))
}

/// The bundled corpus is the product's default content: it must load
/// without warnings and every text must be sane practice material
/// (typeable charset, sane length, clean layout with no transcription
/// scaffolding, honest metadata).
#[test]
fn seed_corpus_passes_the_lint_gate() {
    const MIN_TEXTS: usize = 30; // recommender needs a pool; currently 108 ship

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_embedded(&mut entries, &mut warnings);
    assert!(
        warnings.is_empty(),
        "embedded corpus warnings: {warnings:?}"
    );

    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    assert!(errors.is_empty(), "embedded corpus errors: {errors:?}");

    let all = corpus.entries();
    assert!(
        all.len() >= MIN_TEXTS,
        "the seed corpus must keep growing for the recommender: {} < {MIN_TEXTS}",
        all.len()
    );

    for entry in all {
        let id = &entry.meta.id;
        for c in entry.text.chars() {
            assert!(
                seed_char_ok(c),
                "{id}: char {c:?} outside the typeable whitelist"
            );
        }
        assert!(
            !entry.text.contains('\t') && !entry.text.contains('\r'),
            "{id}: tabs/CR must not survive into a text"
        );
        for line in entry.text.lines() {
            assert!(!line.ends_with(' '), "{id}: trailing space in {line:?}");
            assert!(
                !section_tag(line),
                "{id}: bracketed section tag {line:?} — a label nobody wrote \
                 is not practice copy, strip the line"
            );
        }
        // Paragraph gaps: one blank line is the prose convention, but two is
        // what PEP 8 and friends ask for between top-level definitions, so the
        // gate only rejects a *run* of three (the debris stripped scaffolding
        // leaves behind).
        assert!(
            !entry.text.contains("\n\n\n\n"),
            "{id}: three blank lines in a row — debris from a stripped line?"
        );
        let trimmed = entry.text.trim();
        assert!(!trimmed.is_empty(), "{id}: empty text");
        assert_eq!(trimmed, entry.text, "{id}: untrimmed edges");
        assert!(
            entry.word_count >= 20 && entry.word_count <= 900,
            "{id}: {} words outside the 20..=900 practice range",
            entry.word_count
        );
        assert!(!entry.meta.title.trim().is_empty(), "{id}: empty title");
        let license = entry.meta.license.as_deref();
        assert!(
            matches!(
                license,
                Some("public-domain" | "cc0-1.0" | "cc-by-4.0" | "cc-by-sa-4.0")
            ),
            "{id}: license {license:?} not in the seed policy set"
        );
        if license != Some("cc0-1.0") {
            // CC BY carries an attribution duty: author + source always present.
            assert!(
                entry.meta.source.is_some(),
                "{id}: {license:?} entry lacks a source"
            );
            assert!(
                entry.meta.author.is_some(),
                "{id}: {license:?} entry lacks an author"
            );
        }
    }
}

#[test]
fn section_tags_are_caught_and_prose_is_not() {
    for label in [
        "[Verse 1]",
        "  [Chorus 2X]  ",
        "[Chorus:]",
        "[Hook]",
        "[Repeat]",
        "[Bridge]",
    ] {
        assert!(section_tag(label), "{label:?} is a section label");
    }
    for line in [
        "",
        "[",
        "[]",
        "[1] Reported speech, cited",
        "The [bracketed] word sits inside the line",
        "[ -f a_file ]",
        "[value for value in row]",
        "[a, b] = pair",
        "A whole paragraph that happens to end in a bracket ]",
        "[a rather long bracketed remark that runs on for quite some distance]",
    ] {
        assert!(
            !section_tag(line),
            "{line:?} must not be treated as a label"
        );
    }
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

/// Plan `named-slices` (M4): every shipped text carries an authored
/// slice tree, every node cuts real content (no whitespace padding at
/// either edge), and a name repeated among siblings — song choruses
/// share theirs deliberately — always carries the *same* text. This is
/// the CI gate on the corpus sidecars: a bad tree fails `nix flake
/// check`, bounds and overlaps being validated by the core already.
#[test]
fn every_seed_text_ships_a_named_slice_tree() {
    use typetrainer_core::corpus::SliceNode;

    fn cut(text: &str, node: &SliceNode) -> String {
        text.chars().skip(node.start).take(node.len).collect()
    }
    fn normal(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    }
    fn check_level(id: &str, text: &str, nodes: &[SliceNode]) {
        let mut by_name = std::collections::BTreeMap::new();
        for node in nodes {
            let seg = cut(text, node);
            assert!(
                !seg.is_empty() && seg.trim() == seg,
                "{id}: slice `{}` pads or cuts nothing",
                node.name
            );
            let short = node
                .short
                .as_deref()
                .unwrap_or_else(|| panic!("{id}: slice `{}` ships no short label", node.name));
            assert!(
                !short.trim().is_empty()
                    && short == short.trim()
                    && short.chars().count() <= typetrainer_core::corpus::MAX_SLICE_SHORT,
                "{id}: slice `{}` carries a bad short label `{short}`",
                node.name
            );
            let fact = (normal(&seg), short.to_owned());
            if let Some(before) = by_name.insert(node.name.as_str(), fact)
                && before != (normal(&seg), short.to_owned())
            {
                panic!(
                    "{id}: two siblings named `{}` cut different text or \
                     short-label differently — a name repeats only for \
                     copies of the same refrain",
                    node.name
                );
            }
            check_level(id, text, &node.subs);
        }
    }

    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    collect_embedded(&mut entries, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    assert!(errors.is_empty(), "{errors:?}");

    let all = corpus.entries();
    assert_eq!(all.len(), 108, "the seed corpus ships 108 texts");
    for entry in all {
        let id = &entry.meta.id;
        assert!(
            !entry.meta.slices.is_empty(),
            "{id}: no named slice tree (seed it with the `seed-slices` example)"
        );
        check_level(id, &entry.text, &entry.meta.slices);
    }
}
