//! Unit tests for [`super::keyboard`] — the US-QWERTY default table,
//! folding and the unknown bucket.

use super::*;

#[test]
fn us_default_has_the_standard_finger_assignments() {
    let kb = KeyboardProfile::default_us();
    assert_eq!(kb.name(), "us-qwerty");
    // Home row: pinkies on the ends, index fingers cover fg / hj.
    assert_eq!(kb.key('a').finger, Finger::LeftPinky);
    assert_eq!(kb.key('s').finger, Finger::LeftRing);
    assert_eq!(kb.key('d').finger, Finger::LeftMiddle);
    assert_eq!(kb.key('f').finger, Finger::LeftIndex);
    assert_eq!(kb.key('g').finger, Finger::LeftIndex);
    assert_eq!(kb.key('h').finger, Finger::RightIndex);
    assert_eq!(kb.key('j').finger, Finger::RightIndex);
    assert_eq!(kb.key('k').finger, Finger::RightMiddle);
    assert_eq!(kb.key('l').finger, Finger::RightRing);
    assert_eq!(kb.key(';').finger, Finger::RightPinky);
    // The classic hard ones: `q` and `p` on the pinkies, space on a thumb.
    assert_eq!(kb.key('q').finger, Finger::LeftPinky);
    assert_eq!(kb.key('p').finger, Finger::RightPinky);
    assert_eq!(kb.key(' ').finger, Finger::Thumb);
}

#[test]
fn positions_place_rows_and_fold_shifted_glyphs() {
    let kb = KeyboardProfile::default_us();
    assert_eq!((kb.key('a').col, kb.key('a').row), (0, 2));
    assert_eq!((kb.key('q').col, kb.key('q').row), (0, 1));
    assert_eq!((kb.key('m').col, kb.key('m').row), (6, 3));
    // Shifted glyphs share their base key's position.
    assert_eq!(kb.key('?').col, kb.key('/').col);
    assert_eq!(kb.key('?').row, kb.key('/').row);
}

#[test]
fn uppercase_folds_to_the_lowercase_key() {
    let kb = KeyboardProfile::default_us();
    assert_eq!(kb.key('Q'), kb.key('q'));
    assert_eq!(kb.key('A').finger, Finger::LeftPinky);
}

#[test]
fn unmapped_chars_land_in_the_unknown_bucket() {
    let kb = KeyboardProfile::default_us();
    let euro = kb.key('€');
    assert_eq!(euro.finger, Finger::Unknown);
    assert_eq!((euro.col, euro.row), (-1, -1));
    assert_eq!(euro, KeyInfo::UNKNOWN);
}

#[test]
fn hands_follow_fingers_and_stay_ambiguous_for_thumb() {
    assert_eq!(Finger::LeftIndex.hand(), Some(Hand::Left));
    assert_eq!(Finger::RightPinky.hand(), Some(Hand::Right));
    assert_eq!(Finger::Thumb.hand(), None);
    assert_eq!(Finger::Unknown.hand(), None);
}

#[test]
fn bigram_overrides_replace_the_per_char_default() {
    let kb = KeyboardProfile::default_us().with_bigram(
        't',
        'y',
        (Finger::LeftIndex, Finger::RightIndex),
    );
    assert_eq!(
        kb.fingers('t', 'y'),
        (Finger::LeftIndex, Finger::RightIndex)
    );
    // The default table already assigns t/y that way — assert an override
    // that deviates instead.
    let odd = KeyboardProfile::default_us().with_bigram(
        'q',
        'u',
        (Finger::LeftMiddle, Finger::RightMiddle),
    );
    assert_eq!(
        odd.fingers('q', 'u'),
        (Finger::LeftMiddle, Finger::RightMiddle),
        "the bigram beats the per-char table"
    );
    assert_eq!(
        kb.fingers('q', 'u'),
        (Finger::LeftPinky, Finger::RightIndex),
        "pairs without an override keep the defaults"
    );
}
