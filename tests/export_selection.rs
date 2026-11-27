//! Tests for story S003: `edtui::Selection` is exported from the crate root.
//!
//! This is an integration test on purpose: it only sees the public API of the crate, so it
//! fails to build if the export is missing (a test inside the crate could reach the type
//! through its module path).

use std::{cell::RefCell, rc::Rc};

use edtui::actions::{CopySelection, DeleteSelection};
use edtui::clipboard::ClipboardTrait;
use edtui::{EditorState, EditorTheme, EditorView, Index2, Lines, Selection};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

/// A clipboard whose content the test can read back.
#[derive(Clone, Default)]
struct SharedClipboard(Rc<RefCell<String>>);

impl ClipboardTrait for SharedClipboard {
    fn set_text(&mut self, text: String) {
        *self.0.borrow_mut() = text;
    }

    fn get_text(&mut self) -> String {
        self.0.borrow().clone()
    }
}

fn state_with(text: &str) -> (EditorState, SharedClipboard) {
    let mut state = EditorState::new(Lines::from(text));
    let clipboard = SharedClipboard::default();
    state.set_clipboard(clipboard.clone());
    (state, clipboard)
}

/// The selection style used by the drawing tests, distinct from every other style in play.
fn selection_style() -> Style {
    Style::default().fg(Color::White).bg(Color::Blue)
}

/// Draws the editor in a 20x1 area and returns the buffer. The cursor is moved to `cursor_col`
/// so that it does not sit on the cells the test looks at.
fn draw(state: &mut EditorState, cursor_col: usize) -> Buffer {
    state.cursor = Index2::new(0, cursor_col);
    let theme = EditorTheme {
        selection_style: selection_style(),
        status_line: None,
        ..EditorTheme::default()
    };
    let area = Rect::new(0, 0, 20, 1);
    let mut buf = Buffer::empty(area);
    EditorView::new(state).theme(theme).render(area, &mut buf);
    buf
}

fn is_selected(buf: &Buffer, x: u16) -> bool {
    let style = buf[(x, 0)].style();
    style.fg == selection_style().fg && style.bg == selection_style().bg
}

/// Asserts that, of the 11 cells of `hello world`, exactly those in `selected` carry the
/// selection style.
fn assert_selected_cells(buf: &Buffer, selected: std::ops::RangeInclusive<u16>) {
    for x in 0..11 {
        if selected.contains(&x) {
            assert!(
                is_selected(buf, x),
                "cell {x} should carry the selection style"
            );
        } else {
            assert!(
                !is_selected(buf, x),
                "cell {x} should not carry the selection style"
            );
        }
    }
}

/// Asserts that exactly the five cells of `hello` carry the selection style.
fn assert_hello_selected(buf: &Buffer) {
    assert_selected_cells(buf, 0..=4);
}

#[test]
fn ac1_selection_is_nameable_with_its_public_api() {
    // given a selection built from outside the crate
    let start = Index2::new(0, 1);
    let end = Index2::new(1, 2);
    let selection = Selection::new(start, end);

    // then its public fields and accessors are reachable
    assert_eq!(selection.start, start);
    assert_eq!(selection.end, end);
    assert!(!selection.line_mode);
    assert_eq!(selection.anchor, None);
    assert_eq!(selection.start(), start);
    assert_eq!(selection.end(), end);
    assert!(selection.contains(&Index2::new(0, 1)));
    assert!(selection.contains(&Index2::new(1, 2)));
    assert!(!selection.contains(&Index2::new(1, 3)));
    assert!(selection.contains_row(0));
    assert!(selection.contains_row(1));
    assert!(!selection.contains_row(2));
}

#[test]
fn ac1_line_mode_marks_whole_rows() {
    // given a selection switched to line mode
    let selection = Selection::new(Index2::new(0, 3), Index2::new(1, 1)).line_mode();

    // then it covers whole rows and remembers its anchor
    assert!(selection.line_mode);
    assert_eq!(selection.anchor, Some(Index2::new(0, 3)));
    assert!(selection.contains(&Index2::new(0, 0)));
    assert!(selection.contains(&Index2::new(1, 9)));
    assert!(!selection.contains(&Index2::new(2, 0)));
}

#[test]
fn ac1_copy_from_and_extract_from_work_on_lines() {
    // given a selection over `ello wor` on two lines of text
    let selection = Selection::new(Index2::new(0, 1), Index2::new(1, 2));
    let mut lines = Lines::from("hello\nworld");

    // when the text is copied
    let copied = selection.copy_from(&lines);

    // then the lines are untouched and the copy holds the selected text
    assert_eq!(String::from(copied), "ello\nwor");
    assert_eq!(lines.to_string(), "hello\nworld");

    // when it is extracted
    let extracted = selection.extract_from(&mut lines);

    // then the selected text moves out of the lines
    assert_eq!(String::from(extracted), "ello\nwor");
    assert_eq!(lines.to_string(), "hld");
}

#[test]
fn ac2_selection_set_from_outside_styles_the_selected_cells_end_included() {
    // given the text `hello world` and a selection of `hello` set from outside
    let (mut state, _clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 0), Index2::new(0, 4)));

    // when the editor is drawn
    let buf = draw(&mut state, 10);

    // then the five characters carry the selection style, the end position included,
    // and the cells after the end do not
    assert_hello_selected(&buf);
}

