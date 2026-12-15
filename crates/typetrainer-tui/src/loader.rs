//! Corpus loading: pair `<name>.json` sidecars with `<name>.<ext>` files
//! across the embedded corpus, `$TYPETRAINER_TEXTS` and `--texts` dirs.
//!
//! All discovery/IO lives here; validation and merging stay in
//! `typetrainer_core::corpus`. Later roots override earlier ones per id.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use typetrainer_core::corpus::{Corpus, RawSource};

/// The built-in corpus, compiled into the binary.
static EMBEDDED: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../resources/texts");

/// Env var holding extra corpus roots as a platform path list.
const ENV_TEXTS: &str = "TYPETRAINER_TEXTS";

/// One candidate entry kept as owned strings while it is paired up.
struct Owned {
    location: String,
    category: String,
    language: String,
    name: String,
    metadata_json: String,
    content: String,
}

impl Owned {
    fn raw(&self) -> RawSource<'_> {
        RawSource {
            location: self.location.clone(),
            category: &self.category,
            language: &self.language,
            name: &self.name,
            metadata_json: &self.metadata_json,
            content: &self.content,
        }
    }
}

/// Load every corpus root in order and validate. Returns the corpus plus
/// one warning line per skipped/unreadable piece — loading never fails on
/// a bad entry.
#[must_use]
pub fn load(extra_dirs: &[PathBuf]) -> (Corpus, Vec<String>) {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();

    collect_embedded(&mut entries, &mut warnings);
    if let Some(list) = std::env::var_os(ENV_TEXTS) {
        for dir in std::env::split_paths(&list) {
            collect_dir(&dir, &mut entries, &mut warnings);
        }
    }
    for dir in extra_dirs {
        collect_dir(dir, &mut entries, &mut warnings);
    }

    let (corpus, errors) = Corpus::from_sources(entries.iter().map(Owned::raw));
    warnings.extend(errors);
    (corpus, warnings)
}

/// Pair sidecar/text files of one `<category>/<language>/` directory.
/// `files` maps file name to contents.
fn pair_up(
    category: &str,
    language: &str,
    files: BTreeMap<String, String>,
    out: &mut Vec<Owned>,
    warnings: &mut Vec<String>,
) {
    let mut sidecars = Vec::new();
    let mut texts = BTreeMap::new();
    for (file_name, contents) in files {
        let path = Path::new(&file_name);
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            warnings.push(format!("{category}/{language}/{file_name}: odd file name"));
            continue;
        };
        if path.extension().is_some_and(|e| e == "json") {
            sidecars.push((stem.to_owned(), contents));
        } else {
            texts.insert(stem.to_owned(), contents);
        }
    }
    for (stem, metadata_json) in sidecars {
        match texts.remove(&stem) {
            Some(content) => out.push(Owned {
                location: format!("{category}/{language}/{stem}"),
                category: category.to_owned(),
                language: language.to_owned(),
                name: stem,
                metadata_json,
                content,
            }),
            None => warnings.push(format!(
                "{category}/{language}/{stem}: metadata has no matching text file"
            )),
        }
    }
    for stem in texts.keys() {
        warnings.push(format!(
            "{category}/{language}/{stem}: text file has no metadata sidecar"
        ));
    }
}

fn read_str(path: &Path, warnings: &mut Vec<String>) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Some(contents),
        Err(err) => {
            warnings.push(format!("{}: unreadable: {err}", path.display()));
            None
        }
    }
}

/// Scan one on-disk corpus root: `<root>/<category>/<language>/<files>`.
fn collect_dir(root: &Path, out: &mut Vec<Owned>, warnings: &mut Vec<String>) {
    let Ok(categories) = std::fs::read_dir(root) else {
        warnings.push(format!("{}: no readable corpus here", root.display()));
        return;
    };
    for category in categories.flatten() {
        if !category.path().is_dir() {
            warnings.push(format!(
                "{}: stray file in corpus root",
                category.path().display()
            ));
            continue;
        }
        let Ok(languages) = std::fs::read_dir(category.path()) else {
            warnings.push(format!(
                "{}: unreadable category directory",
                category.path().display()
            ));
            continue;
        };
        for language in languages.flatten() {
            if !language.path().is_dir() {
                warnings.push(format!(
                    "{}: stray file in category directory",
                    language.path().display()
                ));
                continue;
            }
            let mut files = BTreeMap::new();
            let Ok(entries) = std::fs::read_dir(language.path()) else {
                warnings.push(format!(
                    "{}: unreadable language directory",
                    language.path().display()
                ));
                continue;
            };
            for file in entries.flatten() {
                let path = file.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Some(contents) = read_str(&path, warnings) {
                    files.insert(name.to_owned(), contents);
                }
            }
            let category_name = category.file_name();
            let language_name = language.file_name();
            pair_up(
                category_name.to_string_lossy().as_ref(),
                language_name.to_string_lossy().as_ref(),
                files,
                out,
                warnings,
            );
        }
    }
}

/// Walk the embedded corpus: same `<category>/<language>/<files>` shape.
fn collect_embedded(out: &mut Vec<Owned>, warnings: &mut Vec<String>) {
    for category in EMBEDDED.dirs() {
        for language in category.dirs() {
            let Some(category_name) = category.path().file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(language_name) = language.path().file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let mut files = BTreeMap::new();
            for file in language.files() {
                if let (Some(name), Some(contents)) = (
                    file.path().file_name().and_then(|n| n.to_str()),
                    file.contents_utf8(),
                ) {
                    files.insert(name.to_owned(), contents.to_owned());
                }
            }
            pair_up(category_name, language_name, files, out, warnings);
        }
    }
}

#[cfg(test)]
mod tests;
