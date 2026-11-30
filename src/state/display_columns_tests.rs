//! Tests for story S064: display columns of a line, for callers.
//!
//! The expected columns are worked out by hand from the drawing rules: a tab runs to the next
//! tab stop, a wide character takes two columns, a C0 control character is drawn as a caret
//! notation (`^A`, two columns) and a C1 one as its code in angle brackets (`<9b>`, four).

use crate::{helper, EditorState, EditorView, Lines};

fn state(text: &str, tab_width: usize) -> EditorState {
    let mut state = EditorState::new(Lines::from(text));
    // The tab width is set through the view, as a caller does.
    let _ = EditorView::new(&mut state).tab_width(tab_width);
    state
}

#[test]
fn ac1_tab_starts_next_character_at_tab_stop() {
    let state = state("\tab", 4);
    assert_eq!(state.display_cell(0, 0), Some((0, 4)));
    assert_eq!(state.display_cell(0, 1), Some((4, 1)));
    assert_eq!(state.display_cell(0, 2), Some((5, 1)));
}

#[test]
fn ac1_tab_shortens_after_text() {
    let state = state("ab\tc", 4);
    assert_eq!(state.display_cell(0, 2), Some((2, 2)));
    assert_eq!(state.display_cell(0, 3), Some((4, 1)));
}

#[test]
fn ac1_uses_the_state_tab_width() {
    let state = state("\ta", 8);
    assert_eq!(state.display_cell(0, 0), Some((0, 8)));
    assert_eq!(state.display_cell(0, 1), Some((8, 1)));
}

#[test]
fn ac1_unviewed_state_uses_the_default_tab_width() {
    let state = EditorState::new(Lines::from("\ta"));
    assert_eq!(state.display_cell(0, 0), Some((0, 2)));
    assert_eq!(state.display_cell(0, 1), Some((2, 1)));
    assert_eq!(state.char_at_column(0, 1), Some(0));
    assert_eq!(state.char_at_column(0, 2), Some(1));
}

#[test]
fn ac1_tab_width_zero_draws_a_tab_as_nothing() {
    let state = state("\ta", 0);
    assert_eq!(state.display_cell(0, 0), Some((0, 0)));
    assert_eq!(state.display_cell(0, 1), Some((0, 1)));
    assert_eq!(state.char_at_column(0, 0), Some(1));
}

#[test]
fn ac1_wide_character_after_a_tab_starts_at_the_tab_stop() {
    let state = state("\t中b", 4);
    assert_eq!(state.display_cell(0, 1), Some((4, 2)));
    assert_eq!(state.display_cell(0, 2), Some((6, 1)));
    assert_eq!(state.char_at_column(0, 5), Some(1));
    assert_eq!(state.char_at_column(0, 6), Some(2));
}

#[test]
fn ac1_wide_character_takes_two_columns() {
    let state = state("a中b", 4);
    assert_eq!(state.display_cell(0, 0), Some((0, 1)));
    assert_eq!(state.display_cell(0, 1), Some((1, 2)));
    assert_eq!(state.display_cell(0, 2), Some((3, 1)));
}

#[test]
fn ac1_control_characters_take_their_notation() {
    let state = state("a\u{1}\u{9b}b", 4);
    assert_eq!(state.display_cell(0, 1), Some((1, 2)));
    assert_eq!(state.display_cell(0, 2), Some((3, 4)));
    assert_eq!(state.display_cell(0, 3), Some((7, 1)));
}

#[test]
fn ac1_counts_from_the_start_of_the_line_in_any_row() {
    let state = state("x\n\tab\nwide中", 4);
    assert_eq!(state.display_cell(1, 1), Some((4, 1)));
    assert_eq!(state.display_cell(2, 4), Some((4, 2)));
}

#[test]
fn ac2_column_inside_a_tab_is_the_tab() {
    let state = state("\tab", 4);
    for column in 0..4 {
        assert_eq!(state.char_at_column(0, column), Some(0), "column {column}");
    }
    assert_eq!(state.char_at_column(0, 4), Some(1));
    assert_eq!(state.char_at_column(0, 5), Some(2));
}

#[test]
fn ac2_both_columns_of_a_wide_character_give_it() {
    let state = state("a中b", 4);
    assert_eq!(state.char_at_column(0, 0), Some(0));
    assert_eq!(state.char_at_column(0, 1), Some(1));
    assert_eq!(state.char_at_column(0, 2), Some(1));
    assert_eq!(state.char_at_column(0, 3), Some(2));
}

#[test]
fn ac2_columns_of_a_notation_give_its_character() {
    let state = state("a\u{1}\u{9b}b", 4);
    assert_eq!(state.char_at_column(0, 1), Some(1));
    assert_eq!(state.char_at_column(0, 2), Some(1));
    assert_eq!(state.char_at_column(0, 3), Some(2));
    assert_eq!(state.char_at_column(0, 6), Some(2));
    assert_eq!(state.char_at_column(0, 7), Some(3));
}

#[test]
fn ac2_inverts_ac1_for_every_column_of_every_character() {
    let state = state("ab\t中\u{1}c\td", 4);
    let len = state.lines.len_col(0).unwrap_or(0);
    assert_eq!(len, 8);
    for index in 0..len {
        let (start, width) = state.display_cell(0, index).unwrap();
        for column in start..start + width {
            assert_eq!(state.char_at_column(0, column), Some(index));
        }
    }
}

#[test]
fn ac3_positions_past_the_end_take_one_column_each() {
    let state = state("\tab", 4);
    assert_eq!(state.display_cell(0, 3), Some((6, 1)));
    assert_eq!(state.display_cell(0, 5), Some((8, 1)));
}

#[test]
fn ac3_columns_past_the_end_count_one_character_each() {
    let state = state("\tab", 4);
    assert_eq!(state.char_at_column(0, 6), Some(3));
    assert_eq!(state.char_at_column(0, 9), Some(6));
}

#[test]
fn ac3_empty_line_counts_one_column_per_position() {
    let state = state("a\n\nb", 4);
    assert_eq!(state.display_cell(1, 0), Some((0, 1)));
    assert_eq!(state.display_cell(1, 2), Some((2, 1)));
    assert_eq!(state.char_at_column(1, 3), Some(3));
}

#[test]
fn ac3_row_past_the_last_line_gives_none() {
    let state = state("a\nb", 4);
    assert_eq!(state.display_cell(2, 0), None);
    assert_eq!(state.char_at_column(2, 0), None);
    assert_eq!(state.display_cell(100, 3), None);
    assert_eq!(state.char_at_column(100, 3), None);
}

#[test]
fn ac4_agrees_with_the_private_helpers_for_every_position_and_column() {
    let text = "ab\t中\u{1}\u{9b}c\td";
    let chars: Vec<char> = text.chars().collect();
    for tab_width in [0, 1, 2, 4, 8] {
        let state = state(text, tab_width);
        for index in 0..chars.len() + 3 {
            assert_eq!(
                state.display_cell(0, index),
                Some(helper::display_cell(&chars, index, tab_width)),
                "tab width {tab_width}, character {index}"
            );
        }
        let width = helper::chars_width(&chars, tab_width);
        for column in 0..width + 3 {
            assert_eq!(
                state.char_at_column(0, column),
                Some(helper::char_at_column(&chars, column, tab_width)),
                "tab width {tab_width}, column {column}"
            );
        }
    }
}
