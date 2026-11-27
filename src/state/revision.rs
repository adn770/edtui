//! A counter that increases whenever the text of the buffer changes.
//!
//! Two crate-internal ways keep it up to date:
//!
//! - [`EditorState::record_edit`] for an action that records its own undo
//!   step: it records the step, runs the edit and raises the revision only if
//!   the text differs from the recorded step.
//! - [`EditorState::mark_changed`] for code that changes the text without
//!   recording a step of its own, such as typing in insert mode, whose step is
//!   recorded once when insert mode starts. Call it right where the text
//!   changes, and only when it does.
//!
//! Code that replaces the whole text uses [`EditorState::replace_lines`],
//! which raises the revision only if the new text differs.
use crate::{EditorState, Lines};

impl EditorState {
    /// Returns the buffer revision, a number that increases whenever the
    /// text changes.
    ///
    /// Compare two readings to tell cheaply whether the buffer changed in
    /// between, for example before and after handing a key to the editor.
    /// Every edit made through the editor's actions raises it, and so do
    /// `undo` and `redo` when they change the text: going back to an earlier
    /// text gives a new revision, never an earlier one. Actions that leave
    /// the text as it was, such as motions, searches or rendering, leave the
    /// revision as it was.
    ///
    /// Direct writes to the public `lines` field are not counted on their
    /// own. Record an undo step with [`EditorState::capture`] before such a
    /// write: recording the step raises the revision.
    ///
    /// # Example
    ///
    /// ```
    /// use edtui::{EditorState, Lines};
    /// use edtui::actions::InsertChar;
    ///
    /// let mut state = EditorState::new(Lines::from("abc"));
    /// let before = state.revision();
    /// state.execute(InsertChar('x'));
    /// assert!(state.revision() > before);
    /// ```
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Records that the text changed.
    pub(crate) fn mark_changed(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    /// Records an undo step, runs `edit` and raises the revision only if
    /// `edit` changed the text, so that an edit which finds nothing to do
    /// keeps the revision.
    pub(crate) fn record_edit(&mut self, edit: impl FnOnce(&mut Self)) {
        self.record_undo_step();
        edit(self);
        // The step just recorded is the latest one on the undo stack, even
        // when the stack is full (it drops its oldest step), so it holds the
        // text as it was before `edit` without another copy of the buffer.
        if self.undo.last_lines() != Some(&self.lines) {
            self.mark_changed();
        }
    }

    /// Replaces the text with `lines`, raising the revision only if they
    /// differ, and returns the previous text.
    pub(crate) fn replace_lines(&mut self, lines: Lines) -> Lines {
        if lines != self.lines {
            self.mark_changed();
        }
        std::mem::replace(&mut self.lines, lines)
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::cpaste::PasteOverSelection;
    use crate::actions::delete::DeleteToEndOfLine;
    use crate::actions::insert::PushLine;
    use crate::actions::search::StartSearch;
    use crate::actions::{
        AppendCharToSearch, AppendNewline, ChangeBigWord, ChangeFindForward, ChangeInnerBetween,
        ChangeInnerBigWord, ChangeInnerWord, ChangeSelection, ChangeTillForward, ChangeWord,
        CopyLine, CopySelection, DeleteBigWordEnd, DeleteBigWordForward, DeleteChar,
        DeleteCharForward, DeleteFindForward, DeleteInnerBetween, DeleteInnerBigWord,
        DeleteInnerWord, DeleteLine, DeleteSelection, DeleteTillForward, DeleteToFirstCharOfLine,
        DeleteWordBackward, DeleteWordEnd, DeleteWordForward, Execute, FindNext, InsertChar,
        InsertNewline, JoinLineWithLineBelow, LineBreak, MoveDown, MoveForward, Paste, PasteBefore,
        RemoveChar, ReplaceChar, SelectInnerWord, SelectLine, StopSearch, SwitchMode,
    };
    use crate::clipboard::{ClipboardTrait, InternalClipboard};
    use crate::events::KeyInput;
    use crate::state::selection::Selection;
    use crate::{
        EditorEventHandler, EditorMode, EditorState, EditorView, Highlight, Index2, Lines,
    };
    use crossterm::event::KeyCode;
    use ratatui_core::{buffer::Buffer, layout::Rect, style::Style, widgets::Widget};

    fn state(text: &str) -> EditorState {
        let mut s = EditorState::new(Lines::from(text));
        // Never touch the system clipboard from tests.
        s.set_clipboard(InternalClipboard::default());
        s
    }

    type Step = Box<dyn Fn(&mut EditorState)>;

    fn key(handler: &mut EditorEventHandler, s: &mut EditorState, code: KeyCode) {
        handler.on_key_event(KeyInput::new(code), s);
    }

    /// Runs `act` on a state holding `text` with the cursor at `cursor` and
    /// asserts that the text changed and the revision went up.
    fn assert_edit_raises(text: &str, cursor: Index2, act: impl FnOnce(&mut EditorState)) {
        let mut s = state(text);
        s.cursor = cursor;
        let before = s.revision();
        let lines = s.lines.clone();
        act(&mut s);
        assert_ne!(s.lines, lines, "the action must change the text");
        assert!(s.revision() > before, "revision did not increase");
    }

    /// Runs `act` on a state holding `text` and asserts that neither the text
    /// nor the revision changed.
    fn assert_no_op_keeps(text: &str, act: impl FnOnce(&mut EditorState)) {
        let mut s = state(text);
        let before = s.revision();
        let lines = s.lines.clone();
        act(&mut s);
        assert_eq!(s.lines, lines, "the action must not change the text");
        assert_eq!(s.revision(), before, "revision changed");
    }

    fn select(s: &mut EditorState, start: usize, end: usize) {
        s.selection = Some(Selection::new(Index2::new(0, start), Index2::new(0, end)));
    }

    #[test]
    fn ac1_revision_is_stable_between_reads() {
        let s = state("abc");
        assert_eq!(s.revision(), s.revision());
    }

    #[test]
    fn ac2_insert_char_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| InsertChar('x').execute(s));
    }

