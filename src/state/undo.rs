//! This module contains a "brute-force" implementation of undo and redo.
//! It stores the entire editor state at each action.
//!
//! This approach works for basic undo/redo needs, but its not the most efficient.
//! In the long run, this should be replaced with an action-based mechanism.
use crate::{EditorState, Index2, Lines};

/// The number of undo steps kept unless another limit is set.
const DEFAULT_MAX_STEPS: usize = 100;

#[derive(Debug, Clone)]
pub(crate) struct Stack {
    inner: Vec<UndoState>,
    max_steps: usize,
    max_bytes: Option<usize>,
    /// The total size of the stored copies, as [`UndoState::bytes`] counts it.
    bytes: usize,
}

impl Stack {
    pub(crate) fn new() -> Self {
        Self {
            inner: Vec::new(),
            max_steps: DEFAULT_MAX_STEPS,
            max_bytes: None,
            bytes: 0,
        }
    }

    /// A stack that never drops steps: the redo history holds only steps
    /// undone from the limited undo history, so it stays within those limits
    /// by itself, and dropping its oldest step would lose the newest text.
    pub(crate) fn unlimited() -> Self {
        Self {
            max_steps: usize::MAX,
            ..Self::new()
        }
    }

    pub(crate) fn pop(&mut self) -> Option<UndoState> {
        let step = self.inner.pop()?;
        self.bytes -= step.bytes();
        Some(step)
    }

    /// Returns the text of the latest step, if any.
    pub(crate) fn last_lines(&self) -> Option<&Lines> {
        self.inner.last().map(|step| &step.lines)
    }

    /// Stores `value` as the newest step, then drops the oldest steps until
    /// both limits hold again; the newest step is always kept.
    pub(crate) fn push(&mut self, value: UndoState) {
        self.bytes += value.bytes();
        self.inner.push(value);
        self.enforce_limits();
    }

    /// Sets the limits, dropping the oldest stored steps that no longer fit.
    fn set_limits(&mut self, max_steps: usize, max_bytes: Option<usize>) {
        self.max_steps = max_steps;
        self.max_bytes = max_bytes;
        self.enforce_limits();
    }

    /// Drops the oldest steps until both limits hold; the newest step is
    /// always kept.
    fn enforce_limits(&mut self) {
        let excess = self.excess_steps();
        self.bytes -= self.inner.drain(..excess).map(|s| s.bytes()).sum::<usize>();
    }

    /// How many of the oldest steps must go for both limits to hold, keeping
    /// at least the newest step.
    fn excess_steps(&self) -> usize {
        let len = self.inner.len();
        let mut excess = len.saturating_sub(self.max_steps.max(1));
        let Some(max) = self.max_bytes else {
            return excess;
        };
        let dropped: usize = self.inner.iter().take(excess).map(UndoState::bytes).sum();
        let mut kept = self.bytes - dropped;
        for step in self.inner.iter().take(len.saturating_sub(1)).skip(excess) {
            if kept <= max {
                break;
            }
            kept -= step.bytes();
            excess += 1;
        }
        excess
    }

    /// Drops every stored step.
    pub(crate) fn clear(&mut self) {
        self.inner.clear();
        self.bytes = 0;
    }
}

#[derive(Debug, Clone)]
pub(crate) struct UndoState {
    lines: Lines,
    cursor: Index2,
}

impl UndoState {
    /// The size of the stored copy of the text: its characters as stored,
    /// `size_of::<char>()` bytes each, plus the vector that holds each line.
    fn bytes(&self) -> usize {
        let chars: usize = self.lines.iter_row().map(Vec::len).sum();
        chars * std::mem::size_of::<char>() + self.lines.len() * std::mem::size_of::<Vec<char>>()
    }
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
    /// Only the latest steps within the limits are kept (see
    /// [`set_max_undo_steps`](EditorState::set_max_undo_steps) and
    /// [`set_max_undo_bytes`](EditorState::set_max_undo_bytes)); older ones are
    /// dropped.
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

    /// Sets the largest number of undo steps kept; the oldest steps are
    /// dropped first, at once if more are stored, and the newest step is always
    /// kept. The default is 100.
    ///
    /// The redo history holds only steps undone from the undo history, so it
    /// needs no limit of its own.
    pub fn set_max_undo_steps(&mut self, steps: usize) {
        let max_bytes = self.undo.max_bytes;
        self.undo.set_limits(steps, max_bytes);
    }

