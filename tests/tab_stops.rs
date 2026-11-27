//! Tests for story S008: tab stops, column-based horizontal offset, caret notation.
//!
//! These tests use only the public API of the crate, as a program embedding edtui would.
//! Unless a test says otherwise, line wrapping is off, there is no status line and the view is
//! 20 columns wide at (3, 2).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use edtui::{
    EditorEventHandler, EditorState, EditorTheme, EditorView, Highlight, Index2, LineNumbers,
    Lines, SyntaxHighlighter,
};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Color, Style},
    widgets::Widget,
};

const WIDTH: u16 = 20;
const HEIGHT: u16 = 6;

fn area() -> Rect {
    Rect::new(3, 2, WIDTH, HEIGHT)
}

fn state_of(text: &str) -> EditorState {
    EditorState::new(Lines::from(text))
}

/// Draws the editor with the given tab width and wrapping.
fn render_opts(state: &mut EditorState, tab_width: usize, wrap: bool) -> Buffer {
    render_full(state, tab_width, wrap, None)
}

fn render_full(
    state: &mut EditorState,
    tab_width: usize,
    wrap: bool,
    highlighter: Option<SyntaxHighlighter>,
) -> Buffer {
    let theme = EditorTheme::default()
        .hide_status_line()
        .cursor_style(Style::default().bg(Color::Red))
        .selection_style(Style::default().bg(Color::Green));
    let mut buf = Buffer::empty(area());
    EditorView::new(state)
        .theme(theme)
        .wrap(wrap)
        .tab_width(tab_width)
        .line_numbers(LineNumbers::None)
        .syntax_highlighter(highlighter)
        .render(area(), &mut buf);
    buf
}

/// Draws with wrapping off.
fn render(state: &mut EditorState, tab_width: usize) -> Buffer {
    render_opts(state, tab_width, false)
}

/// The symbol drawn in column `col` of row `row` of the editor.
fn at(buf: &Buffer, row: u16, col: u16) -> String {
    buf[(area().x + col, area().y + row)].symbol().to_string()
}

/// The first `n` columns of row `row`, one symbol per column.
fn cols(buf: &Buffer, row: u16, n: u16) -> String {
    (0..n).map(|c| at(buf, row, c)).collect()
}

fn bg_at(buf: &Buffer, row: u16, col: u16) -> Color {
    buf[(area().x + col, area().y + row)].bg
}

fn fg_at(buf: &Buffer, row: u16, col: u16) -> Color {
    buf[(area().x + col, area().y + row)].fg
}

/// Asserts that row `row` holds `text` starting at column 0, and spaces after it.
fn assert_row(buf: &Buffer, row: u16, text: &str) {
    let n = text.chars().count() as u16;
    assert_eq!(cols(buf, row, n), text, "row {row}");
    assert!(
        cols(buf, row, WIDTH)
            .chars()
            .skip(n as usize)
            .all(|c| c == ' '),
        "row {row} must be blank after {text:?}, is {:?}",
        cols(buf, row, WIDTH)
    );
}

/// The colours of the text where nothing else applies, as a style.
fn base_style() -> Style {
    let base = EditorTheme::default().base_style();
    Style::default()
        .fg(base.fg.unwrap_or(Color::Reset))
        .bg(base.bg.unwrap_or(Color::Reset))
}

/// The colours of the cell in column `col` of row `row`, as a style.
fn style_at(buf: &Buffer, row: u16, col: u16) -> Style {
    Style::default()
        .fg(fg_at(buf, row, col))
        .bg(bg_at(buf, row, col))
}

/// Presses the left mouse button in column `col` of row `row` of the editor.
#[cfg(feature = "mouse-support")]
fn click(state: &mut EditorState, row: u16, col: u16) {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area().x + col,
        row: area().y + row,
        modifiers: KeyModifiers::NONE,
    };
    EditorEventHandler::default().on_mouse_event(event, state);
}

fn press(state: &mut EditorState, c: char) {
    let mut handler = EditorEventHandler::vim_mode();
    handler.on_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE), state);
}

// AC1: a tab advances to the next multiple of the tab width.

#[test]
fn ac1_tab_advances_to_next_multiple_of_four() {
    let mut state = state_of("a\tb\nab\tc\nabc\td\nabcd\te");
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 4), "b");
    assert_eq!(at(&buf, 1, 4), "c");
    assert_eq!(at(&buf, 2, 4), "d");
    assert_eq!(at(&buf, 3, 8), "e");
}

#[test]
fn ac1_tab_fills_the_columns_up_to_its_stop_with_blanks() {
    let mut state = state_of("ab\tc");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "ab  c");
}

#[test]
fn ac1_tab_after_a_stop_takes_a_whole_width() {
    let mut state = state_of("abcd\te");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "abcd    e");
}

// AC2: the width is the `tab_width` option.

