//! Unit tests for [`super::select`] — the set filters, the weighted criteria
//! and the sampler.

use rand::SeedableRng;
use rand::rngs::SmallRng;

use super::*;
use crate::corpus::{Corpus, Metadata, TextEntry};

const E_INV: f64 = 0.367_879_441_171_442_33;

fn entry(id: &str, word_count: usize, avg_word_len: f64) -> TextEntry {
    let (category, rest) = id.split_once('/').expect("test id has 3 parts");
    let (language, name) = rest.split_once('/').expect("test id has 3 parts");
    TextEntry {
        meta: Metadata {
            id: id.to_owned(),
            title: name.to_owned(),
            language: language.to_owned(),
            category: category.to_owned(),
            author: None,
            year: None,
            source: None,
            license: Some("cc0-1.0".to_owned()),
            tags: Vec::new(),
            slices: Vec::new(),
        },
        text: "filler text".to_owned(),
        word_count,
        avg_word_len,
    }
}

fn corpus_of(ids: &[&str]) -> Corpus {
    Corpus::for_tests(ids.iter().map(|id| entry(id, 10, 3.0)).collect())
}

fn ids_of(corpus: &Corpus, filter: &Filter) -> Vec<String> {
    corpus
        .entries()
        .iter()
        .filter(|e| filter.passes(e))
        .map(|e| e.meta.id.clone())
        .collect()
}

fn rng() -> SmallRng {
    SmallRng::seed_from_u64(0x5eed)
}

fn length_row(weight: Weight, target: f64) -> RowSet {
    RowSet {
        length: Dial { weight, target },
        ..RowSet::default()
    }
}

#[test]
fn weight_stops_are_ordered_and_labelled() {
    assert_eq!(Weight::Off.value(), 0.0);
    assert!(Weight::Advice.value() < Weight::Preference.value());
    assert!(Weight::Preference.value() < Weight::Priority.value());
    assert!(Weight::Priority.value() < Weight::Requirement.value());
    assert_eq!(Weight::Requirement.label(), "requirement");
    assert_eq!(Weight::Priority.label(), "priority");
    assert!(!Weight::Off.is_on() && Weight::Advice.is_on());
    assert_eq!(
        Weight::Off.next().next().next().next().next(),
        Weight::Off,
        "five stops, so five steps wrap"
    );
    assert_eq!(Weight::Off.prev(), Weight::Requirement, "wraps down");
    assert_eq!(Weight::Requirement.prev().prev().prev().prev(), Weight::Off);
    assert_eq!(Weight::Off.toggled(), Weight::Preference);
    assert_eq!(Weight::Requirement.toggled(), Weight::Off);
}

#[test]
fn falloff_is_quadratic_and_never_zero() {
    assert_eq!(falloff(60.0, 60.0, 30.0), 1.0, "on target");
    let one_span = falloff(90.0, 60.0, 30.0);
    assert!((one_span - E_INV).abs() < 1e-12, "one span = 1/e");
    assert_eq!(falloff(30.0, 60.0, 30.0), one_span, "distance is symmetric");
    assert!(
        falloff(150.0, 60.0, 30.0) < one_span * one_span,
        "two spans fall off quadratically (exponent -4 < -1)"
    );
    assert!(falloff(150.0, 60.0, 30.0) > 0.0, "three spans still count");
    assert_eq!(
        falloff(1e6, 60.0, 30.0),
        0.0,
        "f64 underflows out eventually — the base weight in shape_score is what keeps the text"
    );
}

#[test]
fn a_gated_filter_passes_only_its_sets_members() {
    let all = corpus_of(&["books/en/a", "songs/en/b", "songs/de/c"]);
    assert_eq!(
        ids_of(&all, &Filter::default()).len(),
        3,
        "an empty gate — the implicit `default` — gates nothing"
    );

    let gated = Filter {
        set_nodes: vec!["songs".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &gated),
        ["songs/en/b", "songs/de/c"],
        "a node admits its whole subtree"
    );

    let sibling = Filter {
        set_nodes: vec!["songs/en".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &sibling),
        ["songs/en/b"],
        "the gate is a directory cut, not a string prefix"
    );

    let and_langs = Filter {
        set_nodes: vec!["songs".to_owned()],
        languages: vec!["de".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &and_langs),
        ["songs/de/c"],
        "the gate joins the chips — a candidate must pass both"
    );

    let open = Sources::default();
    assert_eq!(
        open.filter_over(&gated).set_nodes,
        ["songs"],
        "counting over a base keeps its gate — the read-out counts what the recommender obeys"
    );
}

