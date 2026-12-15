//! Corpus model: metadata sidecars, entries, validation and merging.
//!
//! I/O free: the TUI discovers files (embedded and on disk) and hands the
//! raw parts to [`build_entry`] / [`Corpus::from_sources`].

use serde::Deserialize;

/// Metadata of one text, parsed from its `<name>.json` sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Metadata {
    /// `category/language/name` identifier; must match the file location.
    pub id: String,
    /// Human-readable title.
    pub title: String,
    /// ISO 639-1 code (prose) or programming language name (code).
    pub language: String,
    /// Semantic category, e.g. `books`, `algorithms`.
    pub category: String,
    /// Author, when known.
    #[serde(default)]
    pub author: Option<String>,
    /// Year of creation or publication.
    #[serde(default)]
    pub year: Option<u32>,
    /// Where the text came from; required unless `license` is `cc0-1.0`.
    #[serde(default)]
    pub source: Option<String>,
    /// License identifier (`public-domain`, `cc0-1.0`, ...).
    #[serde(default)]
    pub license: Option<String>,
    /// Free-form tags.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// One validated practice text with precomputed filter metrics.
#[derive(Debug, Clone)]
pub struct TextEntry {
    /// Parsed metadata.
    pub meta: Metadata,
    /// The practice text itself, stripped of leading/trailing whitespace
    /// at load.
    pub text: String,
    /// Whitespace-separated word count (computed at load, never trusted
    /// from metadata).
    pub word_count: usize,
    /// Mean word length in characters.
    pub avg_word_len: f64,
}

/// Raw, unvalidated contents of one candidate entry, assembled by the
/// loader from a `<category>/<language>/<name>.json` + text-file pair.
#[derive(Debug)]
pub struct RawSource<'a> {
    /// Human-readable location for error messages.
    pub location: String,
    /// Category directory name.
    pub category: &'a str,
    /// Language directory name.
    pub language: &'a str,
    /// File stem shared by the sidecar and the text file.
    pub name: &'a str,
    /// Contents of `<name>.json`.
    pub metadata_json: &'a str,
    /// Contents of the text file.
    pub content: &'a str,
}

/// Parse, validate and measure one raw source. The text is trimmed of
/// leading/trailing whitespace before it is stored or measured.
///
/// # Errors
///
/// Returns every problem found in the entry (bad JSON, empty or mismatched
/// metadata fields, non-slug path components, empty content, missing
/// `source` on non-CC0 texts) as one message per issue — never a panic.
pub fn build_entry(raw: &RawSource<'_>) -> Result<TextEntry, Vec<String>> {
    let mut errors = Vec::new();
    let meta: Metadata = match serde_json::from_str(raw.metadata_json) {
        Ok(meta) => meta,
        Err(err) => {
            return Err(vec![format!("{}: metadata: {err}", raw.location)]);
        }
    };

    for (field, value) in [
        ("id", &meta.id),
        ("title", &meta.title),
        ("language", &meta.language),
        ("category", &meta.category),
    ] {
        if value.trim().is_empty() {
            errors.push(format!(
                "{}: metadata field `{field}` is empty",
                raw.location
            ));
        }
    }

    let slug_ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with(['-', '_', '.'])
            && s.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
            })
    };
    for part in [raw.category, raw.language, raw.name] {
        if !slug_ok(part) {
            errors.push(format!(
                "{}: `{part}` is not a lowercase slug (a-z 0-9 - _ .)",
                raw.location
            ));
        }
    }
    if meta.category != raw.category {
        errors.push(format!(
            "{}: metadata category `{}` does not match directory `{}`",
            raw.location, meta.category, raw.category
        ));
    }
    if meta.language != raw.language {
        errors.push(format!(
            "{}: metadata language `{}` does not match directory `{}`",
            raw.location, meta.language, raw.language
        ));
    }
    let expected_id = format!("{}/{}/{}", raw.category, raw.language, raw.name);
    if meta.id != expected_id {
        errors.push(format!(
            "{}: metadata id `{}` does not match location id `{expected_id}`",
            raw.location, meta.id
        ));
    }
    if raw.content.trim().is_empty() {
        errors.push(format!("{}: text file is empty", raw.location));
    }
    if meta.license.as_deref() != Some("cc0-1.0")
        && meta.source.as_deref().is_none_or(str::is_empty)
    {
        errors.push(format!(
            "{}: `source` is required unless the license is cc0-1.0",
            raw.location
        ));
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let text = raw.content.trim().to_owned();
    let words: Vec<&str> = text.split_whitespace().collect();
    let word_count = words.len();
    let chars: usize = words.iter().map(|w| w.chars().count()).sum();
    Ok(TextEntry {
        meta,
        text,
        word_count,
        avg_word_len: chars as f64 / word_count as f64,
    })
}

/// Loaded, validated corpus; later sources replace earlier entries that
/// share an id.
#[derive(Debug, Default)]
pub struct Corpus {
    entries: Vec<TextEntry>,
}

impl Corpus {
    /// Build a corpus from sources in load order (later wins per id).
    /// Returns the corpus plus one error line per rejected entry — a bad
    /// entry never aborts the load.
    pub fn from_sources<'a>(
        sources: impl IntoIterator<Item = RawSource<'a>>,
    ) -> (Self, Vec<String>) {
        let mut entries: Vec<TextEntry> = Vec::new();
        let mut errors = Vec::new();
        for raw in sources {
            match build_entry(&raw) {
                Ok(entry) => match entries.iter_mut().find(|e| e.meta.id == entry.meta.id) {
                    Some(existing) => *existing = entry,
                    None => entries.push(entry),
                },
                Err(mut entry_errors) => errors.append(&mut entry_errors),
            }
        }
        (Self { entries }, errors)
    }

    /// All entries in stable load order.
    #[must_use]
    pub fn entries(&self) -> &[TextEntry] {
        &self.entries
    }

    /// True when no usable text was found.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry by exact id, else by the first matching id prefix.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&TextEntry> {
        self.entries
            .iter()
            .find(|e| e.meta.id == id)
            .or_else(|| self.entries.iter().find(|e| e.meta.id.starts_with(id)))
    }

    /// Test-only corpus of already-built entries (skips validation).
    #[cfg(test)]
    pub(crate) fn for_tests(entries: Vec<TextEntry>) -> Self {
        Self { entries }
    }
}

/// Count whitespace-separated words in a text.
#[must_use]
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests;