#[test]
fn ac2_width_eight_moves_the_stops() {
    let mut state = state_of("a\tb");
    let buf = render(&mut state, 8);
    assert_eq!(at(&buf, 0, 8), "b");
}

#[test]
fn ac2_width_two_moves_the_stops() {
    let mut state = state_of("a\tb\nab\tc");
    let buf = render(&mut state, 2);
    assert_eq!(at(&buf, 0, 2), "b");
    assert_eq!(at(&buf, 1, 4), "c");
}

// AC3: the offset counts screen columns.

#[test]
fn ac3_tab_and_space_indented_lines_align_at_every_offset() {
    for offset in 1..=4usize {
        let mut state = state_of("\tfoo\n    foo");
        // The cursor sits on the first `f` of the tab line, at column 4.
        state.cursor = Index2::new(0, 1);
        state.set_viewport_offset(offset, 0);
        let buf = render(&mut state, 4);
        let expected = format!("{}foo", " ".repeat(4 - offset));
        assert_row(&buf, 0, &expected);
        assert_row(&buf, 1, &expected);
        assert_eq!(state.viewport_offset().0, offset, "offset must survive");
    }
}

// AC4: wide characters count two columns of offset.

#[test]
fn ac4_offset_two_starts_at_the_second_wide_character() {
    let mut state = state_of("日本語x");
    state.cursor = Index2::new(0, 1);
    state.set_viewport_offset(2, 0);
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 0), "本");
    assert_eq!(at(&buf, 0, 2), "語");
    assert_eq!(at(&buf, 0, 4), "x");
    assert_eq!(state.viewport_offset().0, 2);
}

#[test]
fn ac4_offset_four_starts_at_the_third_wide_character() {
    let mut state = state_of("日本語x");
    state.cursor = Index2::new(0, 2);
    state.set_viewport_offset(4, 0);
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 0), "語");
    assert_eq!(at(&buf, 0, 2), "x");
    assert_eq!(state.viewport_offset().0, 4);
}

// AC5: the view scrolls so that the cursor's cell is visible; the offset is in columns.

/// Asserts that the cursor is drawn inside the view on character `ch`, at the column `col` of
/// the line, and that the offset is in screen columns.
fn assert_cursor_visible(state: &EditorState, buf: &Buffer, col: usize, ch: &str) {
    let x = state.viewport_offset().0;
    assert!(
        x <= col && col < x + WIDTH as usize,
        "cursor column {col} must be within the view at offset {x}"
    );
    let pos = state.cursor_screen_position().expect("cursor on screen");
    assert_eq!(pos, Position::new(area().x + (col - x) as u16, area().y));
    assert_eq!(buf[(pos.x, pos.y)].symbol(), ch);
}

#[test]
fn ac5_cursor_at_end_of_wide_line_is_visible() {
    let mut state = state_of(&"日".repeat(300));
    state.cursor = Index2::new(0, 299);
    let buf = render(&mut state, 4);
    // The cursor's cell spans columns 598 and 599: the view ends right after it.
    assert_eq!(state.viewport_offset().0, 580);
    assert_cursor_visible(&state, &buf, 598, "日");
}

#[test]
fn ac5_cursor_at_end_of_tab_line_is_visible() {
    let mut state = state_of(&format!("{}Z", "\t".repeat(30)));
    state.cursor = Index2::new(0, 30);
    let buf = render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 101);
    assert_cursor_visible(&state, &buf, 120, "Z");
}

#[test]
fn ac5_cursor_at_end_of_control_line_is_visible() {
    let mut state = state_of(&format!("{}Z", "\u{1b}".repeat(15)));
    state.cursor = Index2::new(0, 15);
    let buf = render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 11);
    assert_cursor_visible(&state, &buf, 30, "Z");
}

#[test]
fn ac5_cursor_moving_back_scrolls_left_in_columns() {
    let mut state = state_of(&format!("{}Z", "\t".repeat(30)));
    state.cursor = Index2::new(0, 30);
    render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 101);
    state.cursor = Index2::new(0, 10);
    let buf = render(&mut state, 4);
    // Character 10 is a tab starting at column 40: the view now starts there.
    assert_eq!(state.viewport_offset().0, 40);
    assert_cursor_visible(&state, &buf, 40, " ");
}

#[test]
fn ac5_cursor_moving_back_on_a_wide_line_scrolls_left_in_columns() {
    let mut state = state_of(&"日".repeat(300));
    state.cursor = Index2::new(0, 299);
    render(&mut state, 4);
    state.cursor = Index2::new(0, 100);
    let buf = render(&mut state, 4);
    // Character 100 starts at column 200.
    assert_eq!(state.viewport_offset().0, 200);
    assert_cursor_visible(&state, &buf, 200, "日");
}

