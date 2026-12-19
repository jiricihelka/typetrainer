//! Seed named slice trees into the corpus sidecars (plan `named-slices`).
//!
//! Run from the repository root:
//!
//! ```text
//! cargo run -p typetrainer-core --example seed-slices -- resources/texts
//! cargo run -p typetrainer-core --example seed-slices -- resources/texts --force
//! ```
//!
//! Ranges are mechanical — paragraph edges, with over-long book
//! paragraphs split at sentence boundaries into parts — and names follow
//! category heuristics (`Verse N` / `Chorus` for songs with
//! repeated-stanza detection, `Stanza N` for poems, `Paragraph N` for
//! prose, the leading banner comment for code). Every node also gets a
//! **short** label (plan `named-slices` M6): structural names compress
//! (`Verse 3` → `V3`, `Chorus 2` → `C2`, `Part 4` → `P4`), anything else
//! keeps its name or a word-boundary cut of it. The hand pass then
//! edits **names** (and their shorts), never numbers: re-running with
//! `--force` rewrites the `"slices"` block of every sidecar, so hand
//! names are only safe once committed. Sidecars keep their own
//! formatting: the block is appended as one indented entry, the last
//! key of the object.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use typetrainer_core::corpus::MAX_SLICE_SHORT;

/// Chars a book paragraph may span before it is cut into parts, and the
/// part size the cut aims at. Time-trial bands and whole budgets settle
/// around these; a lone oversized node would be offered whole anyway.
const BOOK_PARAGRAPH_MAX: usize = 700;
const BOOK_PART_TARGET: usize = 550;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().as_deref().unwrap_or("resources/texts"));
    let force = args.any(|a| a == "--force");
    if !root.is_dir() {
        eprintln!("not a directory: {}", root.display());
        return ExitCode::FAILURE;
    }
    let mut sidecars = Vec::new();
    collect(&root, &mut sidecars);
    sidecars.sort();
    let (mut seeded, mut kept, mut failed) = (0_usize, 0_usize, 0_usize);
    for sidecar in &sidecars {
        match seed_one(sidecar, force) {
            Outcome::Seeded => seeded += 1,
            Outcome::Kept => kept += 1,
            Outcome::Failed(why) => {
                failed += 1;
                eprintln!("{}: {why}", sidecar.display());
            }
        }
    }
    println!(
        "{} sidecars: {seeded} seeded, {kept} kept, {failed} failed",
        sidecars.len()
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

enum Outcome {
    Seeded,
    Kept,
    Failed(String),
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, out);
            } else if path.extension().is_some_and(|e| e == "json") {
                out.push(path);
            }
        }
    }
}

/// One sidecar: pair the content file, build the tree, splice the
/// `slices` block in.
fn seed_one(sidecar: &Path, force: bool) -> Outcome {
    let Ok(json) = read(sidecar) else {
        return Outcome::Failed("cannot read the sidecar".to_owned());
    };
    if json.contains("\"slices\"") {
        if !force {
            return Outcome::Kept;
        }
        if !json.contains(SLICES_KEY) {
            return Outcome::Failed(
                "its `slices` key has a shape the tool cannot strip".to_owned(),
            );
        }
    }
    let Some(content_path) = content_of(sidecar) else {
        return Outcome::Failed("no content file next to the sidecar".to_owned());
    };
    let Ok(content) = read(&content_path) else {
        return Outcome::Failed("cannot read the content".to_owned());
    };
    let category = sidecar
        .parent()
        .and_then(Path::parent)
        .and_then(|p| p.file_name())
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let text: Vec<char> = content.trim().chars().collect();
    if text.is_empty() {
        return Outcome::Failed("the content is empty".to_owned());
    }
    let tree = tree_for(&category, &text);
    let updated = put_slices(&json, &slices_block(&tree));
    if let Err(e) = serde_json::from_str::<serde_json::Value>(&updated) {
        return Outcome::Failed(format!("the spliced sidecar is invalid: {e}"));
    }
    match fs::write(sidecar, updated) {
        Ok(()) => Outcome::Seeded,
        Err(e) => Outcome::Failed(format!("cannot write: {e}")),
    }
}

fn read(path: &Path) -> std::io::Result<String> {
    fs::read_to_string(path)
}