#[test]
fn absolute_filters_are_hard_cuts() {
    let all = corpus_of(&["books/en/a", "songs/en/b", "books/de/c"]);

    assert_eq!(ids_of(&all, &Filter::default()).len(), 3);

    let by_category = Filter {
        categories: vec!["books".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &by_category),
        ["books/en/a", "books/de/c"],
        "category filter"
    );

    let by_language = Filter {
        languages: vec!["en".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &by_language),
        ["books/en/a", "songs/en/b"],
        "language filter"
    );

    // include narrows to books/en/a, exclude then removes it: nothing left.
    let include_exclude = Filter {
        include: vec!["books/en".to_owned()],
        exclude: vec!["books/en/a".to_owned()],
        ..Filter::default()
    };
    assert_eq!(ids_of(&all, &include_exclude), Vec::<String>::new());

    // include alone keeps exactly its prefix matches.
    let include_only = Filter {
        include: vec!["books/".to_owned()],
        ..Filter::default()
    };
    assert_eq!(
        ids_of(&all, &include_only),
        ["books/en/a", "books/de/c"],
        "include prefix"
    );
}

#[test]
fn untouched_config_weighs_everything_alike() {
    let cfg = RowSet::default();
    assert_eq!(cfg.shape_score(5, 2.0), 1.0);
    assert_eq!(cfg.shape_score(50_000, 9.9), 1.0);
    assert_eq!(
        cfg.summary(),
        "weakness preference · speed preference",
        "the shape rows are off, the model rows are not"
    );
    assert!(!cfg.summary().contains("length") && !cfg.summary().contains("difficulty"));
    // The default is model-driven, not preference-driven.
    assert!(cfg.weakness.weight.is_on() && cfg.speed.weight.is_on());
    assert!(!cfg.novelty.weight.is_on());
}

#[test]
fn shape_score_prefers_the_target_but_never_excludes() {
    let cfg = length_row(Weight::Preference, 60.0);
    let on_target = cfg.shape_score(60, 4.0);
    let near = cfg.shape_score(75, 4.0);
    let far = cfg.shape_score(4000, 4.0);
    assert!(on_target > near && near > far, "monotone in the distance");
    assert_eq!(on_target, 1.0 + Weight::PREFERENCE, "full weight on target");
    assert_eq!(
        far, 1.0,
        "unreachable distance leaves the neutral base weight, never less"
    );

    let off = length_row(Weight::Off, 60.0);
    assert_eq!(off.shape_score(4000, 4.0), 1.0, "an off row contributes 0");

    let req = length_row(Weight::Requirement, 60.0);
    assert!(
        req.shape_score(4000, 4.0) < cfg.shape_score(60, 4.0),
        "a requirement miss loses to a hit"
    );
    assert!(
        req.shape_score(4000, 4.0) <= 1.0 - REQUIRE_DAMP + 1e-9,
        "a far miss is dampened to a twentieth of the neutral base"
    );
    assert!(
        req.shape_score(100, 4.0) > req.shape_score(4000, 4.0),
        "the damper is graded — a near miss still outscores a far one"
    );
    assert!(
        req.shape_score(100, 4.0) < cfg.shape_score(60, 4.0),
        "a requirement miss, near or far, never outscores the hit"
    );
}

#[test]
fn requirement_damps_only_requirements() {
    let damped = length_row(Weight::Requirement, 20.0);
    let far = damped.shape_damp(200, 4.0);
    assert!(
        (far - (1.0 - REQUIRE_DAMP)).abs() < 1e-9,
        "200 words against a 20-word requirement is a total miss"
    );
    assert_eq!(damped.shape_damp(20, 4.0), 1.0, "a hit pays nothing");
    for w in [Weight::Advice, Weight::Preference, Weight::Priority] {
        assert_eq!(
            length_row(w, 20.0).shape_damp(200, 4.0),
            1.0,
            "{w:?} never damps — only requirement punishes"
        );
    }
    assert_eq!(
        length_row(Weight::Off, 20.0).shape_damp(200, 4.0),
        1.0,
        "an off row is invisible"
    );
}

