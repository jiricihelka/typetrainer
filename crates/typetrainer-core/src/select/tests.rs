//! Unit tests for [`super::select`].

use rand::SeedableRng;
use rand::rngs::SmallRng;

use super::*;
use crate::corpus::{Corpus, Metadata, TextEntry};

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

#[test]
fn slider_weight_decays_linearly() {
    let s = Slider::new(40.0, 80.0); // span 40, tolerance 20
    assert_eq!(s.weight(40.0), 1.0);
    assert_eq!(s.weight(80.0), 1.0);
    assert_eq!(s.weight(90.0), 0.5);
    assert_eq!(s.weight(30.0), 0.5);
    assert_eq!(s.weight(100.0), 0.0);
    assert_eq!(s.weight(20.0), 0.0);
    // point-like slider: tolerance clamps to 1.0
    let p = Slider::new(10.0, 10.0);
    assert_eq!(p.weight(10.5), 0.5);
    assert_eq!(p.weight(11.0), 0.0);
    assert_eq!(Slider::off().weight(1e9), 1.0);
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
fn sliders_never_exclude_only_weaken() {
    let all = corpus_of(&["books/en/short"]);
    let e = &all.entries()[0]; // 10 words, far from the range below
    let f = Filter {
        word_count: Slider::new(1000.0, 2000.0),
        ..Filter::default()
    };
    assert!(f.passes(e), "a far slider still passes absolutely");
    assert_eq!(f.weight(e), 0.0, "but weighs to zero");
}

#[test]
fn zero_weight_entries_fall_back_to_uniform() {
    let all = corpus_of(&["books/en/a", "songs/en/b"]);
    let f = Filter {
        word_count: Slider::new(1e6, 2e6), // everything weighs 0
        ..Filter::default()
    };
    let mut seen = Vec::new();
    for seed in 0..8u64 {
        let picked = select(&all, &f, &mut SmallRng::seed_from_u64(seed)).expect("fallback");
        if !seen.contains(&picked.meta.id) {
            seen.push(picked.meta.id.clone());
        }
    }
    assert_eq!(seen.len(), 2, "uniform fallback reaches both texts");
}

#[test]
fn positive_weight_wins_over_zero_weight() {
    let corpus = Corpus::for_tests(vec![
        entry("books/en/far", 10, 3.0),  // weighs 0 against the slider
        entry("books/en/near", 50, 4.0), // weighs 1.0
    ]);
    let f = Filter {
        word_count: Slider::new(40.0, 80.0),
        ..Filter::default()
    };
    for seed in 0..8u64 {
        let picked =
            select(&corpus, &f, &mut SmallRng::seed_from_u64(seed)).expect("survivors exist");
        assert_eq!(picked.meta.id, "books/en/near");
    }
}

#[test]
fn selection_is_deterministic_per_seed() {
    let all = corpus_of(&["books/en/a", "songs/en/b", "books/de/c"]);
    let f = Filter::default();
    let first = select(&all, &f, &mut rng())
        .expect("survivors exist")
        .meta
        .id
        .clone();
    let again = select(&all, &f, &mut rng())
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
    assert!(select(&all, &f, &mut rng()).is_none());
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