/// The content file paired with a sidecar: same stem, any extension but
/// `json` (the loader pairs the same way).
fn content_of(sidecar: &Path) -> Option<PathBuf> {
    let stem = sidecar.file_stem()?.to_str()?;
    let dir = sidecar.parent()?;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_stem().is_some_and(|s| s == stem)
            && path.extension().is_some_and(|e| e != "json")
        {
            return Some(path);
        }
    }
    None
}

/// One node of the tree under construction.
enum Node {
    Leaf {
        name: String,
        start: usize,
        len: usize,
    },
    Branch {
        name: String,
        start: usize,
        len: usize,
        kids: Vec<Node>,
    },
}

impl Node {
    fn to_json(&self) -> String {
        let (name, start, len) = match self {
            Self::Leaf { name, start, len }
            | Self::Branch {
                name,
                start,
                len,
                kids: _,
            } => (name.as_str(), *start, *len),
        };
        let base = format!(
            "{{\"name\":{},\"short\":{},\"start\":{start},\"len\":{len}",
            serde_json::Value::from(name),
            serde_json::Value::from(short_for(name).as_str())
        );
        match self {
            Self::Leaf { .. } => format!("{base}}}"),
            Self::Branch { kids, .. } => {
                let inner: Vec<String> = kids.iter().map(Self::to_json).collect();
                format!("{base},\"slices\":[{}]}}", inner.join(","))
            }
        }
    }
}

/// The `short` label of a name (plan `named-slices` M6): structural
/// names compress — `Verse 3` → `V3`, `Chorus` → `C`, `Stanza 2` → `S2`,
/// `Part 4` and `Paragraph 4` → `P4`; anything else keeps its name when
/// it fits [`MAX_SLICE_SHORT`], else its leading words within the cap.
/// Equal names always shorten equally.
fn short_for(name: &str) -> String {
    for (word, letter) in [
        ("Paragraph ", "P"),
        ("Stanza ", "S"),
        ("Verse ", "V"),
        ("Chorus", "C"),
        ("Part ", "P"),
    ] {
        if let Some(rest) = name.strip_prefix(word) {
            return format!("{letter}{}", rest.trim_start());
        }
    }
    fit(name)
}

/// `name` when it fits [`MAX_SLICE_SHORT`], else its leading whole
/// words within the cap — an unbreakable first word is cut at the cap.
fn fit(name: &str) -> String {
    if name.chars().count() <= MAX_SLICE_SHORT {
        return name.to_owned();
    }
    let mut out = String::new();
    for word in name.split_whitespace() {
        let joined = out.chars().count() + usize::from(!out.is_empty()) + word.chars().count();
        if joined > MAX_SLICE_SHORT {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        name.chars().take(MAX_SLICE_SHORT).collect()
    } else {
        out
    }
}

/// The tree of one text, by category (the sidecar's directory name).
fn tree_for(category: &str, text: &[char]) -> Vec<Node> {
    let stanzas = paragraphs(text);
    match category {
        "songs" => named_leaves(text, &stanzas, &|i, chorus| match chorus {
            Some(0) => "Chorus".to_owned(),
            Some(g) => format!("Chorus {}", g + 1),
            None => format!("Verse {i}"),
        }),
        "poetry" => named_leaves(text, &stanzas, &|i, _| format!("Stanza {i}")),
        "books" => book_tree(text, &stanzas),
        "algorithms" => code_tree(text, &stanzas),
        _ => named_leaves(text, &stanzas, &|i, _| format!("Paragraph {i}")),
    }
}

/// Trimmed `(start, end)` char spans of the blank-line paragraphs,
/// mirroring `trial::paragraph_ranges` but trimmed on both edges.
fn paragraphs(text: &[char]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0_usize;
    while start < text.len() {
        let end = find_blank_break(text, start).unwrap_or(text.len());
        if let Some(span) = trim_span(text, start, end) {
            spans.push(span);
        }
        start = end + 2; // past the "\n\n"
    }
    spans
}

fn find_blank_break(text: &[char], from: usize) -> Option<usize> {
    (from..text.len().saturating_sub(1)).find(|&i| text[i] == '\n' && text[i + 1] == '\n')
}

/// `from..to` pulled in to its first and last non-whitespace char;
/// `None` when the span is all whitespace.
fn trim_span(text: &[char], from: usize, to: usize) -> Option<(usize, usize)> {
    let start = (from..to).find(|&i| !text[i].is_whitespace())?;
    let end = (start..to).rfind(|&i| !text[i].is_whitespace())? + 1;
    Some((start, end))
}

/// One leaf per paragraph; `name(ordinal, chorus)` supplies the label.
/// A stanza that repeats (whitespace- and case-insensitively) is given
/// its repeat group's index — songs name the groups `Chorus`, `Chorus 2`,
/// … in order of first appearance, so equal names always carry equal
/// text and two different refrains never share a name.
fn named_leaves(
    text: &[char],
    stanzas: &[(usize, usize)],
    name: &dyn Fn(usize, Option<usize>) -> String,
) -> Vec<Node> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for &(s, e) in stanzas {
        *counts.entry(normalize(&text[s..e])).or_insert(0) += 1;
    }
    let mut refrains: HashMap<String, usize> = HashMap::new();
    for &(s, e) in stanzas {
        let key = normalize(&text[s..e]);
        if counts.get(&key).is_some_and(|n| *n > 1) {
            let next = refrains.len();
            refrains.entry(key).or_insert(next);
        }
    }
    let mut ordinal = 0_usize;
    let mut used = HashSet::new();
    stanzas
        .iter()
        .map(|&(start, end)| {
            let key = normalize(&text[start..end]);
            let refrain = refrains.get(&key).copied();
            if refrain.is_none() {
                ordinal += 1;
            }
            let label = name(ordinal, refrain);
            Node::Leaf {
                // Every copy of one refrain group shares its name, so
                // choruses are never numbered apart per copy; generated
                // labels are unique by construction, banners are not.
                name: if refrain.is_some() {
                    label
                } else {
                    unique(&label, &mut used)
                },
                start,
                len: end - start,
            }
        })
        .collect()
}