#[test]
fn one_hit_beats_a_mass_of_far_misses() {
    // The owner's complaint (2026-12-17): a length requirement of 20 words
    // still served 200+-word slices, because proportional sampling weighs
    // one hit against the summed mass of every far candidate. The damper
    // must make a single hit outweigh twenty far misses put together.
    let cfg = length_row(Weight::Requirement, 20.0);
    let hit = cfg.shape_score(22, 4.0);
    let miss = cfg.shape_score(200, 4.0);
    assert!(
        hit > 20.0 * miss,
        "one hit outweighs twenty misses: {hit} vs {miss}"
    );
    let mut weights = vec![miss; 20];
    let hit_idx = weights.len();
    weights.push(hit);
    let mut rng = SmallRng::seed_from_u64(7);
    let mut hits = 0;
    for _ in 0..200 {
        if weighted_sample(&weights, &mut rng) == Some(hit_idx) {
            hits += 1;
        }
    }
    assert!(hits > 100, "the hit should take most darts, got {hits}/200");
}

#[test]
fn difficulty_and_length_rows_add_up() {
    let cfg = RowSet {
        length: Dial {
            weight: Weight::Advice,
            target: 60.0,
        },
        difficulty: Dial {
            weight: Weight::Advice,
            target: 5.0,
        },
        ..RowSet::default()
    };
    let both = cfg.shape_score(60, 5.0);
    let one = cfg.shape_score(60, 9.5);
    assert_eq!(both, 1.0 + 2.0 * Weight::ADVICE, "both rows at full");
    assert!(one < both && one > 1.0, "a missed row only lowers the sum");
    // The same score split by row is what the why-line reads, so the split
    // must agree with the sum and name the row that moved.
    assert_eq!(
        cfg.shape_terms(60, 5.0),
        (Weight::ADVICE, Weight::ADVICE),
        "each row at target contributes its own weight"
    );
    let (length, difficulty) = cfg.shape_terms(60, 9.5);
    assert_eq!(
        length,
        Weight::ADVICE,
        "the row at its target gets its weight"
    );
    assert!(
        difficulty < 1e-9,
        "a row 4.5 spans away contributes nothing: {difficulty}"
    );
    assert_eq!(
        cfg.shape_score(60, 9.5),
        1.0 + length + difficulty,
        "terms sum to the score"
    );
}

#[test]
fn slice_budget_is_the_length_target() {
    // Round 2 M7: the trial window merged into the length row — the
    // target always sizes the slice, its weight only steers the pick.
    let cfg = RowSet::default();
    assert_eq!(cfg.slice_budget(), 60, "the default target sizes the run");
    let on = length_row(Weight::Requirement, 137.4);
    assert_eq!(on.slice_budget(), 137, "the slider target decides");
    let low = length_row(Weight::Off, 5.0);
    assert_eq!(low.slice_budget(), 20, "clamped to the axis floor");
    let high = length_row(Weight::Off, 4000.0);
    assert_eq!(high.slice_budget(), 200, "and to its ceiling");
}

#[test]
fn rows_are_addressable_for_the_screen() {
    let mut cfg = RowSet::default();
    assert_eq!(
        cfg.rows().iter().map(|r| r.0).collect::<Vec<_>>(),
        ["length", "difficulty", "weakness", "speed", "novelty"]
    );
    assert_eq!(cfg.weight_of(2), Some(Weight::Preference));
    assert_eq!(cfg.weight_of(5), None, "the window row has no weight");
    assert!(cfg.has_target(0) && cfg.has_target(1));
    assert!(!cfg.has_target(4), "model rows carry no target");

    cfg.set_weight(4, Weight::Requirement);
    assert_eq!(cfg.novelty.weight, Weight::Requirement);
    assert_eq!(cfg.weakness.weight, Weight::Preference, "others untouched");
    assert_eq!(
        cfg.summary(),
        "weakness preference · speed preference · novelty requirement"
    );
}

#[test]
fn selection_survives_a_config_no_text_matches() {
    let all = corpus_of(&["books/en/a", "songs/en/b"]);
    let cfg = length_row(Weight::Requirement, 500.0); // both are 10 words
    let mut seen = Vec::new();
    for seed in 0..8u64 {
        let picked = select(
            &all,
            &Filter::default(),
            &cfg,
            &mut SmallRng::seed_from_u64(seed),
        )
        .expect("nothing is excluded, only weakened");
        if !seen.contains(&picked.meta.id) {
            seen.push(picked.meta.id.clone());
        }
    }
    assert_eq!(seen.len(), 2, "equal misses sample uniformly");
}

