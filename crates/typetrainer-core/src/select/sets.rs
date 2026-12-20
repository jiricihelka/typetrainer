//! Named text sets (plan `improved-config`): user-created **subsets of
//! the corpus** the recommender may draw from. A set is a list of node
//! paths — `category`, `category/language`, or a full text id — and a
//! text belongs to the set when one of those paths covers its id, so a
//! whole directory is one stored path and texts the user adds under it
//! later join the set on their own.
//!
//! The implicit `default` set is *never stored*: active by default and
//! meaning "no gating at all" — today's behaviour. It cannot be created,
//! renamed or deleted; its name is reserved.

use serde::{Deserialize, Serialize};

/// Whether the node path `node` covers the path `under`: equal to it, or
/// an ancestor directory of it (`"songs"` covers `"songs/en/carol"`).
#[must_use]
pub(crate) fn covers(node: &str, under: &str) -> bool {
    under == node || under.starts_with(&format!("{node}/"))
}

/// One named set of texts, stored as the node paths that belong to it.
///
/// ```
/// # use typetrainer_core::select::sets::TextSet;
/// let mut set = TextSet {
///     name: "winter".into(),
///     nodes: vec![],
/// };
/// set.add("songs/en");
/// assert!(set.contains("songs/en/carol"), "a whole directory is one path");
/// assert!(!set.contains("books/en/dune"));
/// set.add("songs/en/carol");
/// assert_eq!(set.nodes, ["songs/en"], "a path under a stored one adds nothing");
/// set.add("songs");
/// assert_eq!(set.nodes, ["songs"], "a parent swallows the children it covers");
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSet {
    /// The user's name for it; unique among the sets, never `default`.
    pub name: String,
    /// The node paths that belong to it, in no particular order —
    /// [`TextSet::add`] and [`TextSet::remove`] keep them minimal.
    pub nodes: Vec<String>,
}

impl TextSet {
    /// Whether the text `id` is a member: some stored path covers it.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.nodes.iter().any(|n| covers(n, id))
    }

    /// Whether the node path itself is wholly inside the set — its every
    /// text is a member (an empty set covers nothing).
    #[must_use]
    pub fn covers(&self, node: &str) -> bool {
        !self.nodes.is_empty() && self.nodes.iter().any(|n| covers(n, node))
    }

    /// Put the whole subtree under `node` in: the path is added and any
    /// path it makes redundant (itself or a descendant) is dropped.
    pub fn add(&mut self, node: &str) {
        self.nodes.retain(|n| !covers(node, n));
        if !self.nodes.iter().any(|n| covers(n, node)) {
            self.nodes.push(node.to_owned());
        }
    }

    /// Take the whole subtree under `node` out. A stored *ancestor* of
    /// `node` covered more than the cut asks for, so it is replaced by
    /// the branches beside the cut — `children_of` enumerates a
    /// directory's child names (the caller knows the corpus; the set
    /// alone cannot re-enumerate one), walked level by level from each
    /// dropped ancestor down to `node`. With nothing to enumerate the
    /// ancestor's unlisted siblings are unrecoverable and simply go.
    ///
    /// ```
    /// # use typetrainer_core::select::sets::TextSet;
    /// let mut set = TextSet {
    ///     name: "winter".into(),
    ///     nodes: vec!["songs".into()],
    /// };
    /// set.remove("songs/en", |dir| match dir {
    ///     "songs" => vec!["en".into(), "de".into()],
    ///     _ => vec![],
    /// });
    /// assert!(set.contains("songs/de/x"), "the cut took only `en`");
    /// assert!(!set.contains("songs/en/y"));
    /// ```
    pub fn remove(&mut self, node: &str, mut children_of: impl FnMut(&str) -> Vec<String>) {
        let ancestors: Vec<String> = self
            .nodes
            .iter()
            .filter(|p| p.as_str() != node && covers(p, node))
            .cloned()
            .collect();
        self.nodes
            .retain(|p| p.as_str() != node && !covers(p, node));
        for anc in ancestors {
            // Walk from the ancestor down to `node`, putting every
            // branch beside the cut back in: the cut removes `node`'s
            // subtree, not the whole ancestor.
            let rest = node.strip_prefix(&format!("{anc}/")).unwrap_or("");
            let mut path = anc;
            for seg in rest.split('/') {
                for child in children_of(&path) {
                    if child != seg {
                        self.add(&format!("{path}/{child}"));
                    }
                }
                path = format!("{path}/{seg}");
            }
        }
    }

    /// `space` on a tree part: whole-part select or deselect. `true`
    /// when the subtree ended up *in* the set; see [`TextSet::remove`]
    /// for `children_of`.
    pub fn toggle(&mut self, node: &str, children_of: impl FnMut(&str) -> Vec<String>) -> bool {
        if self.covers(node) {
            self.remove(node, children_of);
            false
        } else {
            self.add(node);
            true
        }
    }
}

