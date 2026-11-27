//! Tests for story S007: horizontal scrolling that need not follow the cursor.
//!
//! These tests use only the public API of the crate, as a program embedding edtui would.
//! The line wrapping is off throughout: the option only matters then.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use edtui::actions::{Execute, InsertChar};
use edtui::{
    EditorEventHandler, EditorMode, EditorState, EditorTheme, EditorView, Index2, LineNumbers,
    Lines,
};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Color, Style},
    widgets::Widget,
};

const WIDTH: u16 = 20;
const HEIGHT: u16 = 5;
const CURSOR_BG: Color = Color::Red;

/// A line of 300 characters; the character at column `i` tells it apart from its
/// neighbours: letters in a cycle of 26.
fn long_line() -> String {
    (0..300).map(|i| (b'a' + (i % 26) as u8) as char).collect()
}

/// `long_line()` followed by the line `short`.
fn long_and_short() -> EditorState {
    EditorState::new(Lines::from(format!("{}\nshort", long_line()).as_str()))
}

fn area() -> Rect {
    Rect::new(3, 2, WIDTH, HEIGHT)
}

/// Draws the editor with wrapping off, a recognisable cursor and no status line.
/// `free` is `None` to leave the option at its default.
fn render(state: &mut EditorState, free: Option<bool>) -> Buffer {
    render_with(state, free, false, LineNumbers::None)
}

/// Draws the editor like `render`, with the given wrapping and line numbers.
fn render_with(
    state: &mut EditorState,
    free: Option<bool>,
    wrap: bool,
    line_numbers: LineNumbers,
) -> Buffer {
    let theme = EditorTheme::default()
        .hide_status_line()
        .cursor_style(Style::default().bg(CURSOR_BG));
    let mut buf = Buffer::empty(area());
    let view = EditorView::new(state)
        .theme(theme)
        .wrap(wrap)
        .line_numbers(line_numbers);
    match free {
        Some(free) => view.free_hscroll(free).render(area(), &mut buf),
        None => view.render(area(), &mut buf),
    }
    buf
}

/// The text of row `row` of the editor, one character per cell.
fn row_text(buf: &Buffer, row: u16) -> String {
    (0..WIDTH)
        .map(|x| buf[(area().x + x, area().y + row)].symbol().to_string())
        .collect()
}

fn blank_row() -> String {
    " ".repeat(WIDTH as usize)
}

fn cursor_cells(buf: &Buffer) -> Vec<Position> {
    let mut found = Vec::new();
    for y in area().top()..area().bottom() {
        for x in area().left()..area().right() {
            if buf[(x, y)].bg == CURSOR_BG {
                found.push(Position::new(x, y));
            }
        }
    }
    found
}

fn expected_from(offset: usize) -> String {
    long_line()
        .chars()
        .skip(offset)
        .take(WIDTH as usize)
        .collect()
}

fn type_char(state: &mut EditorState, c: char) {
    let mut handler = EditorEventHandler::vim_mode();
    handler.on_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), state);
}

// AC1: with the option off, the offset follows the cursor as before.

#[test]
fn ac1_default_offset_follows_cursor_past_right_edge() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 50);
    render(&mut state, None);
    let (x, _) = state.viewport_offset();
    assert!(x > 0, "offset must scroll right, is {x}");
    assert!(
        (x..x + WIDTH as usize).contains(&50),
        "cursor column 50 must be visible, offset is {x}"
    );
}

#[test]
fn ac1_option_off_offset_follows_cursor_past_right_edge() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 50);
    render(&mut state, Some(false));
    let (x, _) = state.viewport_offset();
    assert!(x > 0, "offset must scroll right, is {x}");
    assert!(
        (x..x + WIDTH as usize).contains(&50),
        "cursor column 50 must be visible, offset is {x}"
    );
}

#[test]
fn ac1_option_off_offset_snaps_back_to_cursor() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(1, 0);
    render(&mut state, Some(false));
    assert_eq!(state.viewport_offset().0, 0);
}

// AC2: with the option on, an offset set by the program survives rendering.

#[test]
fn ac2_offset_survives_render_with_cursor_at_column_zero() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 0);
    state.set_viewport_offset(100, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
}

// AC3: the cursor on a short line does not pull the offset back.

#[test]
fn ac3_cursor_on_short_line_leaves_offset() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(1, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
}

#[test]
fn ac3_cursor_at_end_of_short_line_leaves_offset() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(1, 4);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
}

// AC4: rendering never changes the offset, whatever the cursor column.

