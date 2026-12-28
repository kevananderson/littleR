//! The changes made to requirements, projects and the config, so they can be
//! undone and redone.
//!
//! All changes are kept in one list, oldest first. Each change belongs to a
//! scope, such as the page it was made on, and is undone and redone only
//! within that scope.
use std::collections::{BTreeMap, VecDeque};

use crate::config::Config;
use crate::project::{PIndex, Project};
use crate::requirement::{RIndex, Requirement, Requirements};

/// How many changes are kept. The oldest is forgotten when there are more.
pub(crate) const DEPTH: usize = 10_000;

/// A requirement or a project, with its index, or the config, as it was at
/// one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Requirement(RIndex, Requirement),
    Project(PIndex, Project),
    /// The config, with the requirements and projects a change to it
    /// changed too, such as those of a type that was renamed or the names a
    /// formatting rule changed.
    Config(Box<Config>, Requirements, ChangedProjects),
}

/// The projects a change to the config changed, by index.
pub type ChangedProjects = BTreeMap<PIndex, Project>;

/// One change to a requirement or a project: what it was before and after
/// the change. Both have the same index.
#[derive(Debug)]
pub(crate) struct Change {
    pub scope: String,
    pub before: Item,
    pub after: Item,
    pub undone: bool,
}

#[derive(Debug)]
pub(crate) struct History {
    changes: VecDeque<Change>,
    depth: usize,
}

impl History {
    pub fn new(depth: usize) -> Self {
        Self {
            changes: VecDeque::new(),
            depth,
        }
    }

    /// Keep a new change. It ends the redo of its scope.
    pub fn record(&mut self, scope: String, before: Item, after: Item) {
        self.changes.retain(|c| !(c.undone && c.scope == scope));
        if self.changes.len() >= self.depth {
            self.changes.pop_front();
        }
        self.changes.push_back(Change {
            scope,
            before,
            after,
            undone: false,
        });
    }

    /// The change to undo in a scope: its latest change not undone.
    pub fn next_undo(&mut self, scope: &str) -> Option<&mut Change> {
        (self.changes.iter_mut().rev()).find(|c| c.scope == scope && !c.undone)
    }

    /// The change to redo in a scope: the one undone last. A new change
    /// removes the undone ones, so they all come after the others, and the
    /// one undone last is the first of them.
    pub fn next_redo(&mut self, scope: &str) -> Option<&mut Change> {
        self.changes
            .iter_mut()
            .find(|c| c.scope == scope && c.undone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(title: &str) -> Item {
        let mut requirement = Requirement::default();
        requirement.set_field("title", title.into());
        Item::Requirement(RIndex::new(1).unwrap(), requirement)
    }

    fn title(item: &Item) -> String {
        match item {
            Item::Requirement(_, requirement) => requirement.title().to_string(),
            _ => unreachable!("only requirements are recorded here"),
        }
    }

    fn record(history: &mut History, scope: &str, from: &str, to: &str) {
        history.record(scope.into(), titled(from), titled(to));
    }

    fn undo(history: &mut History, scope: &str) -> Option<String> {
        let change = history.next_undo(scope)?;
        change.undone = true;
        Some(title(&change.before))
    }

    fn redo(history: &mut History, scope: &str) -> Option<String> {
        let change = history.next_redo(scope)?;
        change.undone = false;
        Some(title(&change.after))
    }

    #[test]
    fn undo_and_redo_stay_in_their_scope() {
        let mut history = History::new(DEPTH);
        record(&mut history, "a", "0", "1");
        record(&mut history, "b", "x", "y");
        record(&mut history, "a", "1", "2");
        assert_eq!(undo(&mut history, "a").as_deref(), Some("1"));
        assert_eq!(undo(&mut history, "a").as_deref(), Some("0"));
        assert_eq!(undo(&mut history, "a"), None);
        assert_eq!(redo(&mut history, "a").as_deref(), Some("1"));
        assert_eq!(redo(&mut history, "a").as_deref(), Some("2"));
        assert_eq!(redo(&mut history, "a"), None);
        assert_eq!(undo(&mut history, "b").as_deref(), Some("x"));
        assert_eq!(undo(&mut history, "c"), None);
    }

    #[test]
    fn a_new_change_ends_the_redo_of_its_scope_only() {
        let mut history = History::new(DEPTH);
        record(&mut history, "a", "0", "1");
        record(&mut history, "b", "x", "y");
        undo(&mut history, "a");
        undo(&mut history, "b");
        record(&mut history, "a", "0", "3");
        assert_eq!(redo(&mut history, "a"), None);
        assert_eq!(redo(&mut history, "b").as_deref(), Some("y"));
        assert_eq!(undo(&mut history, "a").as_deref(), Some("0"));
    }

    #[test]
    fn the_oldest_change_is_forgotten() {
        let mut history = History::new(2);
        record(&mut history, "a", "0", "1");
        record(&mut history, "a", "1", "2");
        record(&mut history, "a", "2", "3");
        assert_eq!(undo(&mut history, "a").as_deref(), Some("2"));
        assert_eq!(undo(&mut history, "a").as_deref(), Some("1"));
        assert_eq!(undo(&mut history, "a"), None);
    }
}