    #[test]
    fn ac2_new_line_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| LineBreak(1).execute(s));
    }

    #[test]
    fn ac2_line_break_in_empty_buffer_increases_revision() {
        let mut s = state("");
        s.lines = Lines::default();
        let before = s.revision();
        LineBreak(0).execute(&mut s);
        assert_eq!(s.lines.len(), 1);
        assert!(s.revision() > before);
    }

    #[test]
    fn ac2_append_newline_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| AppendNewline(1).execute(s));
    }

    #[test]
    fn ac2_insert_newline_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| InsertNewline(1).execute(s));
    }

    #[test]
    fn ac2_push_line_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 0), |s| PushLine("def").execute(s));
    }

    #[test]
    fn ac2_delete_char_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| RemoveChar(1).execute(s));
    }

    #[test]
    fn ac2_delete_char_backward_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 2), |s| DeleteChar(1).execute(s));
    }

    #[test]
    fn ac2_delete_char_forward_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| {
            DeleteCharForward(1).execute(s)
        });
    }

    #[test]
    fn ac2_replace_char_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 1), |s| ReplaceChar('z').execute(s));
    }

    #[test]
    fn ac2_delete_word_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 0), |s| {
            DeleteWordForward(1).execute(s)
        });
    }

    #[test]
    fn ac2_delete_big_word_increases_revision() {
        assert_edit_raises("a.b c", Index2::new(0, 0), |s| {
            DeleteBigWordForward(1).execute(s)
        });
    }

    #[test]
    fn ac2_delete_word_end_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 0), |s| {
            DeleteWordEnd(1).execute(s)
        });
    }

    #[test]
    fn ac2_delete_big_word_end_increases_revision() {
        assert_edit_raises("a.b c", Index2::new(0, 0), |s| {
            DeleteBigWordEnd(1).execute(s)
        });
    }

    #[test]
    fn ac2_delete_word_backward_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 5), |s| {
            DeleteWordBackward(1).execute(s)
        });
    }

    #[test]
    fn ac2_delete_inner_word_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 1), |s| DeleteInnerWord.execute(s));
    }

    #[test]
    fn ac2_delete_inner_big_word_increases_revision() {
        assert_edit_raises("a.b c", Index2::new(0, 1), |s| {
            DeleteInnerBigWord.execute(s)
        });
    }

    #[test]
    fn ac2_delete_inner_between_increases_revision() {
        assert_edit_raises("f(ab)", Index2::new(0, 2), |s| {
            DeleteInnerBetween::new('(', ')').execute(s)
        });
    }

    #[test]
    fn ac2_delete_line_increases_revision() {
        assert_edit_raises("a\nb", Index2::new(0, 0), |s| DeleteLine(1).execute(s));
    }

    #[test]
    fn ac2_delete_to_first_char_of_line_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 2), |s| {
            DeleteToFirstCharOfLine.execute(s)
        });
    }

    #[test]
    fn ac2_delete_to_end_of_line_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 1), |s| DeleteToEndOfLine.execute(s));
    }

    #[test]
    fn ac2_delete_find_forward_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 0), |s| {
            DeleteFindForward(Some('c')).execute(s)
        });
    }

    #[test]
    fn ac2_delete_till_forward_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 0), |s| {
            DeleteTillForward(Some('c')).execute(s)
        });
    }

    #[test]
    fn ac2_delete_selection_increases_revision() {
        assert_edit_raises("abcdef", Index2::new(0, 0), |s| {
            select(s, 1, 3);
            DeleteSelection.execute(s);
        });
    }

    #[test]
    fn ac2_paste_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 0), |s| {
            s.clip.set_text("xyz".to_string());
            Paste.execute(s);
        });
    }

    #[test]
    fn ac2_paste_before_increases_revision() {
        assert_edit_raises("abc", Index2::new(0, 0), |s| {
            s.clip.set_text("xyz".to_string());
            PasteBefore.execute(s);
        });
    }

    #[test]
    fn ac2_paste_over_selection_increases_revision() {
        assert_edit_raises("abcdef", Index2::new(0, 0), |s| {
            s.clip.set_text("xyz".to_string());
            select(s, 1, 3);
            PasteOverSelection.execute(s);
        });
    }

    #[test]
    fn ac2_change_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 1), |s| ChangeInnerWord.execute(s));
    }

    #[test]
    fn ac2_change_word_increases_revision() {
        assert_edit_raises("one two", Index2::new(0, 0), |s| ChangeWord(1).execute(s));
    }

    #[test]
    fn ac2_change_big_word_increases_revision() {
        assert_edit_raises("a.b c", Index2::new(0, 0), |s| ChangeBigWord(1).execute(s));
    }

    #[test]
    fn ac2_change_inner_big_word_increases_revision() {
        assert_edit_raises("a.b c", Index2::new(0, 1), |s| {
            ChangeInnerBigWord.execute(s)
        });
    }

    #[test]
    fn ac2_change_inner_between_increases_revision() {
        assert_edit_raises("f(ab)", Index2::new(0, 2), |s| {
            ChangeInnerBetween::new('(', ')').execute(s)
        });
    }

    #[test]
    fn ac2_change_find_forward_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 0), |s| {
            ChangeFindForward(Some('c')).execute(s)
        });
    }

    #[test]
    fn ac2_change_till_forward_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 0), |s| {
            ChangeTillForward(Some('c')).execute(s)
        });
    }

    #[test]
    fn ac2_change_selection_increases_revision() {
        assert_edit_raises("abcdef", Index2::new(0, 0), |s| {
            select(s, 1, 3);
            ChangeSelection.execute(s);
        });
    }

    #[test]
    fn ac2_join_lines_increases_revision() {
        assert_edit_raises("a\nb", Index2::new(0, 0), |s| {
            JoinLineWithLineBelow.execute(s)
        });
    }

    #[test]
    fn ac2_split_line_increases_revision() {
        assert_edit_raises("abcd", Index2::new(0, 2), |s| LineBreak(1).execute(s));
    }

    #[test]
    fn ac3_revision_never_decreases_through_a_sequence() {
        let mut s = state("one two\nthree");
        let start = s.revision();
        let area = Rect::new(0, 0, 20, 5);
        let mut buffer = Buffer::empty(area);
        let mut last = s.revision();
        let mut check = |s: &EditorState| {
            assert!(s.revision() >= last, "revision decreased");
            last = s.revision();
        };
        let steps: Vec<Step> = vec![
            Box::new(|s| s.undo()),
            Box::new(|s| s.redo()),
            Box::new(|s| SwitchMode(EditorMode::Insert).execute(s)),
            Box::new(|s| SwitchMode(EditorMode::Normal).execute(s)),
            Box::new(|s| s.undo()),
            Box::new(|s| RemoveChar(1).execute(s)),
            Box::new(|s| s.undo()),
            Box::new(|s| s.redo()),
            Box::new(|s| s.undo()),
            Box::new(|s| s.capture()),
            Box::new(|s| InsertChar('q').execute(s)),
            Box::new(|s| DeleteLine(1).execute(s)),
            Box::new(|s| s.undo()),
            Box::new(|s| s.undo()),
            Box::new(|s| s.undo()),
            Box::new(|s| s.redo()),
            Box::new(|s| MoveForward(1).execute(s)),
        ];
        for step in steps {
            step(&mut s);
            check(&s);
            EditorView::new(&mut s).render(area, &mut buffer);
            check(&s);
        }
        assert!(
            s.revision() > start,
            "the edits in the sequence were not counted"
        );
    }

    #[test]
    fn ac4_cursor_motion_leaves_revision() {
        let mut s = state("abc\ndef");
        let before = s.revision();
        MoveForward(1).execute(&mut s);
        MoveDown(1).execute(&mut s);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_switching_mode_leaves_revision() {
        let mut s = state("abc");
        let before = s.revision();
        SwitchMode(EditorMode::Insert).execute(&mut s);
        SwitchMode(EditorMode::Visual).execute(&mut s);
        SwitchMode(EditorMode::Normal).execute(&mut s);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_making_and_clearing_a_selection_leaves_revision() {
        let mut s = state("one two\nthree");
        let before = s.revision();
        SwitchMode(EditorMode::Visual).execute(&mut s);
        MoveForward(2).execute(&mut s);
        assert!(s.selection.is_some());
        SwitchMode(EditorMode::Normal).execute(&mut s);
        assert!(s.selection.is_none());
        SelectLine.execute(&mut s);
        assert!(s.selection.is_some());
        SwitchMode(EditorMode::Normal).execute(&mut s);
        SelectInnerWord.execute(&mut s);
        assert!(s.selection.is_some());
        SwitchMode(EditorMode::Normal).execute(&mut s);
        assert!(s.selection.is_none());
        assert_eq!(s.lines, Lines::from("one two\nthree"));
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_copy_leaves_revision() {
        let mut s = state("abc");
        let before = s.revision();
        CopyLine.execute(&mut s);
        select(&mut s, 0, 1);
        CopySelection.execute(&mut s);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_search_leaves_revision() {
        let mut s = state("abc abc");
        let before = s.revision();
        StartSearch.execute(&mut s);
        AppendCharToSearch('b').execute(&mut s);
        FindNext.execute(&mut s);
        StopSearch.execute(&mut s);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_highlights_and_viewport_leave_revision() {
        let mut s = state("abc\ndef");
        let before = s.revision();
        s.set_highlights(vec![Highlight::new(
            Index2::new(0, 0),
            Index2::new(0, 1),
            Style::default(),
        )]);
        s.add_highlight(Highlight::new(
            Index2::new(1, 0),
            Index2::new(1, 1),
            Style::default(),
        ));
        s.clear_highlights();
        s.set_viewport_offset(1, 1);
        s.set_viewport_height(3);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac4_rendering_leaves_revision() {
        let mut s = state("abc\ndef");
        let before = s.revision();
        let area = Rect::new(0, 0, 20, 5);
        let mut buffer = Buffer::empty(area);
        EditorView::new(&mut s).render(area, &mut buffer);
        EditorView::new(&mut s).render(area, &mut buffer);
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac5_undo_and_redo_increase_revision() {
        let mut s = state("abc");
        RemoveChar(1).execute(&mut s);
        let edited = s.revision();
        s.undo();
        assert_eq!(s.lines, Lines::from("abc"));
        let undone = s.revision();
        assert!(undone > edited);
        s.redo();
        assert_eq!(s.lines, Lines::from("bc"));
        assert!(s.revision() > undone);
    }

    #[test]
    fn ac5_undo_to_earlier_text_does_not_restore_earlier_revision() {
        let mut s = state("abc");
        let original = s.revision();
        SwitchMode(EditorMode::Insert).execute(&mut s);
        InsertChar('x').execute(&mut s);
        assert_eq!(s.lines, Lines::from("xabc"));
        s.undo();
        assert_eq!(s.lines, Lines::from("abc"));
        assert_ne!(s.revision(), original);
        assert!(s.revision() > original);
    }

    #[test]
    fn ac6_delete_at_end_of_empty_buffer_leaves_revision() {
        assert_no_op_keeps("", |s| RemoveChar(1).execute(s));
    }

    #[test]
    fn ac6_replace_char_on_empty_buffer_leaves_revision() {
        assert_no_op_keeps("", |s| ReplaceChar('z').execute(s));
    }

    #[test]
    fn ac6_delete_line_on_empty_buffer_leaves_revision() {
        let mut s = state("");
        s.lines = Lines::default();
        let before = s.revision();
        DeleteLine(1).execute(&mut s);
        assert_eq!(s.lines, Lines::default());
        assert_eq!(s.revision(), before);
    }

    #[test]
    fn ac6_paste_with_empty_clipboard_leaves_revision() {
        assert_no_op_keeps("abc", |s| Paste.execute(s));
    }

    #[test]
    fn ac6_undo_with_empty_history_leaves_revision() {
        assert_no_op_keeps("abc", |s| s.undo());
    }

    #[test]
    fn ac6_redo_with_empty_history_leaves_revision() {
        assert_no_op_keeps("abc", |s| s.redo());
    }

    #[test]
    fn ac6_undo_and_redo_of_a_step_without_change_leave_revision() {
        let mut s = state("abc");
        // Entering insert mode records a step; leaving it without typing
        // leaves a step whose text equals the current one.
        SwitchMode(EditorMode::Insert).execute(&mut s);
        SwitchMode(EditorMode::Normal).execute(&mut s);
        let before = s.revision();
        s.undo();
        assert_eq!(s.lines, Lines::from("abc"));
        assert_eq!(s.revision(), before, "undo changed the revision");
        s.redo();
        assert_eq!(s.lines, Lines::from("abc"));
        assert_eq!(s.revision(), before, "redo changed the revision");
    }

    #[test]
    fn ac6_normal_x_on_empty_buffer_leaves_revision() {
        let mut handler = EditorEventHandler::vim_mode();
        let mut s = state("");
        let before = s.revision();
        key(&mut handler, &mut s, KeyCode::Char('x'));
        assert_eq!(s.revision(), before);
    }

    fn typing_raises_revision_per_key(handler: &mut EditorEventHandler, s: &mut EditorState) {
        for code in [
            KeyCode::Char('x'),
            KeyCode::Char('y'),
            KeyCode::Enter,
            KeyCode::Tab,
            KeyCode::Backspace,
            KeyCode::Char('z'),
        ] {
            let before = s.revision();
            let lines = s.lines.clone();
            key(handler, s, code);
            assert_ne!(s.lines, lines, "{code:?} did not change the text");
            assert!(s.revision() > before, "no increase after {code:?}");
        }
    }

    #[test]
    fn ac7_vim_insert_typing_raises_revision_per_key() {
        let mut handler = EditorEventHandler::vim_mode();
        let mut s = state("abc");
        key(&mut handler, &mut s, KeyCode::Char('i'));
        assert_eq!(s.mode, EditorMode::Insert);
        typing_raises_revision_per_key(&mut handler, &mut s);
        assert_eq!(s.lines, Lines::from("xy\nzabc"));
    }

    #[test]
    fn ac7_emacs_typing_in_insert_mode_raises_revision_per_key() {
        // The emacs keymap has no key to enter insert mode: an embedding
        // program sets it, as the emacs example does.
        let mut handler = EditorEventHandler::emacs_mode();
        let mut s = state("abc");
        s.mode = EditorMode::Insert;
        typing_raises_revision_per_key(&mut handler, &mut s);
        assert_eq!(s.lines, Lines::from("xy\nzabc"));
    }

    #[test]
    fn ac8_capture_increases_revision() {
        let mut s = state("a\nb\nc");
        let before = s.revision();
        s.capture();
        assert!(s.revision() > before);
    }

    #[test]
    fn ac8_edit_of_lines_after_capture_is_seen_through_the_capture() {
        let mut s = state("a\nb\nc");
        let before = s.revision();
        s.capture();
        let captured = s.revision();
        s.lines = Lines::from("a\nX");
        // The program sees a change since its earlier reading; the step is
        // what is counted, not the write itself (D063).
        assert!(s.revision() > before);
        assert_eq!(s.revision(), captured);
        s.capture();
        assert!(s.revision() > captured);
    }
}