    /// The largest number of undo steps kept.
    #[must_use]
    pub fn max_undo_steps(&self) -> usize {
        self.undo.max_steps
    }

    /// Sets the largest total size of the stored undo copies, or removes the
    /// limit with `None`, which is the default. The oldest steps are dropped
    /// first, at once if the stored ones exceed it, and the newest step is
    /// always kept.
    ///
    /// A copy's size counts the characters of its text at
    /// `size_of::<char>()` bytes each, as the editor stores them, plus the
    /// vector that holds each line; allocator overhead is not counted.
    ///
    /// The limit applies to the undo history. The redo history holds only
    /// steps undone from it, so together they stay within about the limit plus
    /// one copy of the text.
    pub fn set_max_undo_bytes(&mut self, bytes: Option<usize>) {
        let max_steps = self.undo.max_steps;
        self.undo.set_limits(max_steps, bytes);
    }

    /// The largest total size of the stored undo copies, if limited.
    #[must_use]
    pub fn max_undo_bytes(&self) -> Option<usize> {
        self.undo.max_bytes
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

    // ---- S062: configurable undo limits ----

    fn removals(s: &mut EditorState, n: usize) {
        for _ in 0..n {
            remove_at(s, 0);
        }
    }

    /// Undoes until nothing changes any more and returns how many undos changed the text.
    fn undo_all(s: &mut EditorState) -> usize {
        let mut count = 0;
        loop {
            let before = s.lines.clone();
            s.undo();
            if s.lines == before {
                return count;
            }
            count += 1;
        }
    }

    #[test]
    fn ac1_the_default_limit_is_100_steps() {
        let s = state("abc");
        assert_eq!(s.max_undo_steps(), 100);
    }

    #[test]
    fn ac1_the_limit_of_steps_can_be_set() {
        let mut s = state("abc");
        s.set_max_undo_steps(3);
        assert_eq!(s.max_undo_steps(), 3);
    }

    #[test]
    fn ac1_a_limit_of_3_keeps_three_undos_after_a_fourth_step() {
        let mut s = state("abcdef");
        s.set_max_undo_steps(3);
        removals(&mut s, 4);
        assert_eq!(s.lines, Lines::from("ef"));
        assert_eq!(undo_all(&mut s), 3);
        assert_eq!(s.lines, Lines::from("bcdef"));
    }

    #[test]
    fn ac1_a_raised_limit_keeps_more_than_100_steps() {
        let mut s = state(&"a".repeat(150));
        s.set_max_undo_steps(120);
        removals(&mut s, 150);
        assert_eq!(undo_all(&mut s), 120);
    }

    #[test]
    fn ac2_the_size_limit_is_unset_by_default() {
        let s = state("abc");
        assert_eq!(s.max_undo_bytes(), None);
    }

    #[test]
    fn ac2_the_size_limit_can_be_set_and_removed() {
        let mut s = state("abc");
        s.set_max_undo_bytes(Some(4096));
        assert_eq!(s.max_undo_bytes(), Some(4096));
        s.set_max_undo_bytes(None);
        assert_eq!(s.max_undo_bytes(), None);
    }

    #[test]
    fn ac2_a_generous_size_limit_drops_nothing() {
        let mut s = state(&"x".repeat(1000));
        s.set_max_undo_bytes(Some(10_000_000));
        removals(&mut s, 5);
        assert_eq!(undo_all(&mut s), 5);
    }

    #[test]
    fn ac3_a_size_limit_below_two_copies_keeps_only_the_newest_step() {
        // The buffer is 1,000 characters, so the limit of 1,500 is below two
        // copies however a copy is measured.
        let mut s = state(&"x".repeat(1000));
        s.set_max_undo_bytes(Some(1500));
        removals(&mut s, 3);
        assert_eq!(s.lines, Lines::from("x".repeat(997).as_str()));
        s.undo();
        assert_eq!(s.lines, Lines::from("x".repeat(998).as_str()));
        s.undo();
        assert_eq!(s.lines, Lines::from("x".repeat(998).as_str()));
    }

    #[test]
    fn ac3_the_newest_step_is_kept_when_one_copy_exceeds_the_limit() {
        let mut s = state(&"x".repeat(1000));
        s.set_max_undo_bytes(Some(1));
        removals(&mut s, 3);
        assert_eq!(undo_all(&mut s), 1);
        assert_eq!(s.lines, Lines::from("x".repeat(998).as_str()));
    }

    #[test]
    fn ac3_the_step_limit_applies_while_the_size_limit_is_generous() {
        let mut s = state("abcdefgh");
        s.set_max_undo_steps(2);
        s.set_max_undo_bytes(Some(10_000_000));
        removals(&mut s, 5);
        assert_eq!(undo_all(&mut s), 2);
    }

    #[test]
    fn ac3_the_size_limit_applies_while_the_step_limit_is_generous() {
        let mut s = state(&"x".repeat(1000));
        s.set_max_undo_steps(50);
        s.set_max_undo_bytes(Some(1500));
        removals(&mut s, 10);
        assert_eq!(undo_all(&mut s), 1);
    }

    #[test]
    fn ac3_a_limit_of_one_step_keeps_the_newest() {
        let mut s = state("abcd");
        s.set_max_undo_steps(1);
        removals(&mut s, 3);
        assert_eq!(undo_all(&mut s), 1);
        assert_eq!(s.lines, Lines::from("cd"));
    }

    #[test]
    fn ac3_captured_steps_obey_the_limits_too() {
        let mut s = state("a");
        s.set_max_undo_steps(2);
        for text in ["b", "c", "d", "e"] {
            s.capture();
            s.lines = Lines::from(text);
        }
        assert_eq!(undo_all(&mut s), 2);
        assert_eq!(s.lines, Lines::from("c"));
    }

    #[test]
    fn ac4_undo_and_redo_work_on_the_steps_that_remain() {
        let mut s = state("abcdef");
        s.set_max_undo_steps(3);
        removals(&mut s, 4);
        let end = s.lines.clone();
        assert_eq!(undo_all(&mut s), 3);
        assert_eq!(s.lines, Lines::from("bcdef"));
        for _ in 0..3 {
            s.redo();
        }
        assert_eq!(s.lines, end);
        s.redo();
        assert_eq!(s.lines, end);
    }

    #[test]
    fn ac3_lowering_the_step_limit_drops_the_oldest_stored_steps() {
        let mut s = state("abcdef");
        removals(&mut s, 5);
        s.set_max_undo_steps(2);
        assert_eq!(undo_all(&mut s), 2);
        assert_eq!(s.lines, Lines::from("def"));
    }

    #[test]
    fn ac3_setting_a_size_limit_drops_the_oldest_stored_steps() {
        let mut s = state(&"x".repeat(1000));
        removals(&mut s, 5);
        s.set_max_undo_bytes(Some(1500));
        assert_eq!(undo_all(&mut s), 1);
        assert_eq!(s.lines, Lines::from("x".repeat(996).as_str()));
    }

    #[test]
    fn ac3_empty_lines_count_towards_the_size_limit() {
        // A thousand empty lines hold no characters, yet each copy of them
        // takes memory, so two copies exceed a limit of 1,000 bytes.
        let mut s = state(&"\n".repeat(999));
        s.set_max_undo_bytes(Some(1000));
        for _ in 0..3 {
            s.capture();
            s.lines.push(vec!['x']);
        }
        assert_eq!(undo_all(&mut s), 1);
    }

    #[test]
    fn ac4_redo_reaches_the_newest_text_under_a_size_limit() {
        // Each step grows the text, so the texts undone from are larger than
        // the steps kept: redo still reaches the newest text.
        let mut s = state(&"x".repeat(100));
        s.set_max_undo_bytes(Some(1100));
        for len in [150, 200] {
            s.capture();
            s.lines = Lines::from("x".repeat(len).as_str());
        }
        let end = s.lines.clone();
        assert_eq!(undo_all(&mut s), 2);
        s.redo();
        s.redo();
        assert_eq!(s.lines, end);
    }

    #[test]
    fn ac4_redo_reaches_the_newest_text_under_a_raised_step_limit() {
        let mut s = state(&"a".repeat(150));
        s.set_max_undo_steps(120);
        removals(&mut s, 150);
        let end = s.lines.clone();
        assert_eq!(undo_all(&mut s), 120);
        for _ in 0..120 {
            s.redo();
        }
        assert_eq!(s.lines, end);
    }

    #[test]
    fn ac4_a_new_edit_still_clears_redo_under_a_limit() {
        let mut s = state("abcdef");
        s.set_max_undo_steps(3);
        removals(&mut s, 2);
        s.undo();
        remove_at(&mut s, 2);
        let lines = s.lines.clone();
        s.redo();
        assert_eq!(s.lines, lines);
    }
}