#[test]
fn selection_prefers_the_text_near_the_target() {
    let corpus = Corpus::for_tests(vec![
        entry("books/en/far", 4000, 3.0),
        entry("books/en/near", 60, 3.0),
    ]);
    let cfg = length_row(Weight::Requirement, 60.0);
    // Soft, not absolute: the unreachable text keeps the base weight and can
    // still win a dart — it must just rarely do so.
    let hits: usize = (0..40u64)
        .filter(|&seed| {
            select(
                &corpus,
                &Filter::default(),
                &cfg,
                &mut SmallRng::seed_from_u64(seed),
            )
            .expect("survivors exist")
            .meta
            .id == "books/en/near"
        })
        .count();
    assert!(hits >= 28, "on-target text won {hits} of 40 darts");
}

#[test]
fn selection_is_deterministic_per_seed() {
    let all = corpus_of(&["books/en/a", "songs/en/b", "books/de/c"]);
    let cfg = RowSet::default();
    let first = select(&all, &Filter::default(), &cfg, &mut rng())
        .expect("survivors exist")
        .meta
        .id
        .clone();
    let again = select(&all, &Filter::default(), &cfg, &mut rng())
        .expect("survivors exist")
        .meta
        .id
        .clone();
    assert_eq!(first, again);
}

#[test]
fn empty_survivor_set_selects_nothing() {
    let all = corpus_of(&["books/en/a"]);
    let f = Filter {
        categories: vec!["songs".to_owned()],
        ..Filter::default()
    };
    assert!(select(&all, &f, &RowSet::default(), &mut rng()).is_none());
}

#[test]
fn weighted_sample_respects_weights_and_edges() {
    assert_eq!(weighted_sample(&[], &mut rng()), None);
    // A lone positive weight always wins the dart.
    for seed in 0..8u64 {
        assert_eq!(
            weighted_sample(&[0.0, 5.0, 0.0], &mut SmallRng::seed_from_u64(seed)),
            Some(1)
        );
    }
    // Zero total (and NaN) falls back to uniform over the range.
    let mut seen = Vec::new();
    for seed in 0..16u64 {
        let i = weighted_sample(&[0.0, 0.0, 0.0], &mut SmallRng::seed_from_u64(seed))
            .expect("uniform fallback always yields an index");
        if !seen.contains(&i) {
            seen.push(i);
        }
    }
    assert_eq!(seen.len(), 3, "uniform fallback reaches every index");
    let nan = weighted_sample(&[f64::NAN], &mut rng());
    assert_eq!(nan, Some(0));
}

#[test]
fn weighted_sample_is_deterministic_per_seed() {
    let first = weighted_sample(&[1.0, 2.0, 3.0], &mut rng());
    let again = weighted_sample(&[1.0, 2.0, 3.0], &mut rng());
    assert_eq!(first, again);
}

