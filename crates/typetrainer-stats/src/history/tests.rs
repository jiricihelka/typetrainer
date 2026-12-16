use super::*;

fn sample() -> Attempt {
    Attempt {
        finished_at: 1_766_000_000,
        text_id: "songs/en/annie".to_owned(),
        mode: ModeTag::TimeTrial { secs: 60 },
        start: 1810,
        len: 420,
        dur_s: 58.9,
        wpm: 41.2,
        acc: 0.94,
        keys: vec![
            KeyRecord::correct(0.31, 4),
            KeyRecord::wrong(0.55, 5, 'y'),
            KeyRecord::correct(0.80, 5),
        ],
    }
}

#[test]
fn line_round_trips() {
    let attempt = sample();
    let line = encode_line(&attempt).expect("json is infallible for records");
    assert_eq!(decode_line(&line).expect("round trip"), attempt);
}

#[test]
fn line_has_the_documented_shape() {
    let line = encode_line(&sample()).expect("json");
    assert_eq!(
        line,
        r#"{"v":1,"t":1766000000,"id":"songs/en/annie","mode":"time:60","start":1810,"len":420,"dur_s":58.9,"wpm":41.2,"acc":0.94,"keys":[[0.31,4,true],[0.55,5,false,"y"],[0.8,5,true]]}"#
    );
}

#[test]
fn typed_is_stored_only_on_failures() {
    let attempt = Attempt {
        keys: vec![KeyRecord::correct(1.0, 0), KeyRecord::wrong(2.0, 1, 'x')],
        ..sample()
    };
    let line = encode_line(&attempt).expect("json");
    assert!(line.contains("[1.0,0,true]"), "hits stay 3-wide: {line}");
    assert!(line.contains("[2.0,1,false,\"x\"]"), "misses carry typed");
    assert_eq!(decode_line(&line).expect("round trip"), attempt);
}

#[test]
fn mode_tags_round_trip_and_reject_junk() {
    for tag in ["whole", "time:30", "time:120"] {
        let parsed = ModeTag::parse(tag).expect("valid tag");
        assert_eq!(parsed.to_string(), tag);
    }
    assert_eq!(ModeTag::parse("time"), None);
    assert_eq!(ModeTag::parse("time:abc"), None);
    assert!(decode_line(r#"{"v":1,"t":0,"id":"a","mode":"half","start":0,"len":1,"dur_s":1,"wpm":1,"acc":1,"keys":[]}"#).is_err());
}

#[test]
fn corrupt_key_arrays_are_rejected() {
    let bad = [
        r#"{"v":1,"t":0,"id":"a","mode":"whole","start":0,"len":1,"dur_s":1,"wpm":1,"acc":1,"keys":[[0.1,"x",true]]}"#,
        r#"{"v":1,"t":0,"id":"a","mode":"whole","start":0,"len":1,"dur_s":1,"wpm":1,"acc":1,"keys":[[0.1,2,3,4,5]]}"#,
        r#"{"v":1,"t":0,"id":"a","mode":"whole","start":0,"len":1,"dur_s":1,"wpm":1,"acc":1,"keys":[[0.1,2,false,"yy"]]}"#,
        r#"{"v":1,"t":0,"id":"a","mode":"whole","start":0,"len":1,"dur_s":1,"wpm":1,"acc":1,"keys":[[0.1]]}"#,
    ];
    for line in bad {
        assert!(decode_line(line).is_err(), "must reject: {line}");
    }
}

#[test]
fn parse_log_skips_a_truncated_tail() {
    let good = [
        encode_line(&sample()).expect("json"),
        encode_line(&Attempt {
            text_id: "books/en/one".to_owned(),
            ..sample()
        })
        .expect("json"),
    ];
    let doc = format!("{}\n{}\n{{\"v\":1,\"t\":17", good[0], good[1]);
    let (attempts, warning) = parse_log(&doc);
    assert_eq!(attempts.len(), 2, "truncated last line skipped");
    let warning = warning.expect("one warning");
    assert!(warning.contains("1 line"), "warning: {warning}");
    assert_eq!(attempts[1].text_id, "books/en/one");
}

#[test]
fn parse_log_skips_foreign_schema_and_blanks() {
    let newer = encode_line(&sample())
        .expect("json")
        .replace(r#"{"v":1,"#, r#"{"v":2,"#);
    let doc = format!("\n{newer}\n{}\n", encode_line(&sample()).expect("json"));
    let (attempts, warning) = parse_log(&doc);
    assert_eq!(attempts.len(), 1, "v2 skipped, blanks ignored");
    assert!(
        warning
            .expect("warning")
            .contains("unsupported schema version 2"),
    );
}

#[test]
fn key_time_derives_the_event_clock() {
    let attempt = Attempt {
        finished_at: 1000,
        dur_s: 10.0,
        ..sample()
    };
    let key = KeyRecord::correct(0.5, 0);
    assert!((attempt.key_time(&key) - 990.5).abs() < 1e-9);
}
