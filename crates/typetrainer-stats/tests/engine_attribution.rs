//! Integration test: attribution against keylogs produced by the real
//! `typetrainer-core` engine. The unit tests hand-build logs; this suite
//! guarantees the codec contract end-to-end — whatever the engine logs,
//! the stats pipeline reads back the keystrokes it represents (same
//! positions, same outcomes, same count), including backspaces, misses
//! and collapsed whitespace runs.

use typetrainer_core::engine::{KeyStamp, Session};
use typetrainer_stats::attribution::{events, sit_counts, sit_sequence, typed_len};
use typetrainer_stats::context::{TrialContext, contexts};
use typetrainer_stats::history::{Attempt, KeyRecord, ModeTag};
use typetrainer_stats::keyboard::KeyboardProfile;
use typetrainer_stats::model::Model;
use typetrainer_stats::situation::{Situation, Situational};
use typetrainer_stats::tunables::Tunables;

/// The M1 persistence mapping, asserted here so both crates pin it.
fn records(stamps: &[KeyStamp]) -> Vec<KeyRecord> {
    stamps
        .iter()
        .map(|k| {
            if k.correct {
                KeyRecord::correct(k.at_secs, k.pos)
            } else {
                KeyRecord::wrong(k.at_secs, k.pos, k.typed.expect("misses store typed"))
            }
        })
        .collect()
}

/// An `Attempt` as the TUI persists a finished whole-text trial.
fn attempt_from(session: &Session, finished_at: i64) -> Attempt {
    Attempt {
        finished_at,
        text_id: "t/e/x".to_owned(),
        mode: ModeTag::Whole,
        start: 0,
        len: session.text().chars().count(),
        dur_s: session.elapsed_secs(),
        wpm: session.final_wpm(),
        acc: session.accuracy(),
        keys: records(session.keylog()),
    }
}

#[test]
fn clean_run_attributes_one_event_per_char_except_whitespace() {
    let text = "the quick brown fox";
    let mut session = Session::new(text);
    for c in text.chars() {
        session.on_char(c);
    }
    assert!(session.is_finished());

    let keys = records(session.keylog());
    assert_eq!(keys.len(), text.chars().count());
    let ctxs = contexts(text, &keys);
    assert_eq!(ctxs.len(), keys.len());
    assert!(ctxs.iter().all(TrialContext::ok));

    let mut store = Situational::new();
    let evs = events(
        &attempt_from(&session, 1_000),
        text,
        &KeyboardProfile::default_us(),
        &mut store,
    );
    let letters = text.chars().filter(|c| !c.is_whitespace()).count();
    assert_eq!(evs.len(), letters, "whitespace keystrokes are not modeled");
    assert!(evs.iter().all(|e| e.ok));

    // The per-text SitId sequence agrees with the event walk.
    let seq = sit_sequence(text, &KeyboardProfile::default_us(), &mut store);
    assert_eq!(seq.len(), text.chars().count());
    assert_eq!(typed_len(&seq, 0, seq.len()), letters);
    let total: u32 = sit_counts(&seq, 0, seq.len())
        .into_iter()
        .map(|c| c.1)
        .sum();
    assert_eq!(total as usize, letters);
}

#[test]
fn miss_and_retry_land_on_the_same_situation() {
    // "the quick": press 'x' for the 'q', backspace to the word start,
    // then spell it right — the engine logs both keystrokes at the 'q'.
    let text = "the quick";
    let mut session = Session::new(text);
    for c in "the ".chars() {
        session.on_char(c);
    }
    session.on_char('x'); // miss on 'q' (index 4)
    session.on_backspace(); // back to the word start
    for c in "quick".chars() {
        session.on_char(c);
    }
    session.finish_now();

    let keys = records(session.keylog());
    // The space run collapses to one logged keystroke at its start:
    // t h e <space> x q u i c k
    assert_eq!(keys.len(), 10);
    let misses: Vec<&KeyRecord> = keys.iter().filter(|k| !k.ok).collect();
    assert_eq!(misses.len(), 1);
    assert_eq!((misses[0].pos, misses[0].typed), (4, Some('x')));

    let mut a = attempt_from(&session, 1_000);
    a.mode = ModeTag::TimeTrial { secs: 60 };
    let mut model = Model::new(KeyboardProfile::default_us(), Tunables::default());
    model.absorb(&a, text);

    let now = 1_000.0;
    let stats = model.weakest(now, 10);
    let q = stats
        .iter()
        .find(|s| {
            s.situation
                == Situation {
                    prev: None,
                    target: 'q',
                }
        })
        .expect("the missed word-start q leads the ranking");
    assert_eq!((q.fail, q.ok), (1, 1));
    assert!(q.need > 0.0, "a miss outweighs its own damp: {q:?}");
    assert!(
        stats.iter().all(|s| s.fail <= 1),
        "nothing else failed: {:?}",
        stats
            .iter()
            .map(|s| (s.situation.to_string(), s.fail))
            .collect::<Vec<_>>()
    );
}

#[test]
fn slice_filtering_cuts_the_event_stream() {
    // Type the whole text, then attribute as if only "quick" (4..9) had
    // been practiced — the round-5 slice contract.
    let text = "the quick brown";
    let mut session = Session::new(text);
    for c in text.chars() {
        session.on_char(c);
    }
    let mut a = attempt_from(&session, 1_000);
    a.start = 4;
    a.len = 5;
    let mut store = Situational::new();
    let evs = events(&a, text, &KeyboardProfile::default_us(), &mut store);
    assert_eq!(evs.len(), 5, "q u i c k");
    assert_eq!(store.len(), 5, "five distinct digraphs inside the slice");
}

#[test]
fn whitespace_run_collapses_to_one_keystroke_at_its_start() {
    let text = "a  b"; // double space
    let mut session = Session::new(text);
    for c in text.chars() {
        session.on_char(c);
    }
    let keys = records(session.keylog());
    assert_eq!(keys.len(), 3, "a, one space seal, b");
    assert_eq!(keys[1].pos, 1, "logged at the run start");
    let ctxs = contexts(text, &keys);
    assert_eq!(ctxs[1].word, "");
    let seq = sit_sequence(
        text,
        &KeyboardProfile::default_us(),
        &mut Situational::new(),
    );
    assert_eq!(typed_len(&seq, 0, seq.len()), 2);
}

#[test]
fn empty_session_produces_an_empty_log() {
    let session = Session::new("never typed");
    let a = attempt_from(&session, 1_000);
    assert_eq!(a.keys, Vec::new());
    assert_eq!(contexts(session.text(), &a.keys), Vec::new());
    let mut model = Model::new(KeyboardProfile::default_us(), Tunables::default());
    model.absorb(&a, session.text());
    assert_eq!(model.weakest(1_000.0, 10), Vec::new());
}