#[test]
fn the_config_file_round_trips_and_defaults_tolerantly() {
    let want = Settings {
        rows: RowSet {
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
        ..Settings::default()
    };
    let text = want.to_json().expect("names and numbers");
    assert_eq!(Settings::from_json(&text).expect("round trip"), want);
    assert!(
        text.contains("\"v\": 5"),
        "the file names its version: {text}"
    );

    // What the file does not say means the built-in default — the target
    // included, so a row turned on by hand without one starts at the default
    // 60 words rather than the axis minimum. A flat body (every file written
    // before profiles of any kind existed) is read as the working criteria;
    // unknown keys and a newer version are ignored, so an older build still
    // reads a newer file.
    let part = Settings::from_json(r#"{"v":9,"length":{"weight":"advice"},"todo":["later"]}"#)
        .expect("tolerant");
    assert_eq!(part.rows.length.weight, Weight::Advice);
    assert_eq!(part.rows.length.target, RowSet::LENGTH_TARGET);
    assert_eq!(part.rows.slice_budget(), 60, "the row is usable as loaded");
    assert_eq!(part.rows.weakness.weight, Weight::Preference, "defaulted");
    assert_eq!(
        Settings::from_json("{}").expect("empty object"),
        Settings::default()
    );
    // Only a file that is not JSON at all is an error.
    assert!(Settings::from_json("{ not json").is_err());
}

#[test]
fn a_legacy_profiles_file_keeps_the_prose_half() {
    // Round 2 M7: the two-kind mechanism is gone. A v2/v3 file's
    // `profiles` *object* hands its prose rows to the working criteria;
    // the code half is dropped together with the kind it belonged to.
    let def = Settings::default();
    let mid = Settings::from_json(
        r#"{"v":2,"profiles":{"prose":{"length":{"weight":"requirement","target":40}},
            "code":{"novelty":{"weight":"advice"}}},"sources":{"categories":["algorithms"]}}"#,
    )
    .expect("a v2 file");
    assert_eq!(mid.rows.length.weight, Weight::Requirement);
    assert_eq!(mid.rows.length.target, 40.0);
    assert_eq!(
        mid.rows.novelty, def.rows.novelty,
        "the code half went with its kind"
    );
    assert_eq!(mid.sources.categories, ["algorithms"]);

    // Tolerant the same way as every other shape: a row whose weight name
    // is junk is that row's default, not a broken file. `v` itself never
    // decides — a `profiles` object of any version opens the legacy
    // reading, a `current` object of any version the v4 one.
    let broken =
        Settings::from_json(r#"{"v":9,"profiles":{"prose":{"length":{"weight":"sometimes"}}}}"#)
            .expect("junk row");
    assert_eq!(
        broken.rows.length, def.rows.length,
        "an unknown weight name is the row's default"
    );
}

#[test]
fn a_v4_file_carries_the_gate_and_the_saved_profiles() {
    // Shape decides, never `v`: a `current` object is the v4 bundle, a
    // `profiles` *array* the saved list. A stale top-level `active` (the
    // v3 gate) rides along unread when `current` says otherwise.
    let s = Settings::from_json(
        r#"{"v":4,"current":{"set":"winter","rows":{"length":{"weight":"off","target":90}},
            "filters":{"languages":["en"]}},
            "profiles":[{"name":"focus","set":"winter","rows":{"novelty":{"weight":"advice"}}},
                        {"set":"ghost"}],
            "sets":[{"name":"winter","nodes":["songs/en"]}],"active":"stale"}"#,
    )
    .expect("a v4 file");
    assert_eq!(
        s.sets.active, "winter",
        "the bundle gates, not the stale member"
    );
    assert_eq!(s.rows.length.target, 90.0);
    assert_eq!(s.sources.languages, ["en"]);
    assert_eq!(s.profiles.len(), 1, "a nameless entry is no entry at all");
    let p = &s.profiles[0];
    assert_eq!((p.name.as_str(), p.set.as_str()), ("focus", "winter"));
    assert_eq!(p.rows.novelty.weight, Weight::Advice);

    // A v3 file still reads: its `active` is the gate, its prose rows
    // become the working criteria.
    let old = Settings::from_json(
        r#"{"v":3,"profiles":{"prose":{"novelty":{"weight":"advice"}}},
            "sets":[{"name":"winter","nodes":["songs/en"]}],"active":"winter"}"#,
    )
    .expect("a v3 file");
    assert_eq!(old.sets.active, "winter");
    assert_eq!(old.rows.novelty.weight, Weight::Advice);
    assert!(old.profiles.is_empty(), "v3 files had no saved profiles");
}