/// Every set the user made and which one gates the pool. An empty `sets`
/// with `active` at `default` is the whole file's "no sets yet".
///
/// ```
/// # use typetrainer_core::select::sets::TextSets;
/// let mut sets = TextSets::default();
/// assert!(sets.is_default(), "a fresh store gates nothing");
/// assert!(!sets.add_set("default"), "the name is reserved");
/// assert!(sets.add_set("winter"));
/// assert!(!sets.add_set("winter"), "names are unique");
/// sets.active = "winter".into();
/// assert!(!sets.contains("books/en/dune"), "an empty set offers nothing");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSets {
    /// The user's sets, in creation order. `default` is never one of
    /// them — the reserved name means the empty list.
    pub sets: Vec<TextSet>,
    /// The set that gates the pool right now; `default` = no gating.
    pub active: String,
}

/// The hand-written default: a fresh store is empty and rests on
/// `default`. Deriving would give an empty `active` instead.
impl Default for TextSets {
    fn default() -> Self {
        Self {
            sets: Vec::new(),
            active: Self::DEFAULT.to_owned(),
        }
    }
}

impl TextSets {
    /// The reserved name of the implicit set that gates nothing.
    pub const DEFAULT: &'static str = "default";

    /// Whether the store rests on the implicit, ungated set.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.active == Self::DEFAULT
    }

    /// The set that gates the pool; `None` on `default` (nothing gates).
    #[must_use]
    pub fn active_set(&self) -> Option<&TextSet> {
        if self.is_default() {
            None
        } else {
            self.find(&self.active)
        }
    }

    /// Whether the text `id` may be offered *by the sets*: an active
    /// set admits its members, `default` admits everything.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.active_set().is_none_or(|set| set.contains(id))
    }

    /// The gate as a node list: the active set's stored paths, empty
    /// while `default` opens the pool — what a
    /// [`Filter`](crate::select::Filter)'s `set_nodes` mirrors so every
    /// enumeration of candidates honors the gate at once.
    #[must_use]
    pub fn active_nodes(&self) -> Vec<String> {
        self.active_set().map_or_else(Vec::new, |s| s.nodes.clone())
    }

    /// Look a set up by name (`default` has no entry to find).
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&TextSet> {
        self.sets.iter().find(|s| s.name == name)
    }

    /// Look a set up by name, for editing.
    pub fn find_mut(&mut self, name: &str) -> Option<&mut TextSet> {
        self.sets.iter_mut().find(|s| s.name == name)
    }

    /// Whether `name` could head a new set or rename one to it: neither
    /// blank, nor the reserved `default`, nor another set's name. `old`
    /// is the name being replaced, which may of course keep its own.
    #[must_use]
    pub fn takes(&self, name: &str, old: Option<&str>) -> bool {
        let name = name.trim();
        !name.is_empty()
            && name != Self::DEFAULT
            && self
                .sets
                .iter()
                .all(|s| Some(s.name.as_str()) == old || s.name != name)
    }

    /// Create an empty set. `false` when the name is refused
    /// ([`TextSets::takes`]).
    pub fn add_set(&mut self, name: &str) -> bool {
        if !self.takes(name, None) {
            return false;
        }
        self.sets.push(TextSet {
            name: name.trim().to_owned(),
            nodes: Vec::new(),
        });
        true
    }

    /// Rename a set; the store follows when the active one moves.
    /// `false` for `default`, for a missing set and for a refused name.
    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        if old == Self::DEFAULT || !self.takes(new, Some(old)) {
            return false;
        }
        let Some(set) = self.find_mut(old) else {
            return false;
        };
        new.trim().clone_into(&mut set.name);
        if self.active == old {
            new.trim().clone_into(&mut self.active);
        }
        true
    }

    /// Delete a set. `false` for `default` and for a missing set; the
    /// pool releases the gate when the *active* set is deleted.
    pub fn remove_set(&mut self, name: &str) -> bool {
        if name == Self::DEFAULT {
            return false;
        }
        let before = self.sets.len();
        self.sets.retain(|s| s.name != name);
        if self.sets.len() == before {
            return false;
        }
        if self.active == name {
            Self::DEFAULT.clone_into(&mut self.active);
        }
        true
    }

    /// Whether the store is as untouched as a fresh one: nothing to
    /// write, so the file keeps its minimal v2 shape.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.is_default()
    }

    /// Drop what a file should never have held: nameless and duplicate
    /// entries, and an `active` naming a set that is not there. Used by
    /// the tolerant reader.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let mut seen: Vec<String> = Vec::new();
        self.sets.retain(|s| {
            let keep = !s.name.is_empty() && s.name != Self::DEFAULT && !seen.contains(&s.name);
            if keep {
                seen.push(s.name.clone());
            }
            keep
        });
        if !self.is_default() && self.find(&self.active).is_none() {
            Self::DEFAULT.clone_into(&mut self.active);
        }
        self
    }
}

#[cfg(test)]
mod tests;