#[test]
fn ac5_cursor_moving_back_on_a_control_line_scrolls_left_in_columns() {
    let mut state = state_of(&format!("{}Z", "\u{1b}".repeat(30)));
    state.cursor = Index2::new(0, 30);
    render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 41);
    state.cursor = Index2::new(0, 5);
    let buf = render(&mut state, 4);
    // Character 5 is drawn as `^[` from column 10.
    assert_eq!(state.viewport_offset().0, 10);
    assert_cursor_visible(&state, &buf, 10, "^");
    assert_eq!(at(&buf, 0, 1), "[");
}

#[test]
fn ac5_cursor_on_a_tab_at_the_right_edge_shows_the_whole_tab() {
    // With `tab_width` 8 the tab after 17 letters spans columns 17 to 23, past the view.
    let mut state = state_of("abcdefghijklmnopq\tZ");
    state.cursor = Index2::new(0, 17);
    state.add_highlight(Highlight::new(
        Index2::new(0, 17),
        Index2::new(0, 17),
        Style::default().bg(Color::Blue),
    ));
    let buf = render(&mut state, 8);
    assert_eq!(state.viewport_offset().0, 4);
    assert_cursor_visible(&state, &buf, 17, " ");
    // Every other column of the tab is visible too, the last one in the view's last column.
    for col in 14..WIDTH {
        assert_eq!(bg_at(&buf, 0, col), Color::Blue, "col {col}");
    }
}

// AC6: cursor_screen_position is the column where the character is drawn.

#[test]
fn ac6_cursor_after_a_tab() {
    let mut state = state_of("ab\tc");
    state.cursor = Index2::new(0, 3);
    render(&mut state, 4);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 4, area().y))
    );
}

#[test]
fn ac6_cursor_after_a_wide_character() {
    let mut state = state_of("日本x");
    state.cursor = Index2::new(0, 2);
    render(&mut state, 4);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 4, area().y))
    );
}

#[test]
fn ac6_cursor_after_a_control_character() {
    let mut state = state_of("a\u{1b}b");
    state.cursor = Index2::new(0, 2);
    render(&mut state, 4);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 3, area().y))
    );
}

// AC7: control characters in caret notation.

#[test]
fn ac7_escape_is_drawn_as_caret_bracket() {
    let mut state = state_of("a\u{1b}b");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "a^[b");
    assert_eq!(at(&buf, 0, 3), "b");
}

#[test]
fn ac7_carriage_return_is_drawn_as_caret_m() {
    let mut state = state_of("a\rb");
    assert_eq!(state.lines.len(), 1, "a lone CR must not split the line");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "a^Mb");
}

#[test]
fn ac7_control_a_is_drawn_as_caret_a() {
    let mut state = state_of("a\u{1}b");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "a^Ab");
}

// AC8: caret notation on syntax-highlighted lines keeps the syntax colours.

#[test]
fn ac8_caret_notation_with_syntax_highlighting() {
    let highlighter = || SyntaxHighlighter::new("dracula", "rs").ok();
    assert!(highlighter().is_some());
    let mut plain = state_of("let x = 1;");
    let reference = render_full(&mut plain, 4, false, highlighter());
    let mut state = state_of("let x = \u{1b}1;");
    let buf = render_full(&mut state, 4, false, highlighter());
    assert_row(&buf, 0, "let x = ^[1;");
    // `let` and the `1` (shifted by two columns) keep the colours of the plain line.
    for col in 0..3 {
        assert_eq!(fg_at(&buf, 0, col), fg_at(&reference, 0, col), "col {col}");
    }
    assert_eq!(fg_at(&buf, 0, 10), fg_at(&reference, 0, 8));
    assert_eq!(fg_at(&buf, 0, 11), fg_at(&reference, 0, 9));
    assert_ne!(
        fg_at(&buf, 0, 0),
        fg_at(&buf, 0, 10),
        "keyword and number must differ, or the check proves nothing"
    );
}

#[test]
fn ac8_c1_notation_with_syntax_highlighting() {
    let highlighter = || SyntaxHighlighter::new("dracula", "rs").ok();
    let mut plain = state_of("let x = 1;");
    let reference = render_full(&mut plain, 4, false, highlighter());
    let mut state = state_of("let x = \u{80}1;");
    let buf = render_full(&mut state, 4, false, highlighter());
    assert_row(&buf, 0, "let x = <80>1;");
    // `let` and the `1` (shifted by four columns) keep the colours of the plain line.
    for col in 0..3 {
        assert_eq!(fg_at(&buf, 0, col), fg_at(&reference, 0, col), "col {col}");
    }
    assert_eq!(fg_at(&buf, 0, 12), fg_at(&reference, 0, 8));
    assert_eq!(fg_at(&buf, 0, 13), fg_at(&reference, 0, 9));
    assert_ne!(fg_at(&buf, 0, 0), fg_at(&buf, 0, 12));
}

// AC9: degenerate widths and lines.

