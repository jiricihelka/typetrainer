use super::*;

/// A record with the awkward bits: unicode id and typed char, a time
/// trial, fractional floats.
fn sample() -> Attempt {
    Attempt {
        finished_at: 1_797_552_000,
        text_id: "songs/de/funf".to_owned(),
        mode: ModeTag::TimeTrial { secs: 120 },
        start: 7,
        len: 42,
        dur_s: 118.737,
        wpm: 41.2,
        acc: 0.936_170_212_765_957_4,
        keys: vec![KeyRecord::correct(0.3125, 7), KeyRecord::wrong(1.5, 8, 'ü')],
    }
}

fn store(rows: &[&Attempt]) -> Vec<u8> {
    let mut bytes = HEADER.to_vec();
    for row in rows {
        bytes.extend_from_slice(&encode_row(row));
    }
    bytes
}

#[test]
fn a_row_round_trips_exactly() {
    let attempt = sample();
    let row = encode_row(&attempt);
    let (got, note) = decode_rows(&store(&[&attempt]));
    assert_eq!(got, [attempt], "every field including float bits");
    assert_eq!(note, None);
    assert_eq!(
        &row[..4],
        &u32::try_from(row.len() - 4).expect("short").to_le_bytes()
    );
}

#[test]
fn a_row_without_keys_round_trips() {
    let attempt = Attempt {
        keys: Vec::new(),
        ..sample()
    };
    let (got, note) = decode_rows(&store(&[&attempt]));
    assert_eq!(got, [attempt]);
    assert_eq!(note, None);
}

#[test]
fn rows_decode_in_file_order() {
    let a = sample();
    let b = Attempt {
        text_id: "books/en/one".to_owned(),
        mode: ModeTag::Whole,
        ..sample()
    };
    let (got, note) = decode_rows(&store(&[&a, &b]));
    assert_eq!(got, [a, b]);
    assert_eq!(note, None);
}

#[test]
fn an_empty_file_is_an_empty_day() {
    let (got, note) = decode_rows(&[]);
    assert_eq!(got, [] as [Attempt; 0]);
    assert_eq!(note, None, "a crash before the first row is not a warning");
}

#[test]
fn a_foreign_version_or_bad_magic_rejects_the_file() {
    let mut newer = store(&[&sample()]);
    newer[4] = 7;
    let (got, note) = decode_rows(&newer);
    assert!(got.is_empty(), "an unknown layout is never guessed at");
    let note = note.expect("note");
    assert!(note.contains("version 7"), "{note}");

    let (got, note) = decode_rows(b"XXXX\x01");
    assert_eq!(got, [] as [Attempt; 0]);
    assert!(note.expect("note").contains("history store"));

    let (got, note) = decode_rows(b"TTH");
    assert_eq!(
        got,
        [] as [Attempt; 0],
        "even the magic cannot be trusted here"
    );
    assert!(note.expect("note").contains("header"));
}

#[test]
fn a_truncated_tail_row_drops_only_it_and_reports() {
    let a = sample();
    let b = Attempt {
        text_id: "books/en/two".to_owned(),
        ..sample()
    };
    let mut bytes = store(&[&a, &b]);
    let cut = bytes.len() - 3;
    bytes.truncate(cut);
    let (got, note) = decode_rows(&bytes);
    assert_eq!(got, [a], "the earlier row survives a crash mid-append");
    let note = note.expect("note");
    assert!(note.contains("row 2"), "{note}");
}

#[test]
fn a_corrupt_row_stops_the_file_where_it_lies() {
    let good = store(&[&sample()]);
    let mut corrupt = encode_row(&sample());
    corrupt[12] = 9; // mode tag (past the 4-byte prefix and finished_at)
    let mut bytes = HEADER.to_vec();
    bytes.extend_from_slice(&good[HEADER.len()..]);
    bytes.extend_from_slice(&corrupt);
    bytes.extend_from_slice(&encode_row(&sample()));
    let (got, note) = decode_rows(&bytes);
    assert_eq!(got.len(), 1, "the bad row and the good one after it drop");
    let note = note.expect("note");
    assert!(
        note.contains("row 2") && note.contains("mode tag"),
        "{note}"
    );
}

#[test]
fn day_names_are_utc_and_sort_like_their_days() {
    assert_eq!(day_name(0), "1970-01-01");
    assert_eq!(day_name(86_400 - 1), "1970-01-01");
    assert_eq!(day_name(-1), "1969-12-31");
    assert_eq!(day_name(1_709_164_800), "2024-02-29", "leap day");
    assert_eq!(day_name(1_709_769_600), "2024-03-07");
    assert_eq!(day_name(1_797_552_000), "2026-12-18");
    assert_eq!(day_name(1_767_225_600), "2026-01-01");
    let earlier = day_name(1_000_000_000);
    let later = day_name(2_000_000_000);
    assert!(
        earlier < later,
        "names sort chronologically: {earlier} < {later}"
    );
}