#[test]
fn ac4_render_never_changes_offset_for_any_cursor_column() {
    for offset in [0, 100, 250] {
        for col in [0, 1, 99, 100, 105, 119, 120, 121, 200, 299] {
            let mut state = long_and_short();
            state.cursor = Index2::new(0, col);
            state.set_viewport_offset(offset, 0);
            render(&mut state, Some(true));
            assert_eq!(
                state.viewport_offset().0,
                offset,
                "offset {offset}, cursor column {col}, first render"
            );
            render(&mut state, Some(true));
            assert_eq!(
                state.viewport_offset().0,
                offset,
                "offset {offset}, cursor column {col}, second render"
            );
        }
    }
}

// AC5: each row shows its line from the column given by the offset.

#[test]
fn ac5_long_line_shows_characters_from_the_offset() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(1, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(row_text(&buf, 0), expected_from(100));
}

#[test]
fn ac5_line_shorter_than_offset_shows_an_empty_row() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(1, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(row_text(&buf, 1), blank_row());
}

#[test]
fn ac5_offset_beyond_every_line_does_not_panic_and_shows_empty_rows() {
    let mut state = long_and_short();
    state.set_viewport_offset(400, 0);
    state.cursor = Index2::new(0, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(row_text(&buf, 0), blank_row());
    assert_eq!(row_text(&buf, 1), blank_row());
    assert_eq!(state.viewport_offset().0, 400);
}

#[test]
fn ac5_rows_show_text_from_offset_with_cursor_on_the_long_line() {
    let mut state = long_and_short();
    state.set_viewport_offset(100, 0);
    state.cursor = Index2::new(0, 105);
    let buf = render(&mut state, Some(true));
    assert_eq!(row_text(&buf, 0), expected_from(100));
    assert_eq!(row_text(&buf, 1), blank_row());
}

// AC6: vertical scrolling is not affected by the option.

fn tall() -> EditorState {
    let text: Vec<String> = (0..30).map(|i| format!("line {i}")).collect();
    EditorState::new(Lines::from(text.join("\n").as_str()))
}

#[test]
fn ac6_vertical_offset_follows_cursor_down() {
    let mut state = tall();
    state.cursor = Index2::new(20, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().1, 20 - (HEIGHT as usize - 1));
}

#[test]
fn ac6_vertical_offset_follows_cursor_up() {
    let mut state = tall();
    state.set_viewport_offset(0, 10);
    state.cursor = Index2::new(2, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().1, 2);
}

#[test]
fn ac6_vertical_offset_survives_when_cursor_is_inside() {
    let mut state = tall();
    state.set_viewport_offset(0, 10);
    state.cursor = Index2::new(12, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().1, 10);
}

// AC7: per editor view, documented, and switching it off follows the cursor again.

#[test]
fn ac7_state_rendered_on_then_off_follows_cursor_again() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 0);
    state.set_viewport_offset(100, 0);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
    render(&mut state, Some(false));
    assert_eq!(state.viewport_offset().0, 0);
}

#[test]
fn ac7_option_is_not_kept_by_the_next_view() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 0);
    state.set_viewport_offset(100, 0);
    render(&mut state, Some(true));
    render(&mut state, None);
    assert_eq!(state.viewport_offset().0, 0);
}

// AC8: a cursor outside the visible columns has no screen position and is not drawn.

#[test]
fn ac8_cursor_left_of_the_view_has_no_screen_position() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 0);
    state.set_viewport_offset(100, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(state.cursor_screen_position(), None);
    assert!(cursor_cells(&buf).is_empty(), "no cursor may be drawn");
}

#[test]
fn ac8_cursor_right_of_the_view_has_no_screen_position() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 250);
    state.set_viewport_offset(100, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(state.cursor_screen_position(), None);
    assert!(cursor_cells(&buf).is_empty(), "no cursor may be drawn");
}

#[test]
fn ac8_cursor_on_a_short_line_has_no_screen_position() {
    let mut state = long_and_short();
    state.cursor = Index2::new(1, 2);
    state.set_viewport_offset(100, 0);
    let buf = render(&mut state, Some(true));
    assert_eq!(state.cursor_screen_position(), None);
    assert!(cursor_cells(&buf).is_empty(), "no cursor may be drawn");
}

#[test]
fn ac8_cursor_just_outside_each_edge_is_not_at_the_edge() {
    for col in [99, 120] {
        let mut state = long_and_short();
        state.cursor = Index2::new(0, col);
        state.set_viewport_offset(100, 0);
        let buf = render(&mut state, Some(true));
        assert_eq!(state.cursor_screen_position(), None, "column {col}");
        assert!(cursor_cells(&buf).is_empty(), "column {col}");
    }
}