#[test]
fn ac9_tab_width_one_draws_each_tab_in_one_column() {
    let mut state = state_of("a\tb");
    let buf = render(&mut state, 1);
    assert_eq!(at(&buf, 0, 2), "b");
}

#[test]
fn ac9_line_of_tabs_and_controls_with_width_one_does_not_hang() {
    let mut state = state_of("\t\u{1b}\t\u{1}\t\t\t\t\t\u{7f}\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t");
    state.cursor = Index2::new(0, 22);
    let buf = render(&mut state, 1);
    // Character 22 is a tab starting at column 25, after 19 tabs and three notations.
    assert_eq!(state.viewport_offset().0, 6);
    assert_cursor_visible(&state, &buf, 25, " ");
}

#[test]
fn ac9_mixed_line_with_width_one_is_drawn() {
    let mut state = state_of("\t\u{1b}\t\u{1}\t\u{7f}x");
    let buf = render(&mut state, 1);
    assert_row(&buf, 0, " ^[ ^A ^?x");
}

#[test]
fn ac9_tab_width_zero_draws_a_tab_as_nothing_as_before() {
    let mut state = state_of("a\tb\n\t\t");
    state.cursor = Index2::new(0, 2);
    let buf = render(&mut state, 0);
    assert_row(&buf, 0, "ab");
    assert_row(&buf, 1, "");
}

#[test]
fn ac9_line_of_only_tabs_does_not_hang() {
    let mut state = state_of(&"\t".repeat(50));
    state.cursor = Index2::new(0, 49);
    let buf = render(&mut state, 4);
    assert!(state.cursor_screen_position().is_some());
    assert_row(&buf, 0, "");
}

#[test]
fn ac9_line_of_only_controls_does_not_hang() {
    let mut state = state_of(&"\u{1b}".repeat(50));
    state.cursor = Index2::new(0, 49);
    render(&mut state, 4);
    let pos = state.cursor_screen_position().expect("cursor on screen");
    assert!(area().contains(pos));
}

#[test]
fn ac9_trailing_tab_is_drawn_as_spaces_up_to_its_stop() {
    let mut state = state_of("ab\t");
    state.cursor = Index2::new(0, 0);
    state.add_highlight(Highlight::new(
        Index2::new(0, 2),
        Index2::new(0, 2),
        Style::default().bg(Color::Blue),
    ));
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "ab");
    // The tab draws columns 2 and 3, up to its stop, and nothing after.
    assert_ne!(bg_at(&buf, 0, 1), Color::Blue);
    assert_eq!(bg_at(&buf, 0, 2), Color::Blue);
    assert_eq!(bg_at(&buf, 0, 3), Color::Blue);
    assert_ne!(bg_at(&buf, 0, 4), Color::Blue);
    // The tab is a character of the line: the cursor can stand on it, in column 2.
    state.cursor = Index2::new(0, 2);
    state.mode = edtui::EditorMode::Insert;
    render(&mut state, 4);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 2, area().y))
    );
}

// AC10: without tabs, wide or control characters nothing changes.

#[test]
fn ac10_plain_line_drawn_as_before() {
    let line: String = (0..300).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    let mut state = state_of(&format!("{line}\nshort"));
    state.cursor = Index2::new(0, 50);
    let buf = render(&mut state, 4);
    let x = state.viewport_offset().0;
    // The offset the fork produced before this story.
    assert_eq!(x, 31);
    let expected: String = line.chars().skip(x).take(WIDTH as usize).collect();
    assert_row(&buf, 0, &expected);
    assert_row(&buf, 1, "");
}

#[test]
fn ac10_plain_line_with_wrapping_drawn_as_before() {
    let mut state = state_of("hello world, this is a plain line that wraps");
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 0, "hello world, this is");
    assert_row(&buf, 1, " a plain line that w");
    assert_row(&buf, 2, "raps");
}

// AC11: C0 controls and DEL in caret notation.

#[test]
fn ac11_every_c0_control_except_tab_and_newline_is_caret_notation() {
    // U+000A is a line break, not a character of a line, so it is not drawn this way.
    for code in (0u32..0x20).filter(|c| *c != 9 && *c != 0xA) {
        let ch = char::from_u32(code).unwrap();
        let mut state = state_of(&format!("a{ch}b"));
        assert_eq!(state.lines.len(), 1, "U+{code:04X} must not split the line");
        let buf = render(&mut state, 4);
        let caret = (b'@' + code as u8) as char;
        assert_row(&buf, 0, &format!("a^{caret}b"));
    }
}

#[test]
fn ac11_del_is_caret_question_mark() {
    let mut state = state_of("a\u{7f}b");
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "a^?b");
}

// AC12: C1 controls as <hex>.