#[test]
fn ac2_cells_before_the_start_of_a_selection_are_not_styled() {
    // given the text `hello world` and a selection of `world` set from outside
    let (mut state, _clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 6), Index2::new(0, 10)));

    // when the editor is drawn with the cursor away from `world`
    let buf = draw(&mut state, 0);

    // then only the cells of `world` carry the selection style, not those before it
    assert_selected_cells(&buf, 6..=10);
}

#[test]
fn ac2_delete_selection_removes_exactly_the_selected_text() {
    // given the text `hello world` and a selection of `hello` set from outside
    let (mut state, _clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 0), Index2::new(0, 4)));

    // when DeleteSelection runs
    state.execute(DeleteSelection);

    // then the buffer is ` world` and the selection is gone
    assert_eq!(state.lines.to_string(), " world");
    assert!(state.selection.is_none());
}

#[test]
fn ac3_delete_selection_removes_a_multi_line_selection_and_stores_it() {
    // given three lines and a selection from the middle of the first to the middle of the last
    let (mut state, clipboard) = state_with("one two\nthree\nfour five");
    state.selection = Some(Selection::new(Index2::new(0, 4), Index2::new(2, 3)));

    // when DeleteSelection runs
    state.execute(DeleteSelection);

    // then exactly the selected text is removed and the cursor sits at the start of the gap
    assert_eq!(state.lines.to_string(), "one  five");
    assert_eq!(state.cursor, Index2::new(0, 4));
    // and the removed text is stored in the clipboard
    assert_eq!(clipboard.0.borrow().as_str(), "two\nthree\nfour");
}

#[test]
fn ac3_copy_selection_stores_exactly_the_selected_text() {
    // given the text `hello world` and a selection of `world` set from outside
    let (mut state, clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 6), Index2::new(0, 10)));

    // when CopySelection runs
    state.execute(CopySelection);

    // then the clipboard holds `world`, and the text is unchanged
    assert_eq!(clipboard.0.borrow().as_str(), "world");
    assert_eq!(state.lines.to_string(), "hello world");
}

#[test]
fn ac4_backward_selection_selects_the_same_text_as_the_forward_one() {
    // given a selection from column 4 back to column 0
    let backward = Selection::new(Index2::new(0, 4), Index2::new(0, 0));
    let forward = Selection::new(Index2::new(0, 0), Index2::new(0, 4));

    // then it reports the same ordered bounds and covers the same positions
    assert_eq!(backward.start(), forward.start());
    assert_eq!(backward.end(), forward.end());
    for col in 0..8 {
        let pos = Index2::new(0, col);
        assert_eq!(
            backward.contains(&pos),
            forward.contains(&pos),
            "column {col}"
        );
    }

    // and it copies the same text
    let lines = Lines::from("hello world");
    assert_eq!(String::from(backward.copy_from(&lines)), "hello");
}

#[test]
fn ac4_copy_selection_with_a_backward_selection_stores_hello() {
    // given the text `hello world` and a backward selection from column 4 to column 0
    let (mut state, clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 4), Index2::new(0, 0)));

    // when CopySelection runs
    state.execute(CopySelection);

    // then the clipboard holds `hello`
    assert_eq!(clipboard.0.borrow().as_str(), "hello");
}

#[test]
fn ac4_delete_selection_with_a_backward_selection_removes_the_same_text() {
    // given the text `hello world` and a backward selection from column 4 to column 0
    let (mut state, clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 4), Index2::new(0, 0)));

    // when DeleteSelection runs
    state.execute(DeleteSelection);

    // then the buffer is ` world`
    assert_eq!(state.lines.to_string(), " world");
    assert_eq!(clipboard.0.borrow().as_str(), "hello");
}

#[test]
fn ac4_backward_selection_is_drawn_like_the_forward_one() {
    // given a backward selection of `hello`
    let (mut state, _clipboard) = state_with("hello world");
    state.selection = Some(Selection::new(Index2::new(0, 4), Index2::new(0, 0)));

    // when the editor is drawn
    let buf = draw(&mut state, 10);

    // then the same five cells carry the selection style
    assert_hello_selected(&buf);
}

#[test]
fn ac4_multi_line_backward_selection_copies_the_same_text_as_the_forward_one() {
    // given three lines and a selection whose end row lies before its start row
    let (mut state, clipboard) = state_with("one two\nthree\nfour five");
    state.selection = Some(Selection::new(Index2::new(2, 3), Index2::new(0, 4)));

    // when CopySelection runs
    state.execute(CopySelection);

    // then the clipboard holds the same text as for the forward selection
    assert_eq!(clipboard.0.borrow().as_str(), "two\nthree\nfour");
    assert_eq!(state.lines.to_string(), "one two\nthree\nfour five");
}

#[test]
fn ac4_multi_line_backward_selection_deletes_the_same_text_as_the_forward_one() {
    // given three lines and a selection whose end row lies before its start row
    let (mut state, clipboard) = state_with("one two\nthree\nfour five");
    state.selection = Some(Selection::new(Index2::new(2, 3), Index2::new(0, 4)));

    // when DeleteSelection runs
    state.execute(DeleteSelection);

    // then the same text is removed as for the forward selection
    assert_eq!(state.lines.to_string(), "one  five");
    assert_eq!(state.cursor, Index2::new(0, 4));
    assert_eq!(clipboard.0.borrow().as_str(), "two\nthree\nfour");
}
