//! This module contains a "brute-force" implementation of undo and redo.
//! It stores the entire editor state at each action.
//!
//! This approach works for basic undo/redo needs, but its not the most efficient.
//! In the long run, this should be replaced with an action-based mechanism.
use crate::{EditorState, Index2, Lines};

#[derive(Debug, Clone)]
pub(crate) struct Stack {
    inner: Vec<UndoState>,
    max_size: usize,
}

impl Stack {
    pub(crate) fn new() -> Self {
        Self {
            inner: Vec::new(),
            max_size: 100,
        }
    }

    pub(crate) fn pop(&mut self) -> Option<UndoState> {
        self.inner.pop()
    }

    /// Returns the text of the latest step, if any.
    pub(crate) fn last_lines(&self) -> Option<&Lines> {
        self.inner.last().map(|step| &step.lines)
    }

    pub(crate) fn push(&mut self, value: UndoState) {
        self.inner.push(value);
        if self.len() > self.max_size {
            self.remove(0);
        }
    }

    /// Drops every stored step.
    pub(crate) fn clear(&mut self) {
        self.inner.clear();
    }

    fn len(&mut self) -> usize {
        self.inner.len()
    }

    fn remove(&mut self, index: usize) {
        self.inner.remove(index);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct UndoState {
    lines: Lines,
    cursor: Index2,
}

impl EditorState {
    /// Records the current text and cursor as an undo step.
    ///
    /// Call this before changing `lines` directly, so that the change is
    /// undone and redone in one step. Edits made through the editor's own
    /// actions record their steps themselves.
    ///
    /// A new undo step starts a new branch of history, so the redo steps
    /// left by earlier undos are dropped, as in vim. `undo` and `redo` push
    /// onto the opposite stack themselves and must not call this.
    ///
    /// Unlike the steps the editor's actions record, which raise the
    /// [`revision`](EditorState::revision) only when they change the text, a
    /// step recorded here always raises it, so a change made to `lines` after
    /// it is seen as a change of the buffer.
    ///
    /// Each call copies the whole buffer, so its cost grows with the text.
    /// Only the latest 100 steps are kept; older ones are dropped.
    ///
    /// # Example
    ///
    /// ```
    /// use edtui::{EditorState, Lines};
    ///
    /// let mut state = EditorState::new(Lines::from("a\nb\nc"));
    /// state.capture();
    /// state.lines = Lines::from("a\nX");
    /// state.undo();
    /// assert_eq!(state.lines, Lines::from("a\nb\nc"));
    /// ```
    pub fn capture(&mut self) {
        self.record_undo_step();
        self.mark_changed();
    }

    /// Records the current text and cursor as an undo step without raising
    /// the revision; the editor's own actions raise it when they change the
    /// text.
    pub(crate) fn record_undo_step(&mut self) {
        self.redo.clear();
        let editor_state = UndoState {
            lines: self.lines.clone(),
            cursor: self.cursor,
        };
        self.undo.push(editor_state);
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            let cursor = std::mem::replace(&mut self.cursor, prev.cursor);
            let lines = self.replace_lines(prev.lines);
            self.redo.push(UndoState { lines, cursor });
        }
    }

    pub fn redo(&mut self) {
        if let Some(prev) = self.redo.pop() {
            let cursor = std::mem::replace(&mut self.cursor, prev.cursor);
            let lines = self.replace_lines(prev.lines);
            self.undo.push(UndoState { lines, cursor });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::{Execute, RemoveChar};
    use crate::events::KeyInput;
    use crate::{EditorEventHandler, EditorState, Index2, Lines};
    use crossterm::event::KeyCode;

    fn state(text: &str) -> EditorState {
        EditorState::new(Lines::from(text))
    }

    fn remove_at(state: &mut EditorState, col: usize) {
        state.cursor = Index2::new(0, col);
        RemoveChar(1).execute(state);
    }

    fn key(handler: &mut EditorEventHandler, state: &mut EditorState, code: KeyCode) {
        handler.on_key_event(KeyInput::new(code), state);
    }

    #[test]
    fn ac1_redo_after_new_edit_changes_nothing() {
        let mut s = state("abcd");
        remove_at(&mut s, 0);
        s.undo();
        remove_at(&mut s, 2);
        let (lines, cursor) = (s.lines.clone(), s.cursor);
        s.redo();
        assert_eq!(s.lines, lines);
        assert_eq!(s.cursor, cursor);
    }

    #[test]
    fn ac2_new_edit_survives_redo() {
        let mut s = state("abcd");
        remove_at(&mut s, 0);
        s.undo();
        remove_at(&mut s, 2);
        assert_eq!(s.lines, Lines::from("abd"));
        s.redo();
        assert_eq!(s.lines, Lines::from("abd"));
    }

    #[test]
    fn ac3_all_pending_redo_steps_are_cleared() {
        let mut s = state("abcdef");
        for _ in 0..3 {
            remove_at(&mut s, 0);
        }
        for _ in 0..3 {
            s.undo();
        }
        assert_eq!(s.lines, Lines::from("abcdef"));
        remove_at(&mut s, 3);
        let (lines, cursor) = (s.lines.clone(), s.cursor);
        assert_eq!(lines, Lines::from("abcef"));
        for _ in 0..5 {
            s.redo();
            assert_eq!(s.lines, lines);
            assert_eq!(s.cursor, cursor);
        }
    }

    #[test]
    fn ac4_undo_then_redo_restores_the_undone_state() {
        let mut s = state("abcd");
        remove_at(&mut s, 0);
        let (edited, cursor) = (s.lines.clone(), s.cursor);
        s.undo();
        assert_eq!(s.lines, Lines::from("abcd"));
        s.redo();
        assert_eq!(s.lines, edited);
        assert_eq!(s.cursor, cursor);
    }

    #[test]
    fn ac4_several_undos_then_as_many_redos_return_to_start() {
        let mut s = state("abcdef");
        for _ in 0..3 {
            remove_at(&mut s, 0);
        }
        let end = s.lines.clone();
        for _ in 0..3 {
            s.undo();
        }
        assert_eq!(s.lines, Lines::from("abcdef"));
        for _ in 0..3 {
            s.redo();
        }
        assert_eq!(s.lines, end);
        assert_eq!(s.lines, Lines::from("def"));
    }

    #[test]
    fn ac5_undo_history_survives_the_clearing() {
        let mut s = state("abcd");
        remove_at(&mut s, 0);
        s.undo();
        remove_at(&mut s, 2);
        assert_eq!(s.lines, Lines::from("abd"));
        s.undo();
        assert_eq!(s.lines, Lines::from("abcd"));
    }

    #[test]
    fn ac6_vim_x_then_undo_then_x_clears_redo() {
        let mut handler = EditorEventHandler::vim_mode();
        let mut s = state("one");
        key(&mut handler, &mut s, KeyCode::Char('x'));
        assert_eq!(s.lines, Lines::from("ne"));
        key(&mut handler, &mut s, KeyCode::Char('u'));
        assert_eq!(s.lines, Lines::from("one"));
        key(&mut handler, &mut s, KeyCode::Char('l'));
        key(&mut handler, &mut s, KeyCode::Char('l'));
        key(&mut handler, &mut s, KeyCode::Char('x'));
        assert_eq!(s.lines, Lines::from("on"));
        s.redo();
        assert_eq!(s.lines, Lines::from("on"));
    }

    #[test]
    fn ac6_vim_insert_session_after_undo_clears_redo() {
        let mut handler = EditorEventHandler::vim_mode();
        let mut s = state("one");
        key(&mut handler, &mut s, KeyCode::Char('x'));
        s.undo();
        assert_eq!(s.lines, Lines::from("one"));
        handler.on_key_event(KeyInput::shift('A'), &mut s);
        key(&mut handler, &mut s, KeyCode::Char('Z'));
        key(&mut handler, &mut s, KeyCode::Esc);
        assert_eq!(s.lines, Lines::from("oneZ"));
        s.redo();
        assert_eq!(s.lines, Lines::from("oneZ"));
        key(&mut handler, &mut s, KeyCode::Char('u'));
        assert_eq!(s.lines, Lines::from("one"));
    }
}