#[test]
fn ac12_every_c1_control_is_its_code_in_angle_brackets() {
    for code in 0x80u32..=0x9f {
        let ch = char::from_u32(code).unwrap();
        let mut state = state_of(&format!("a{ch}b"));
        let buf = render(&mut state, 4);
        assert_row(&buf, 0, &format!("a<{code:02x}>b"));
        assert_eq!(at(&buf, 0, 5), "b", "U+{code:04X} takes four columns");
    }
}

// AC13: a wide character cut by the left edge is blank.

#[test]
fn ac13_wide_character_cut_by_left_edge_shows_a_blank() {
    let mut state = state_of("日本x\nabcdx");
    state.cursor = Index2::new(0, 1);
    state.set_viewport_offset(1, 0);
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 0), " ");
    assert_eq!(at(&buf, 0, 1), "本");
    assert_eq!(at(&buf, 0, 3), "x");
    // The next line shows the same columns.
    assert_eq!(at(&buf, 1, 3), "x");
    assert_eq!(state.viewport_offset().0, 1);
    assert_eq!(style_at(&buf, 0, 0), base_style());
}

#[test]
fn ac13_second_wide_character_cut_by_left_edge_shows_a_blank() {
    let mut state = state_of("日本語x\nabcdefgx");
    state.cursor = Index2::new(0, 3);
    state.set_viewport_offset(3, 0);
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 0), " ");
    assert_eq!(style_at(&buf, 0, 0), base_style());
    assert_eq!(at(&buf, 0, 1), "語");
    assert_eq!(at(&buf, 0, 3), "x");
    assert_eq!(at(&buf, 1, 3), "g");
    assert_eq!(state.viewport_offset().0, 3);
}

// AC14: highlights and selections style every column of a tab; wrapping measures from line start.

#[test]
fn ac14_highlight_over_a_tab_styles_all_its_columns() {
    let mut state = state_of("a\tb");
    state.add_highlight(Highlight::new(
        Index2::new(0, 1),
        Index2::new(0, 1),
        Style::default().bg(Color::Blue),
    ));
    let buf = render(&mut state, 4);
    assert_ne!(bg_at(&buf, 0, 0), Color::Blue);
    for col in 1..4 {
        assert_eq!(bg_at(&buf, 0, col), Color::Blue, "col {col}");
    }
    assert_ne!(bg_at(&buf, 0, 4), Color::Blue);
}

#[test]
fn ac14_selection_over_a_tab_styles_all_its_columns() {
    let mut state = state_of("ab\tc");
    state.cursor = Index2::new(0, 2);
    press(&mut state, 'v');
    let buf = render(&mut state, 4);
    assert_ne!(bg_at(&buf, 0, 1), Color::Green);
    // Column 2 holds the cursor; column 3 is the rest of the selected tab.
    assert_eq!(bg_at(&buf, 0, 2), Color::Red);
    assert_eq!(bg_at(&buf, 0, 3), Color::Green);
    assert_eq!(at(&buf, 0, 4), "c");
    assert_ne!(bg_at(&buf, 0, 4), Color::Green);
}

#[test]
fn ac14_wrapping_measures_tab_stops_from_the_start_of_the_line() {
    // With `tab_width` 8 and 20 columns, the tab after 22 letters is on the second row, from
    // line column 22 to its stop at 24: `k` is in the row's column 4, not 8.
    let mut state = state_of("abcdefghijklmnopqrstuv\tk");
    let buf = render_opts(&mut state, 8, true);
    assert_row(&buf, 0, "abcdefghijklmnopqrst");
    assert_row(&buf, 1, "uv  k");
}

#[test]
fn ac14_tab_across_a_wrap_boundary_reaches_its_stop_on_the_next_row() {
    // The tab after 18 letters runs from line column 18 to 24: two columns on the first row,
    // four on the second.
    let mut state = state_of("abcdefghijklmnopqr\tk");
    state.add_highlight(Highlight::new(
        Index2::new(0, 18),
        Index2::new(0, 18),
        Style::default().bg(Color::Blue),
    ));
    let buf = render_opts(&mut state, 8, true);
    assert_row(&buf, 0, "abcdefghijklmnopqr");
    assert_row(&buf, 1, "    k");
    assert_ne!(bg_at(&buf, 0, 17), Color::Blue);
    assert_eq!(bg_at(&buf, 0, 18), Color::Blue);
    assert_eq!(bg_at(&buf, 0, 19), Color::Blue);
    for col in 0..4 {
        assert_eq!(bg_at(&buf, 1, col), Color::Blue, "row 1 col {col}");
    }
    assert_ne!(bg_at(&buf, 1, 4), Color::Blue);
}

