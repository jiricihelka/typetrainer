//! Compact names for the tight stats columns.
//!
//! The runs table gives the language four characters and the kind ten;
//! a corpus name longer than its column would only ever show clipped.
//! These aliases trade the full word for one that fits, and they are
//! display-only: the core keeps the raw identifiers, and anything not
//! listed here is shown exactly as it is stored. Everywhere with room —
//! the sidebar, the panel titles, the navigation bar — prints the raw
//! identifier instead, at least ten characters of it (owner,
//! 2026-12-19: "make them support at least 10 char text kind").

/// Display name for a run's language segment, fitting the four-column.
pub(crate) fn short_lang(lang: &str) -> &str {
    match lang {
        "javascript" => "js",
        "python" => "py",
        other => other,
    }
}

/// Display name for a run's kind segment, fitting the ten-column: only
/// names too long for it take an alias now (owner, 2026-12-19, widened
/// the column from eight to ten).
pub(crate) fn short_kind(kind: &str) -> &str {
    match kind {
        // The corpus stores its encyclopedia under the plural id.
        "encyclopedic" | "encyclopedic-entries" => "wiki",
        other => other,
    }
}

/// The human name for a language code, for the navigation bar (owner,
/// 2026-12-19: "human friendly names ... English instead of en"). An
/// unknown code is shown as stored — a corpus may carry any language.
#[must_use]
pub fn lang_name(lang: &str) -> &str {
    match lang {
        "bash" => "Bash",
        "cs" => "Czech",
        "de" => "German",
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "it" => "Italian",
        "ja" => "Japanese",
        "la" => "Latin",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "python" => "Python",
        "ru" => "Russian",
        "sk" => "Slovak",
        "zh" => "Chinese",
        other => other,
    }
}

/// Upper-case first letter of every word for the navigation bars
/// (owner, 2026-12-19: "the texts on the nav bar should be capitilized"
/// — `Statistics`, `Songs`, `By Type`). The identifiers themselves stay
/// as stored; only their display in the bars changes.
#[must_use]
pub fn capitalize(text: &str) -> String {
    text.split(' ')
        .map(|word| match word.chars().next() {
            Some(first) => format!("{}{}", first.to_uppercase(), &word[first.len_utf8()..]),
            None => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_long_names_become_their_aliases() {
        assert_eq!(short_lang("javascript"), "js");
        assert_eq!(short_lang("python"), "py");
        assert_eq!(short_kind("encyclopedic"), "wiki");
        assert_eq!(short_kind("encyclopedic-entries"), "wiki");
    }

    #[test]
    fn everything_else_is_spelled_out() {
        assert_eq!(short_lang("rust"), "rust");
        assert_eq!(short_lang("c"), "c");
        assert_eq!(short_kind("songs"), "songs");
        assert_eq!(short_kind("algorithms"), "algorithms");
        assert_eq!(lang_name("en"), "English");
        assert_eq!(lang_name("konradd"), "konradd");
        assert_eq!(capitalize("by type"), "By Type");
        assert_eq!(capitalize("songs"), "Songs");
        assert_eq!(capitalize(""), "");
    }
}
