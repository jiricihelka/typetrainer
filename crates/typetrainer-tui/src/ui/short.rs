//! Compact names for the tight stats columns.
//!
//! The runs table gives the language four characters and the kind eight;
//! a handful of corpus names are longer than their column and would only
//! ever show clipped. These aliases trade the full word for one that
//! fits, and they are display-only: the core keeps the raw identifiers,
//! and anything not listed here is shown exactly as it is stored.

/// Display name for a run's language segment, fitting the four-column.
pub(super) fn short_lang(lang: &str) -> &str {
    match lang {
        "javascript" => "js",
        "python" => "py",
        other => other,
    }
}

/// Display name for a text's kind segment, fitting the eight-column.
pub(super) fn short_kind(kind: &str) -> &str {
    match kind {
        "algorithms" => "algo",
        // The corpus stores its encyclopedia under the plural id.
        "encyclopedic" | "encyclopedic-entries" => "wiki",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_long_names_become_their_aliases() {
        assert_eq!(short_lang("javascript"), "js");
        assert_eq!(short_lang("python"), "py");
        assert_eq!(short_kind("algorithms"), "algo");
        assert_eq!(short_kind("encyclopedic"), "wiki");
        assert_eq!(short_kind("encyclopedic-entries"), "wiki");
    }

    #[test]
    fn everything_else_is_spelled_out() {
        assert_eq!(short_lang("rust"), "rust");
        assert_eq!(short_lang("c"), "c");
        assert_eq!(short_kind("songs"), "songs");
        assert_eq!(short_kind("articles"), "articles");
    }
}