#[test]
fn ac14_highlight_over_a_tab_with_wrapping_styles_all_its_columns() {
    let mut state = state_of("abcdefghijklmnopqrstuv\tk");
    state.add_highlight(Highlight::new(
        Index2::new(0, 22),
        Index2::new(0, 22),
        Style::default().bg(Color::Blue),
    ));
    let buf = render_opts(&mut state, 8, true);
    assert_ne!(bg_at(&buf, 1, 1), Color::Blue);
    assert_eq!(bg_at(&buf, 1, 2), Color::Blue);
    assert_eq!(bg_at(&buf, 1, 3), Color::Blue);
    assert_ne!(bg_at(&buf, 1, 4), Color::Blue);
}

// A click selects the character drawn in the clicked column.

#[cfg(feature = "mouse-support")]
#[test]
fn ac1_click_after_a_tab_selects_the_character_drawn_there() {
    let mut state = state_of("\tbar");
    render(&mut state, 4);
    click(&mut state, 0, 4);
    assert_eq!(state.cursor, Index2::new(0, 1));
    click(&mut state, 0, 2);
    assert_eq!(
        state.cursor,
        Index2::new(0, 0),
        "a click inside the tab selects it"
    );
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac3_click_on_a_scrolled_line_counts_the_offset_in_columns() {
    let mut state = state_of("日本語x");
    state.cursor = Index2::new(0, 1);
    state.set_viewport_offset(2, 0);
    let buf = render(&mut state, 4);
    assert_eq!(at(&buf, 0, 2), "語");
    click(&mut state, 0, 2);
    assert_eq!(state.cursor, Index2::new(0, 2));
    click(&mut state, 0, 1);
    assert_eq!(state.cursor, Index2::new(0, 1), "second column of `本`");
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac7_click_after_caret_notation_selects_the_character_drawn_there() {
    let mut state = state_of("a\u{1b}bc");
    render(&mut state, 4);
    click(&mut state, 0, 3);
    assert_eq!(state.cursor, Index2::new(0, 2));
    click(&mut state, 0, 2);
    assert_eq!(state.cursor, Index2::new(0, 1));
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac12_click_on_wrapped_c1_notation_selects_it() {
    let mut state = state_of("a\u{80}bc");
    render_opts(&mut state, 4, true);
    click(&mut state, 0, 2);
    assert_eq!(state.cursor, Index2::new(0, 1));
    click(&mut state, 0, 5);
    assert_eq!(state.cursor, Index2::new(0, 2));
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac14_click_on_wrapped_line_measures_tab_stops_from_the_start_of_the_line() {
    let mut state = state_of("abcdefghijklmnopqr\tk");
    render_opts(&mut state, 8, true);
    click(&mut state, 1, 4);
    assert_eq!(state.cursor, Index2::new(0, 19));
    click(&mut state, 1, 2);
    assert_eq!(
        state.cursor,
        Index2::new(0, 18),
        "the tab's columns on the second row"
    );
}

// AC15: a notation cut by the left edge shows the part right of the edge.

#[test]
fn ac15_caret_notation_cut_by_left_edge_shows_its_right_part() {
    let mut state = state_of("\u{1b}xy\nabx");
    state.cursor = Index2::new(0, 1);
    state.set_viewport_offset(1, 0);
    let buf = render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 1);
    assert_row(&buf, 0, "[xy");
    // The next character keeps its column, as in the line below.
    assert_eq!(at(&buf, 0, 1), "x");
    assert_eq!(at(&buf, 1, 1), "x");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 1, area().y))
    );
}

#[test]
fn ac15_hex_notation_cut_by_left_edge_shows_its_right_part() {
    // The edge one column into `<9b>` leaves `9b>`, the notation's part right of the edge.
    let mut state = state_of("\u{9b}xy\nabcdx");
    state.cursor = Index2::new(0, 1);
    state.set_viewport_offset(1, 0);
    let buf = render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 1);
    assert_row(&buf, 0, "9b>xy");
    // The next character keeps its column, as in the line below.
    assert_eq!(at(&buf, 0, 3), "x");
    assert_eq!(at(&buf, 1, 3), "x");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 3, area().y))
    );
}

#[test]
fn ac15_hex_notation_cut_at_each_offset_shows_its_right_part() {
    for (offset, text) in [(1, "9b>xy"), (2, "b>xy"), (3, ">xy")] {
        let mut state = state_of("\u{9b}xy\nabcdx");
        state.cursor = Index2::new(0, 1);
        state.set_viewport_offset(offset, 0);
        let buf = render(&mut state, 4);
        assert_eq!(state.viewport_offset().0, offset);
        assert_row(&buf, 0, text);
        // The next character keeps its column, as in the line below.
        let x = 4 - offset as u16;
        assert_eq!(at(&buf, 0, x), "x", "offset {offset}");
        assert_eq!(at(&buf, 1, x), "x", "offset {offset}");
        assert_eq!(
            state.cursor_screen_position(),
            Some(Position::new(area().x + x, area().y)),
            "offset {offset}"
        );
    }
}

