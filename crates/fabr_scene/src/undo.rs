//! Snapshot undo/redo for scene edits. A scene is small enough that a transaction is a snapshot.

use crate::document::Scene;

const DEFAULT_LIMIT: usize = 128;

pub struct UndoStack {
    undo: Vec<Scene>,
    redo: Vec<Scene>,
    limit: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(DEFAULT_LIMIT)
    }
}

impl UndoStack {
    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Records the state before an edit of `current`; clears the redo branch.
    pub fn push(&mut self, before: Scene, current: &Scene) {
        if &before == current {
            return;
        }
        self.undo.push(before);
        self.redo.clear();
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
    }

    pub fn undo(&mut self, current: &mut Scene) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let now = std::mem::replace(current, previous);
        self.redo.push(now);
        true
    }

    pub fn redo(&mut self, current: &mut Scene) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let now = std::mem::replace(current, next);
        self.undo.push(now);
        true
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}