#[test]
fn ac8_cursor_inside_the_view_is_drawn_at_its_column() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 105);
    state.set_viewport_offset(100, 0);
    let buf = render(&mut state, Some(true));
    let expected = Position::new(area().x + 5, area().y);
    assert_eq!(state.cursor_screen_position(), Some(expected));
    assert_eq!(cursor_cells(&buf), vec![expected]);
}

#[test]
fn ac8_cursor_in_first_and_last_visible_column_is_drawn() {
    for (col, x) in [(100, 0), (119, WIDTH - 1)] {
        let mut state = long_and_short();
        state.cursor = Index2::new(0, col);
        state.set_viewport_offset(100, 0);
        let buf = render(&mut state, Some(true));
        let expected = Position::new(area().x + x, area().y);
        assert_eq!(
            state.cursor_screen_position(),
            Some(expected),
            "column {col}"
        );
        assert_eq!(cursor_cells(&buf), vec![expected], "column {col}");
    }
}

#[test]
fn ac8_line_numbers_narrow_the_visible_columns() {
    // Two lines need a gutter of two cells (one digit and a space), which leaves
    // 18 columns of text: 100 to 117 with the offset at 100.
    let gutter = 2;
    let text_width = WIDTH - gutter;
    let last = 100 + text_width as usize - 1;

    let mut state = long_and_short();
    state.cursor = Index2::new(0, last);
    state.set_viewport_offset(100, 0);
    let buf = render_with(&mut state, Some(true), false, LineNumbers::Absolute);
    let expected = Position::new(area().right() - 1, area().y);
    assert_eq!(state.cursor_screen_position(), Some(expected));
    assert_eq!(cursor_cells(&buf), vec![expected]);

    let mut state = long_and_short();
    state.cursor = Index2::new(0, last + 1);
    state.set_viewport_offset(100, 0);
    let buf = render_with(&mut state, Some(true), false, LineNumbers::Absolute);
    assert_eq!(state.cursor_screen_position(), None);
    assert!(cursor_cells(&buf).is_empty(), "no cursor may be drawn");
    assert_eq!(state.viewport_offset().0, 100);
}

#[test]
fn ac8_option_off_still_draws_the_cursor() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 3);
    let buf = render(&mut state, Some(false));
    let expected = Position::new(area().x + 3, area().y);
    assert_eq!(state.cursor_screen_position(), Some(expected));
    assert_eq!(cursor_cells(&buf), vec![expected]);
}

// AC9: typing at an out-of-view cursor does not move the offset either.

#[test]
fn ac9_typing_at_cursor_left_of_the_view_leaves_offset() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 0);
    state.set_viewport_offset(100, 0);
    render(&mut state, Some(true));
    state.mode = EditorMode::Insert;
    type_char(&mut state, 'z');
    let buf = render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
    assert_eq!(state.cursor_screen_position(), None);
    assert!(cursor_cells(&buf).is_empty());
}

#[test]
fn ac9_typing_at_cursor_right_of_the_view_leaves_offset() {
    let mut state = long_and_short();
    state.cursor = Index2::new(0, 250);
    state.set_viewport_offset(100, 0);
    render(&mut state, Some(true));
    state.mode = EditorMode::Insert;
    for c in "abc".chars() {
        type_char(&mut state, c);
        render(&mut state, Some(true));
        assert_eq!(state.viewport_offset().0, 100, "after typing {c}");
    }
}

#[test]
fn ac9_inserting_by_action_at_out_of_view_cursor_leaves_offset() {
    let mut state = long_and_short();
    state.cursor = Index2::new(1, 5);
    state.set_viewport_offset(100, 0);
    state.mode = EditorMode::Insert;
    InsertChar('q').execute(&mut state);
    render(&mut state, Some(true));
    assert_eq!(state.viewport_offset().0, 100);
}

// With line wrapping on there is no horizontal offset, so the option has no effect.

#[test]
fn wrap_on_option_has_no_effect() {
    let draw = |free: bool| {
        let mut state = long_and_short();
        state.cursor = Index2::new(0, 50);
        let buf = render_with(&mut state, Some(free), true, LineNumbers::None);
        (state.cursor_screen_position(), state.viewport_offset(), buf)
    };
    let (position_on, offset_on, buf_on) = draw(true);
    let (position_off, offset_off, buf_off) = draw(false);
    assert!(position_on.is_some(), "the cursor must have a position");
    assert_eq!(position_on, position_off);
    assert_eq!(offset_on, offset_off);
    assert_eq!(buf_on, buf_off);
}