#[test]
fn ac15_highlight_over_a_cut_notation_styles_its_visible_part() {
    let mut state = state_of("\u{9b}xy");
    state.cursor = Index2::new(0, 2);
    state.add_highlight(Highlight::new(
        Index2::new(0, 0),
        Index2::new(0, 0),
        Style::default().bg(Color::Blue),
    ));
    state.set_viewport_offset(2, 0);
    let buf = render(&mut state, 4);
    assert_row(&buf, 0, "b>xy");
    assert_eq!(bg_at(&buf, 0, 0), Color::Blue);
    assert_eq!(bg_at(&buf, 0, 1), Color::Blue);
    assert_ne!(bg_at(&buf, 0, 2), Color::Blue);
}

#[test]
fn ac15_selection_over_a_cut_notation_styles_its_visible_part() {
    // The selection runs from the notation to `x`, where the cursor is.
    let mut state = state_of("\u{9b}xy");
    press(&mut state, 'v');
    press(&mut state, 'l');
    assert_eq!(state.cursor, Index2::new(0, 1));
    state.set_viewport_offset(2, 0);
    let buf = render(&mut state, 4);
    assert_eq!(state.viewport_offset().0, 2);
    assert_row(&buf, 0, "b>xy");
    assert_eq!(bg_at(&buf, 0, 0), Color::Green);
    assert_eq!(bg_at(&buf, 0, 1), Color::Green);
    assert_eq!(bg_at(&buf, 0, 2), Color::Red);
    assert_ne!(bg_at(&buf, 0, 3), Color::Green);
}

// AC16: with wrapping on, a notation is never split across rows.

fn letters(n: usize) -> String {
    "a".repeat(n)
}

#[test]
fn ac16_caret_notation_that_does_not_fit_starts_the_next_row() {
    let mut state = state_of(&format!("{}\u{1b}b", letters(19)));
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 0, &letters(19));
    assert_row(&buf, 1, "^[b");
}

#[test]
fn ac16_hex_notation_that_does_not_fit_starts_the_next_row() {
    let mut state = state_of(&format!("{}\u{9b}b", letters(18)));
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 0, &letters(18));
    assert_row(&buf, 1, "<9b>b");
}

#[test]
fn ac16_notation_that_fits_exactly_stays_on_its_row() {
    let mut state = state_of(&format!("{}\u{1b}b\n{}\u{9b}b", letters(18), letters(16)));
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 0, &format!("{}^[", letters(18)));
    assert_row(&buf, 1, "b");
    assert_row(&buf, 2, &format!("{}<9b>", letters(16)));
    assert_row(&buf, 3, "b");
}

#[test]
fn ac16_cursor_on_and_after_a_moved_caret_notation() {
    let mut state = state_of(&format!("{}\u{1b}b", letters(19)));
    state.cursor = Index2::new(0, 19);
    render_opts(&mut state, 4, true);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x, area().y + 1)),
        "on the notation"
    );
    state.cursor = Index2::new(0, 20);
    render_opts(&mut state, 4, true);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 2, area().y + 1)),
        "after the notation"
    );
}

#[test]
fn ac16_cursor_on_and_after_a_moved_hex_notation() {
    let mut state = state_of(&format!("{}\u{9b}b", letters(18)));
    state.cursor = Index2::new(0, 18);
    render_opts(&mut state, 4, true);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x, area().y + 1)),
        "on the notation"
    );
    state.cursor = Index2::new(0, 19);
    render_opts(&mut state, 4, true);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 4, area().y + 1)),
        "after the notation"
    );
}

#[test]
fn ac16_highlight_over_a_moved_notation_styles_it_on_the_next_row() {
    let mut state = state_of(&format!("{}\u{1b}b\n{}\u{9b}b", letters(19), letters(18)));
    for (row, col) in [(0, 19), (1, 18)] {
        state.add_highlight(Highlight::new(
            Index2::new(row, col),
            Index2::new(row, col),
            Style::default().bg(Color::Blue),
        ));
    }
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 1, "^[b");
    assert_row(&buf, 3, "<9b>b");
    // The blank tail of the row the notation left is not styled.
    assert_ne!(bg_at(&buf, 0, 19), Color::Blue);
    assert_ne!(bg_at(&buf, 2, 18), Color::Blue);
    assert_ne!(bg_at(&buf, 2, 19), Color::Blue);
    for (row, width) in [(1, 2), (3, 4)] {
        for col in 0..width {
            assert_eq!(bg_at(&buf, row, col), Color::Blue, "row {row} col {col}");
        }
        assert_ne!(bg_at(&buf, row, width), Color::Blue, "row {row}");
    }
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac16_click_on_a_moved_notation_selects_it() {
    let mut state = state_of(&format!("{}\u{9b}b", letters(18)));
    render_opts(&mut state, 4, true);
    for col in 0..4 {
        click(&mut state, 1, col);
        assert_eq!(state.cursor, Index2::new(0, 18), "row 1 col {col}");
    }
    click(&mut state, 1, 4);
    assert_eq!(state.cursor, Index2::new(0, 19));
    click(&mut state, 0, 19);
    assert_eq!(
        state.cursor,
        Index2::new(0, 18),
        "past the end of the first row: the first character of the next"
    );
}

