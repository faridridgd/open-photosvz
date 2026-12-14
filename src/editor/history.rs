//! Undo/redo over tiny [`EditState`] descriptions (no pixel copies).

use super::EditState;

const MAX_STEPS: usize = 500;

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<EditState>,
    redo: Vec<EditState>,
    current: EditState,
}

impl History {
    pub fn new(initial: EditState) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            current: initial,
        }
    }

    pub fn current(&self) -> &EditState {
        &self.current
    }

    /// Records `new` as the latest state (no-op when unchanged).
    pub fn commit(&mut self, new: EditState) {
        if new == self.current {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.current, new));
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> Option<&EditState> {
        let prev = self.undo.pop()?;
        self.redo.push(std::mem::replace(&mut self.current, prev));
        Some(&self.current)
    }

    pub fn redo(&mut self) -> Option<&EditState> {
        let next = self.redo.pop()?;
        self.undo.push(std::mem::replace(&mut self.current, next));
        Some(&self.current)
    }

    /// Resets everything to the original image (itself undoable).
    pub fn reset_all(&mut self) {
        self.commit(EditState::default());
    }

    pub fn steps(&self) -> usize {
        self.undo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::adjust::Adjustments;

    fn st(b: f32) -> EditState {
        EditState {
            adjustments: Adjustments {
                brightness: b,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn undo_redo_cycle() {
        let mut h = History::new(EditState::default());
        h.commit(st(10.0));
        h.commit(st(20.0));
        assert_eq!(h.current().adjustments.brightness, 20.0);
        assert_eq!(h.undo().unwrap().adjustments.brightness, 10.0);
        assert_eq!(h.undo().unwrap().adjustments.brightness, 0.0);
        assert!(h.undo().is_none());
        assert_eq!(h.redo().unwrap().adjustments.brightness, 10.0);
        h.commit(st(99.0));
        assert!(!h.can_redo(), "new edit clears redo");
    }

    #[test]
    fn identical_commit_is_ignored_and_reset_is_undoable() {
        let mut h = History::new(EditState::default());
        h.commit(EditState::default());
        assert_eq!(h.steps(), 0);
        h.commit(st(5.0));
        h.reset_all();
        assert!(h.current().is_identity());
        assert_eq!(h.undo().unwrap().adjustments.brightness, 5.0);
    }

    #[test]
    fn history_is_bounded() {
        let mut h = History::new(EditState::default());
        for i in 1..2000 {
            h.commit(st(i as f32 % 100.0 + 0.5 + i as f32 * 1e-3));
        }
        assert!(h.steps() <= MAX_STEPS);
    }
}
