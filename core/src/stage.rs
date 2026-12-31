//! The Stage: what the person sees, as a tree of nodes.
//!
//! It changes only through patches ("add this row", "change that word", "take this away"),
//! and every patch reports how to undo itself. The face draws nodes; it never invents them.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub type Props = Map<String, Value>;

/// One small change to the Stage. This is also the wire format the face receives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Patch {
    /// Add a node under `parent` (or at the top level) at position `at` (or at the end).
    Put {
        id: String,
        kind: String,
        #[serde(default, skip_serializing_if = "Props::is_empty")]
        props: Props,
        #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<usize>,
    },
    /// Change some properties. A `null` value removes the property.
    Set { id: String, props: Props },
    /// Remove a node and everything inside it.
    Del { id: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: String,
    pub props: Props,
    pub parent: Option<String>,
    pub kids: Vec<String>,
}

/// A whole subtree, as a view describes it before it is on the Stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub id: String,
    pub kind: String,
    pub props: Props,
    pub kids: Vec<Tree>,
}

impl Tree {
    pub fn new(id: impl Into<String>, kind: &str) -> Tree {
        Tree { id: id.into(), kind: kind.into(), props: Props::new(), kids: Vec::new() }
    }
    pub fn prop(mut self, key: &str, value: impl Into<Value>) -> Tree {
        self.props.insert(key.into(), value.into());
        self
    }
    pub fn kid(mut self, kid: Tree) -> Tree {
        self.kids.push(kid);
        self
    }
    /// Everything it says, one block to a line with its id, for the model to read.
    pub fn words(&self) -> String {
        let said: Vec<&str> = ["lead", "title", "text", "meta"].iter().filter_map(|k| self.props.get(*k).and_then(Value::as_str)).filter(|s| !s.is_empty()).collect();
        let mut out = format!("[{}] {}", self.id, said.join(" · "));
        for kid in &self.kids {
            out += "\n";
            out += &kid.words();
        }
        out
    }
    pub fn kids(mut self, kids: impl IntoIterator<Item = Tree>) -> Tree {
        self.kids.extend(kids);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StageError {
    Exists(String),
    Missing(String),
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StageError::Exists(id) => write!(f, "there is already something called {id} on the Stage"),
            StageError::Missing(id) => write!(f, "nothing called {id} is on the Stage"),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Stage {
    nodes: HashMap<String, Node>,
    top: Vec<String>,
}

impl Stage {
    pub fn get(&self, id: &str) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Every piece of text on it, in no particular order.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.nodes.values().flat_map(|node| node.props.values()).filter_map(Value::as_str)
    }

    /// Every node id, parents before children, in the order they are drawn.
    pub fn ids(&self) -> Vec<&str> {
        fn walk<'a>(stage: &'a Stage, ids: &'a [String], out: &mut Vec<&'a str>) {
            for id in ids {
                out.push(id);
                walk(stage, &stage.nodes[id].kids, out);
            }
        }
        let mut out = Vec::with_capacity(self.nodes.len());
        walk(self, &self.top, &mut out);
        out
    }

    fn siblings(&mut self, parent: &Option<String>) -> &mut Vec<String> {
        match parent {
            Some(p) => &mut self.nodes.get_mut(p).expect("parent was checked").kids,
            None => &mut self.top,
        }
    }

    /// Applies one patch and returns the patches that undo it, in the order to apply them.
    /// A patch that cannot apply changes nothing.
    pub fn apply(&mut self, patch: &Patch) -> Result<Vec<Patch>, StageError> {
        match patch {
            Patch::Put { id, kind, props, parent, at } => {
                if self.nodes.contains_key(id) {
                    return Err(StageError::Exists(id.clone()));
                }
                if let Some(p) = parent {
                    if !self.nodes.contains_key(p) {
                        return Err(StageError::Missing(p.clone()));
                    }
                }
                let sibs = self.siblings(parent);
                let at = at.unwrap_or(sibs.len()).min(sibs.len());
                sibs.insert(at, id.clone());
                self.nodes.insert(id.clone(), Node { kind: kind.clone(), props: props.clone(), parent: parent.clone(), kids: Vec::new() });
                Ok(vec![Patch::Del { id: id.clone() }])
            }
            Patch::Set { id, props } => {
                let node = self.nodes.get_mut(id).ok_or_else(|| StageError::Missing(id.clone()))?;
                let mut old = Props::new();
                for (key, value) in props {
                    let was = if value.is_null() { node.props.remove(key) } else { node.props.insert(key.clone(), value.clone()) };
                    old.insert(key.clone(), was.unwrap_or(Value::Null));
                }
                Ok(vec![Patch::Set { id: id.clone(), props: old }])
            }
            Patch::Del { id } => {
                let node = self.nodes.get(id).ok_or_else(|| StageError::Missing(id.clone()))?;
                let parent = node.parent.clone();
                let sibs = self.siblings(&parent);
                let at = sibs.iter().position(|s| s == id).expect("a node is listed by its parent");
                sibs.remove(at);
                let mut undo = Vec::new();
                self.take(id, at, &mut undo);
                Ok(undo)
            }
        }
    }

    /// Removes a subtree, writing the puts that would rebuild it.
    fn take(&mut self, id: &str, at: usize, undo: &mut Vec<Patch>) {
        let node = self.nodes.remove(id).expect("a listed child exists");
        undo.push(Patch::Put { id: id.into(), kind: node.kind, props: node.props, parent: node.parent, at: Some(at) });
        for (i, kid) in node.kids.iter().enumerate() {
            self.take(kid, i, undo);
        }
    }

    /// The patches that put a whole tree on the Stage.
    fn puts(tree: &Tree, parent: Option<&str>, at: usize, out: &mut Vec<Patch>) {
        out.push(Patch::Put { id: tree.id.clone(), kind: tree.kind.clone(), props: tree.props.clone(), parent: parent.map(String::from), at: Some(at) });
        for (i, kid) in tree.kids.iter().enumerate() {
            Self::puts(kid, Some(&tree.id), i, out);
        }
    }

    /// The smallest set of patches that makes the Stage show `want` (a top-level object),
    /// leaving everything that has not changed alone. This is how a view follows its data.
    pub fn diff(&self, want: &Tree) -> Vec<Patch> {
        let mut out = Vec::new();
        self.diff_node(want, None, self.top.len(), &mut out);
        out
    }

    fn diff_node(&self, want: &Tree, parent: Option<&str>, at: usize, out: &mut Vec<Patch>) {
        let Some(have) = self.nodes.get(&want.id) else {
            return Self::puts(want, parent, at, out);
        };
        if have.kind != want.kind || have.parent.as_deref() != parent {
            out.push(Patch::Del { id: want.id.clone() });
            return Self::puts(want, parent, at, out);
        }

        let mut changed = Props::new();
        for (key, value) in &want.props {
            if have.props.get(key) != Some(value) {
                changed.insert(key.clone(), value.clone());
            }
        }
        for key in have.props.keys().filter(|k| !want.props.contains_key(*k)) {
            changed.insert(key.clone(), Value::Null);
        }
        if !changed.is_empty() {
            out.push(Patch::Set { id: want.id.clone(), props: changed });
        }

        // Children: drop the ones that are gone, then walk the wanted order.
        let mut now: Vec<&str> = Vec::new();
        for kid in &have.kids {
            if want.kids.iter().any(|w| &w.id == kid) {
                now.push(kid);
            } else {
                out.push(Patch::Del { id: kid.clone() });
            }
        }
        for (i, kid) in want.kids.iter().enumerate() {
            if now.get(i).copied() == Some(kid.id.as_str()) {
                self.diff_node(kid, Some(&want.id), i, out);
            } else {
                if let Some(old) = now.iter().position(|n| *n == kid.id) {
                    now.remove(old); // it moved: take it out and put it back in its new place
                    out.push(Patch::Del { id: kid.id.clone() });
                }
                Self::puts(kid, Some(&want.id), i, out);
                now.insert(i, &kid.id);
            }
        }
    }

    /// The patches that rebuild the whole Stage from nothing, for a face that joins late.
    pub fn rebuild(&self) -> Vec<Patch> {
        fn walk(stage: &Stage, ids: &[String], out: &mut Vec<Patch>) {
            for (i, id) in ids.iter().enumerate() {
                let n = &stage.nodes[id];
                out.push(Patch::Put { id: id.clone(), kind: n.kind.clone(), props: n.props.clone(), parent: n.parent.clone(), at: Some(i) });
                walk(stage, &n.kids, out);
            }
        }
        let mut out = Vec::new();
        walk(self, &self.top, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, title: &str) -> Tree {
        Tree::new(id, "row").prop("title", title)
    }

    fn show(stage: &mut Stage, tree: &Tree) -> Vec<Patch> {
        let patches = stage.diff(tree);
        for p in &patches {
            stage.apply(p).unwrap();
        }
        patches
    }

    #[test]
    fn every_patch_can_be_undone_exactly() {
        let mut stage = Stage::default();
        show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup")).kid(row("b", "Dentist").kid(row("b1", "note"))));
        let before = stage.clone();

        for patch in [
            Patch::Del { id: "b".into() },
            Patch::Set { id: "a".into(), props: json!({"title": "Stand-up", "done": true}).as_object().unwrap().clone() },
            Patch::Put { id: "c".into(), kind: "row".into(), props: Props::new(), parent: Some("day".into()), at: Some(0) },
        ] {
            let undo = stage.apply(&patch).unwrap();
            assert_ne!(stage, before, "{patch:?} should change the Stage");
            for u in &undo {
                stage.apply(u).unwrap();
            }
            assert_eq!(stage, before, "undoing {patch:?} should restore the Stage exactly");
        }
    }

    #[test]
    fn a_patch_that_cannot_apply_changes_nothing() {
        let mut stage = Stage::default();
        show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup")));
        let before = stage.clone();
        assert!(stage.apply(&Patch::Del { id: "nope".into() }).is_err());
        assert!(stage.apply(&Patch::Put { id: "a".into(), kind: "row".into(), props: Props::new(), parent: None, at: None }).is_err());
        assert!(stage.apply(&Patch::Put { id: "z".into(), kind: "row".into(), props: Props::new(), parent: Some("nope".into()), at: None }).is_err());
        assert_eq!(stage, before);
    }

    #[test]
    fn a_view_change_becomes_the_fewest_patches() {
        let mut stage = Stage::default();
        show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup")).kid(row("b", "Dentist")).kid(row("c", "Dinner")));

        // one row leaves, one word changes: two patches, nothing else is touched
        let patches = show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup")).kid(row("c", "Dinner with Sam")));
        assert_eq!(patches.len(), 2);
        assert!(matches!(&patches[0], Patch::Del { id } if id == "b"));
        assert!(matches!(&patches[1], Patch::Set { id, .. } if id == "c"));

        // nothing changed: no patches at all
        assert!(show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup")).kid(row("c", "Dinner with Sam"))).is_empty());

        // reorder and insert still lands on the wanted order
        show(&mut stage, &Tree::new("day", "object").kid(row("c", "Dinner with Sam")).kid(row("d", "New")).kid(row("a", "Standup")));
        assert_eq!(stage.get("day").unwrap().kids, ["c", "d", "a"]);
    }

    #[test]
    fn rebuild_reproduces_the_stage() {
        let mut stage = Stage::default();
        show(&mut stage, &Tree::new("day", "object").kid(row("a", "Standup").kid(row("a1", "x"))).kid(row("b", "Dentist")));
        let mut copy = Stage::default();
        for p in stage.rebuild() {
            copy.apply(&p).unwrap();
        }
        assert_eq!(copy, stage);
    }
}