#[test]
fn ac16_moved_notation_counts_its_rows_when_scrolling() {
    // The first line takes three rows, `a`s / `^[` and `b`s / one `b`, so with the cursor on
    // the fifth line of a six-row view the first line scrolls out of view.
    let first = format!("{}\u{1b}{}", letters(19), "b".repeat(19));
    let mut state = state_of(&format!("{first}\n1\n2\n3\n4"));
    let buf = render_opts(&mut state, 4, true);
    assert_row(&buf, 0, &letters(19));
    assert_row(&buf, 1, &format!("^[{}", "b".repeat(18)));
    assert_row(&buf, 2, "b");
    assert_row(&buf, 3, "1");

    state.cursor = Index2::new(4, 0);
    let buf = render_opts(&mut state, 4, true);
    assert_eq!(state.viewport_offset().1, 1);
    assert_row(&buf, 0, "1");
    assert_row(&buf, 3, "4");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x, area().y + 3))
    );
}

/// Draws with wrapping on in a view `width` columns wide at the same place as [`area`].
fn render_narrow(state: &mut EditorState, width: u16) -> Buffer {
    render_narrow_tab(state, width, 4)
}

/// Draws as [`render_narrow`] with the given tab width.
fn render_narrow_tab(state: &mut EditorState, width: u16, tab_width: usize) -> Buffer {
    let narrow = Rect::new(area().x, area().y, width, HEIGHT);
    let theme = EditorTheme::default()
        .hide_status_line()
        .cursor_style(Style::default().bg(Color::Red));
    let mut buf = Buffer::empty(narrow);
    EditorView::new(state)
        .theme(theme)
        .wrap(true)
        .tab_width(tab_width)
        .line_numbers(LineNumbers::None)
        .render(narrow, &mut buf);
    buf
}

#[test]
fn ac16_notation_wider_than_the_view_starts_a_row_and_continues_on_the_next() {
    // A four-column notation cannot fit in a three-column view: it starts the next row, as
    // one that does not fit in the columns left would, and goes on to the following row.
    let mut state = state_of("a\u{9b}b");
    state.cursor = Index2::new(0, 1);
    let buf = render_narrow(&mut state, 3);
    assert_eq!(cols(&buf, 0, 3), "a  ");
    assert_eq!(cols(&buf, 1, 3), "<9b");
    assert_eq!(cols(&buf, 2, 3), ">b ");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x, area().y + 1))
    );
    state.cursor = Index2::new(0, 2);
    render_narrow(&mut state, 3);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 1, area().y + 2))
    );
}

#[test]
fn ac16_notation_in_a_one_column_view_does_not_hang() {
    let mut state = state_of("\u{9b}\u{1b}");
    state.cursor = Index2::new(0, 1);
    let buf = render_narrow(&mut state, 1);
    let column: String = (0..HEIGHT).map(|row| at(&buf, row, 0)).collect();
    assert_eq!(column, "<9b>^[");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x, area().y + 4))
    );
}

#[cfg(feature = "mouse-support")]
#[test]
fn ac16_click_on_a_notation_wider_than_the_view() {
    let mut state = state_of("a\u{9b}b");
    render_narrow(&mut state, 3);
    click(&mut state, 1, 1);
    assert_eq!(state.cursor, Index2::new(0, 1));
    click(&mut state, 2, 0);
    assert_eq!(state.cursor, Index2::new(0, 1));
    click(&mut state, 2, 1);
    assert_eq!(state.cursor, Index2::new(0, 2));
}

#[test]
fn ac16_tab_wider_than_the_view_continues_on_the_following_rows() {
    // With `tab_width` 8 the tab runs from column 1 to 8 of the line: two blanks on the first
    // three-column row, three on the second, two on the third, then `b`.
    let mut state = state_of("a\tb");
    state.cursor = Index2::new(0, 1);
    let buf = render_narrow_tab(&mut state, 3, 8);
    assert_eq!(cols(&buf, 0, 3), "a  ");
    assert_eq!(cols(&buf, 1, 3), "   ");
    assert_eq!(cols(&buf, 2, 3), "  b");
    assert_eq!(at(&buf, 3, 0), " ");
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 1, area().y)),
        "on the tab"
    );
    state.cursor = Index2::new(0, 2);
    render_narrow_tab(&mut state, 3, 8);
    assert_eq!(
        state.cursor_screen_position(),
        Some(Position::new(area().x + 2, area().y + 2)),
        "after the tab"
    );
}
