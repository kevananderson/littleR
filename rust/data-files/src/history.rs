//! The changes made to the requirements, so they can be undone and redone.
//!
//! All changes are kept in one list, oldest first. Each change belongs to a
//! scope, such as the page it was made on, and is undone and redone only
//! within that scope.
use std::collections::VecDeque;

use crate::requirement::{RIndex, Requirement};

/// How many changes are kept. The oldest is forgotten when there are more.
pub(crate) const DEPTH: usize = 10_000;

/// One change to a requirement: the requirement's text and labels before and
/// after the change.
#[derive(Debug)]
pub(crate) struct Change {
    pub scope: String,
    pub r: RIndex,
    pub before: Requirement,
    pub after: Requirement,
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
    pub fn record(&mut self, scope: String, r: RIndex, before: Requirement, after: Requirement) {
        self.changes.retain(|c| !(c.undone && c.scope == scope));
        if self.changes.len() >= self.depth {
            self.changes.pop_front();
        }
        self.changes.push_back(Change {
            scope,
            r,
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
        self.changes.iter_mut().find(|c| c.scope == scope && c.undone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(title: &str) -> Requirement {
        Requirement {
            title: title.into(),
            ..Requirement::default()
        }
    }

    fn record(history: &mut History, scope: &str, from: &str, to: &str) {
        let r = RIndex::new(1).unwrap();
        history.record(scope.into(), r, titled(from), titled(to));
    }

    fn undo(history: &mut History, scope: &str) -> Option<String> {
        let change = history.next_undo(scope)?;
        change.undone = true;
        Some(change.before.title.clone())
    }

    fn redo(history: &mut History, scope: &str) -> Option<String> {
        let change = history.next_redo(scope)?;
        change.undone = false;
        Some(change.after.title.clone())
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