#[test]
fn the_model_rows_save_no_target() {
    let text = Settings {
        rows: RowSet {
            novelty: Dial {
                weight: Weight::Advice,
                target: 42.0,
            },
            ..RowSet::default()
        },
        profiles: vec![Profile {
            name: "focus".into(),
            ..Profile::default()
        }],
        ..Settings::default()
    }
    .to_json()
    .expect("json");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("our own write");
    for rows in [&doc["current"]["rows"], &doc["profiles"][0]["rows"]] {
        let row = &rows["novelty"];
        assert!(
            row.get("target").is_none(),
            "the file shows no number the trainer ignores: {text}"
        );
    }
    // A target written by hand on such a row is read past and dropped: the
    // weight arrives, the number that means nothing there does not.
    let hand =
        Settings::from_json(r#"{"weakness":{"weight":"off","target":3.5}}"#).expect("hand-edited");
    assert_eq!(
        hand.rows.weakness,
        Dial {
            weight: Weight::Off,
            target: 0.0
        },
        "no stray target survives a model row"
    );
}

#[test]
fn sources_apply_and_count_over_the_base_filter() {
    let base = Filter {
        set_nodes: vec![],
        categories: vec![],
        languages: vec![],
        include: vec!["songs/".into()],
        exclude: vec!["songs/en/annie".into()],
    };
    let sel = Sources {
        languages: vec!["en".into()],
        categories: vec!["books".into(), "songs".into()],
    };
    let merged = sel.filter_over(&base);
    assert_eq!(merged.languages, ["en"]);
    assert_eq!(merged.categories, ["books", "songs"]);
    assert_eq!(
        merged.include, base.include,
        "the CLI-only id prefixes ride along so counts mean what the tab shows"
    );
    assert_eq!(merged.exclude, base.exclude);

    let mut filter = base.clone();
    sel.apply_to(&mut filter);
    assert_eq!(
        Sources::from_filter(&filter),
        sel,
        "read back what was written"
    );
}

#[test]
fn selecting_every_value_of_a_dimension_is_the_same_as_selecting_none() {
    let sel = Sources {
        languages: vec!["en".into(), "de".into()],
        categories: vec!["books".into()],
    };
    let norm = sel.normalized(&["en", "de"], &["books", "songs"]);
    assert!(norm.languages.is_empty(), "all chips lit is spelled 'all'");
    assert_eq!(
        norm.categories,
        ["books"],
        "a half-picked dimension keeps its chips"
    );
    // Empty chip universes (a corpus with nothing of that dimension) must not
    // erase a selection that was seeded from elsewhere.
    let open = Sources {
        languages: vec!["cy".into()],
        categories: vec![],
    };
    assert_eq!(open.clone().normalized(&[], &[]), open);
}

#[test]
fn settings_save_criteria_filters_and_profiles_in_one_file() {
    let want = Settings {
        rows: RowSet {
            novelty: Dial {
                weight: Weight::Advice,
                target: 0.0,
            },
            ..RowSet::default()
        },
        sources: Sources {
            languages: vec!["en".into()],
            categories: vec!["songs".into(), "books".into()],
        },
        profiles: vec![Profile {
            name: "winter focus".into(),
            set: "winter".into(),
            ..Profile::default()
        }],
        sets: TextSets {
            sets: vec![TextSet {
                name: "winter".into(),
                nodes: vec!["songs/en".into()],
            }],
            active: "winter".into(),
        },
        slice_map: None,
    };
    let text = want.to_json().expect("plain names and numbers");
    assert_eq!(Settings::from_json(&text).expect("round trip"), want);
    assert!(
        text.contains("\"filters\"") && text.contains("\"profiles\""),
        "the bundle names its sections: {text}"
    );

    // A criteria-only file (the shape every build before the sources tab
    // wrote) loads with an open pool — nothing is excluded by a format that
    // predates the section.
    let old = Settings::from_json(r#"{"v":1,"novelty":{"weight":"advice"}}"#).expect("v1");
    assert_eq!(old.rows.novelty.weight, Weight::Advice);
    assert!(old.sources.is_all(), "no section, no exclusion");

    // The intermediate shape — flat rows *and* a sources section, what the
    // first sources-tab build wrote — keeps both halves.
    let mid = Settings::from_json(
        r#"{"v":1,"novelty":{"weight":"advice"},"sources":{"languages":["de"]}}"#,
    )
    .expect("flat rows with a sources section");
    assert_eq!(mid.rows.novelty.weight, Weight::Advice);
    assert_eq!(mid.rows.length, Settings::default().rows.length);
    assert_eq!(mid.sources.languages, ["de"]);

    // And a plain settings write stays minimal: no empty filters, no
    // profile list, no sets members before the first of each exists
    // (plan `improved-config`).
    let plain = Settings::default().to_json().expect("json");
    assert!(
        !plain.contains("filters") && !plain.contains("profiles") && !plain.contains("sets"),
        "an unselected pool and empty lists write nothing new: {plain}"
    );
}

#[test]
fn the_saved_slice_map_round_trips_and_rejects_strangers() {
    let want = Settings {
        slice_map: Some("colours".into()),
        ..Settings::default()
    };
    let text = want.to_json().expect("one word");
    assert!(text.contains("colours"), "the map rides the file: {text}");
    assert_eq!(Settings::from_json(&text).expect("round trip"), want);

    // A file that never saved a map — everything written before v5 — has
    // none, and a word the viewer does not know reads as never saved.
    let old = Settings::from_json(r#"{"v":4,"slice_map":"rainbow"}"#).expect("junk word");
    assert_eq!(old.slice_map, None);
    assert_eq!(Settings::from_json("{}").expect("empty").slice_map, None);
    assert_eq!(
        Settings::from_json(r#"{"slice_map":"markings"}"#)
            .expect("one section")
            .slice_map
            .as_deref(),
        Some("markings")
    );

    let plain = Settings::default().to_json().expect("json");
    assert!(
        !plain.contains("slice_map"),
        "never saved, not written: {plain}"
    );
}