/// Lowercased letters and digits, single-spaced — two stanzas that
/// differ only in punctuation are the same chorus.
fn normalize(chars: &[char]) -> String {
    chars
        .iter()
        .collect::<String>()
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Books: paragraphs become `Paragraph N`; one over
/// [`BOOK_PARAGRAPH_MAX`] becomes a node whose children are
/// sentence-aligned `Part k` (the owner ruling of the plan).
fn book_tree(text: &[char], stanzas: &[(usize, usize)]) -> Vec<Node> {
    let mut used = HashSet::new();
    stanzas
        .iter()
        .enumerate()
        .map(|(i, &(start, end))| {
            let label = unique(&format!("Paragraph {}", i + 1), &mut used);
            if end - start <= BOOK_PARAGRAPH_MAX {
                return Node::Leaf {
                    name: label,
                    start,
                    len: end - start,
                };
            }
            let kids = sentence_parts(text, start, end)
                .iter()
                .enumerate()
                .map(|(k, &(s, e))| Node::Leaf {
                    name: unique(&format!("Part {}", k + 1), &mut used),
                    start: s,
                    len: e - s,
                })
                .collect();
            Node::Branch {
                name: label,
                start,
                len: end - start,
                kids,
            }
        })
        .collect()
}

/// Split `from..to` into `ceil(len / BOOK_PART_TARGET)` contiguous
/// parts, each boundary the sentence end nearest its even share.
fn sentence_parts(text: &[char], from: usize, to: usize) -> Vec<(usize, usize)> {
    let ends = sentence_ends(text, from, to);
    let parts = (to - from).div_ceil(BOOK_PART_TARGET).max(2);
    let mut edges = vec![from];
    for share in 1..parts {
        let target = from + (to - from) * share / parts;
        let last = *edges.last().expect("edges grow");
        let best = ends
            .iter()
            .filter(|&&c| c > last + 80 && c + 80 < to)
            .min_by_key(|&&c| c.abs_diff(target));
        edges.push(best.copied().unwrap_or(target));
    }
    edges.push(to);
    edges
        .windows(2)
        .filter_map(|w| trim_span(text, w[0], w[1]))
        .collect()
}

/// Char offsets a sentence may end before: a `.!?…` (plus closers) seen
/// from the whitespace that follows it.
fn sentence_ends(text: &[char], from: usize, to: usize) -> Vec<usize> {
    (from + 1..to)
        .filter(|&i| text[i].is_whitespace())
        .filter(|&i| {
            let mut j = i;
            while j > from
                && matches!(
                    text[j - 1],
                    '.' | '!' | '?' | '…' | '"' | '\'' | '”' | '’' | ')'
                )
            {
                j -= 1;
            }
            j < i && matches!(text[j], '.' | '!' | '?' | '…')
        })
        .collect()
}

/// Code: paragraphs are the sections; the leading banner comment names
/// one, `Part N` covers the rest.
fn code_tree(text: &[char], stanzas: &[(usize, usize)]) -> Vec<Node> {
    let mut used = HashSet::new();
    stanzas
        .iter()
        .enumerate()
        .map(|(i, &(start, end))| {
            let candidate = banner(&text[start..end]).unwrap_or_else(|| format!("Part {}", i + 1));
            Node::Leaf {
                name: unique(&candidate, &mut used),
                start,
                len: end - start,
            }
        })
        .collect()
}

/// The first comment line of a chunk, tidied and clipped to a column
/// name: `/* Push a node… */`, `// free the list`, `# count words`,
/// `//! module docs`, a `"""docstring"""`. C preprocessor directives
/// (`#include`, no space after the hash) are not comments and name
/// nothing; neither is a `#!` shebang.
fn banner(chars: &[char]) -> Option<String> {
    let text: String = chars.iter().collect();
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("#!"))?;
    let core = line
        .strip_prefix("'''")
        .or_else(|| line.strip_prefix("\"\"\""))
        .or_else(|| line.strip_prefix("//"))
        .or_else(|| line.strip_prefix("/*"))
        .or_else(|| line.strip_prefix('*'))
        .or_else(|| line.strip_prefix("--"))
        .or_else(|| line.strip_prefix("# "))?
        .trim_start_matches(['/', '!'])
        .trim();
    let core = core
        .trim_end_matches("*/")
        .trim_end_matches("\"\"\"")
        .trim_end_matches("'''")
        .trim_start_matches('*')
        .trim();
    let mut name = String::new();
    for word in core.split_whitespace() {
        if !name.is_empty() && name.chars().count() + word.chars().count() + 1 > 48 {
            break;
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(word);
    }
    let name = name
        .trim_end_matches(['.', ',', ':', ';', '…', '*', '#', '-', '='])
        .trim_end()
        .to_owned();
    (!name.is_empty()).then_some(name)
}

/// Keep sibling names distinct: a repeated candidate gets ` (2)`, ` (3)`.
/// Song choruses deliberately share one name, so uniqueness only ever
/// touches generated labels.
fn unique(candidate: &str, used: &mut HashSet<String>) -> String {
    let mut name = candidate.to_owned();
    let mut n = 1;
    while !used.insert(name.clone()) {
        n += 1;
        name = format!("{candidate} ({n})");
    }
    name
}

/// The `"slices"` block: one JSON node per line, two-space indented —
/// the exact shape [`put_slices`] later finds and replaces.
fn slices_block(tree: &[Node]) -> String {
    let inner: Vec<String> = tree.iter().map(Node::to_json).collect();
    format!("  \"slices\": [\n    {}\n  ]", inner.join(",\n    "))
}

/// Replace (or append) the `"slices"` block of a sidecar, leaving every
/// other byte where it was.
fn put_slices(json: &str, block: &str) -> String {
    let stripped = strip_slices(json);
    let Some(brace) = stripped.rfind('}') else {
        return stripped;
    };
    let (head, tail) = stripped.split_at(brace);
    format!("{},\n{block}\n{}", head.trim_end(), tail)
}

/// The seeded block's exact key — `"slices": [` with the space — so
/// a node's inline child key (`"slices":[`) never confuses it.
const SLICES_KEY: &str = "\"slices\": [";

/// Cut a previously seeded block, its comma included. Only the exact
/// [`slices_block`] shape is stripped; foreign shapes are refused in
/// `seed_one` before this runs.
fn strip_slices(json: &str) -> String {
    let Some(key) = json.rfind(SLICES_KEY) else {
        return json.to_owned();
    };
    let Some(comma) = json[..key].rfind(',') else {
        return json.to_owned();
    };
    let end = json.rfind('}').unwrap_or(json.len());
    json[..comma].to_owned() + &json[end..]
}
