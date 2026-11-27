//! Syntax colours and tab stops together (stories S008 and S009).
//!
//! With stateful syntax highlighting on, the foreground colour of every screen column a tab
//! occupies, and of the characters after it, equals what one sequential syntect pass gives for
//! that character, placed at its tab-stop column. The tests use only the public API.
#![cfg(feature = "syntax-highlighting")]

use edtui::syntect::{
    easy::HighlightLines, highlighting::Theme, parsing::SyntaxReference, util::LinesWithEndings,
};
use edtui::{
    EditorState, EditorTheme, EditorView, LineNumbers, Lines, SyntaxHighlighter, SYNTAX_SET,
    THEME_SET,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

const WIDTH: u16 = 24;
const THEME_NAME: &str = "dracula";

const RUST: &str = "fn main() {\n\tlet a = 1;\n\t/*\tcomment\n\t\tinner\tmore\n*\t*/\n\tlet b = 2;\n\tlet s = \"x\ty\n\tz\tw\";\n\tlet c = 3;\n}\n";
const PYTHON: &str = "def f():\n\tx = 1\n\ts = \"\"\"a\tb\n\t\tc\td\n\t\"\"\"\n\ty = 2\n";

fn syntax(ext: &str) -> SyntaxReference {
    SYNTAX_SET.find_syntax_by_extension(ext).unwrap().clone()
}

fn theme() -> Theme {
    THEME_SET.themes.get(THEME_NAME).unwrap().clone()
}

/// The colour of every character of every line of `text` in one sequential syntect pass.
fn reference(text: &str, ext: &str) -> Vec<Vec<Color>> {
    let theme = theme();
    let mut pass = HighlightLines::new(&syntax(ext), &theme);
    LinesWithEndings::from(text)
        .map(|line| {
            let mut colors = Vec::new();
            for (style, piece) in pass.highlight_line(line, &SYNTAX_SET).unwrap() {
                let fg = style.foreground;
                let chars = piece.chars().filter(|&c| c != '\n');
                colors.extend(chars.map(|_| Color::Rgb(fg.r, fg.g, fg.b)));
            }
            colors
        })
        .collect()
}

/// The expected colour of each screen column of `line`: a tab takes the columns up to the next
/// multiple of `tab_width` in the colour of the tab, other characters (all one column wide here)
/// theirs.
fn column_colors(line: &str, colors: &[Color], tab_width: usize) -> Vec<Color> {
    let mut columns = Vec::new();
    for (ch, &color) in line.chars().zip(colors) {
        let width = if ch == '\t' {
            tab_width - columns.len() % tab_width
        } else {
            1
        };
        columns.extend(std::iter::repeat_n(color, width));
    }
    columns
}

/// Draws `text` with stateful highlighting, `tab_width`, and the view scrolled `offset` columns
/// to the right (free horizontal scroll), and checks every column of every line that shows text.
fn check(text: &str, ext: &str, tab_width: usize, offset: usize) {
    let reference = reference(text, ext);
    let lines: Vec<&str> = text.lines().collect();
    let height = lines.len() as u16;
    let mut state = EditorState::new(Lines::from(text));
    state.set_viewport_offset(offset, 0);
    let area = Rect::new(0, 0, WIDTH, height);
    let mut buf = Buffer::empty(area);
    let theme = EditorTheme::default()
        .cursor_style(Style::default())
        .hide_status_line();
    EditorView::new(&mut state)
        .theme(theme)
        .wrap(false)
        .free_hscroll(true)
        .tab_width(tab_width)
        .line_numbers(LineNumbers::None)
        .syntax_highlighter(Some(SyntaxHighlighter::new(THEME_NAME, ext).unwrap()))
        .render(area, &mut buf);

    for (row, line) in lines.iter().enumerate() {
        let expected = column_colors(line, &reference[row], tab_width);
        for x in 0..WIDTH as usize {
            let Some(&want) = expected.get(offset + x) else {
                break;
            };
            assert_eq!(
                buf[(x as u16, row as u16)].fg,
                want,
                "line {row} {line:?}, screen column {}, tab width {tab_width}, offset {offset}",
                offset + x
            );
        }
    }
}

/// Every offset from the left edge up to past the longest tab, so the edge cuts each tab at each
/// of its columns.
fn check_all_offsets(text: &str, ext: &str, tab_width: usize) {
    for offset in 0..=2 * tab_width + 3 {
        check(text, ext, tab_width, offset);
    }
}

#[test]
fn rust_colours_over_tab_stops_of_width_4() {
    check_all_offsets(RUST, "rs", 4);
}

#[test]
fn rust_colours_over_tab_stops_of_width_3() {
    check_all_offsets(RUST, "rs", 3);
}

#[test]
fn rust_colours_over_the_default_tab_width() {
    check(RUST, "rs", 2, 0);
}

#[test]
fn python_colours_over_tab_stops_of_width_4() {
    check_all_offsets(PYTHON, "py", 4);
}

#[test]
fn python_colours_over_tab_stops_of_width_3() {
    check_all_offsets(PYTHON, "py", 3);
}

#[test]
fn a_tab_inside_a_block_comment_is_coloured_as_comment() {
    // Guards the fixture: the tab of line 2 sits inside the comment, so its colour is the
    // comment colour, which differs from the colour of the code after the comment.
    let reference = reference(RUST, "rs");
    let comment = reference[2][3];
    assert_eq!(reference[3][0], comment);
    assert_ne!(reference[5][1], comment);
    check(RUST, "rs", 4, 0);
}
