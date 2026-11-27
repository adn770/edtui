//! Tests for story S009: stateful syntax highlighting with a line-state cache shared by clones.
//!
//! Every test renders through `EditorView` and reads the foreground colours from the buffer. The
//! expected colours come from one sequential syntect pass over the whole text (`reference`),
//! made with the same grammar and theme. edtui's default syntax set is syntect's "newlines" set,
//! whose grammars expect each line with its terminator (`LinesWithEndings`): without it a `//` or
//! `#` comment never ends and the next line is coloured as comment.
//! Counts of highlighted lines come from the test-only `highlighted_line_count`.

use crate::{
    helper::display_cell,
    syntect::{
        easy::HighlightLines, highlighting::Theme, parsing::SyntaxReference, util::LinesWithEndings,
    },
    EditorState, EditorTheme, EditorView, Index2, Lines, SyntaxHighlighter, SYNTAX_SET, THEME_SET,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

const WIDTH: u16 = 40;

fn syntax(ext: &str) -> SyntaxReference {
    SYNTAX_SET.find_syntax_by_extension(ext).unwrap().clone()
}

fn theme(name: &str) -> Theme {
    THEME_SET.themes.get(name).unwrap().clone()
}

fn rust() -> SyntaxHighlighter {
    SyntaxHighlighter::new("dracula", "rs").unwrap()
}

/// One sequential syntect pass over `text` from its first line: the colour of every character,
/// its line terminator excluded.
fn reference(text: &str, syntax: &SyntaxReference, theme: &Theme) -> Vec<Vec<Color>> {
    let mut pass = HighlightLines::new(syntax, theme);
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

fn rust_reference(text: &str) -> Vec<Vec<Color>> {
    reference(text, &syntax("rs"), &theme("dracula"))
}

/// An editor over some text, drawn `height` rows high with a hidden cursor and status line.
struct Pane {
    state: EditorState,
    height: u16,
}

impl Pane {
    fn new(text: &str, height: u16) -> Self {
        Self {
            state: EditorState::new(Lines::from(text)),
            height,
        }
    }

    /// Replaces the whole text, as an edit would, leaving the view where it is.
    fn set_text(&mut self, text: &str) {
        self.state.lines = Lines::from(text);
    }

    /// Puts line `top` on the first row of the view, with the cursor on it.
    fn scroll_to(&mut self, top: usize) {
        self.state.set_viewport_offset(0, top);
        self.state.cursor = Index2::new(top, 0);
    }

    /// Draws the pane with a clone of `highlighter`, as an `EditorView` takes its highlighter by
    /// value, so every render goes through a clone sharing `highlighter`'s cache.
    fn render(&mut self, highlighter: &SyntaxHighlighter) -> Buffer {
        let area = Rect::new(0, 0, WIDTH, self.height);
        let mut buf = Buffer::empty(area);
        let theme = EditorTheme::default()
            .cursor_style(Style::default())
            .hide_status_line();
        EditorView::new(&mut self.state)
            .theme(theme)
            .wrap(false)
            .syntax_highlighter(Some(highlighter.clone()))
            .render(area, &mut buf);
        buf
    }
}

fn color_at(buf: &Buffer, col: u16, row: u16) -> Color {
    buf[(col, row)].fg
}

/// The colours of the first `len` cells of a row.
fn row_colors(buf: &Buffer, row: u16, len: usize) -> Vec<Color> {
    (0..len as u16).map(|x| color_at(buf, x, row)).collect()
}

/// The colour of the first cell of each character of `line`, drawn on `row` from column 0;
/// a wide character takes two cells and a tab up to the next tab stop.
fn char_colors(buf: &Buffer, row: u16, line: &str) -> Vec<Color> {
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len())
        .map(|index| color_at(buf, display_cell(&chars, index, 4).0 as u16, row))
        .collect()
}

/// Asserts that rows `rows` of the view, which shows text lines from `top`, are coloured as the
/// sequential pass colours the corresponding lines.
fn assert_matches_reference(buf: &Buffer, text: &str, top: usize, rows: std::ops::Range<usize>) {
    assert_matches(buf, text, &rust_reference(text), top, rows);
}

/// Asserts that rows `rows` of the view, which shows text lines from `top`, have the colours
/// `expected` gives the corresponding lines of `text`.
fn assert_matches(
    buf: &Buffer,
    text: &str,
    expected: &[Vec<Color>],
    top: usize,
    rows: std::ops::Range<usize>,
) {
    let lines: Vec<&str> = text.lines().collect();
    for row in rows {
        assert_eq!(
            char_colors(buf, row as u16, lines[top + row]),
            expected[top + row],
            "colours of text line {} (view row {row})",
            top + row
        );
    }
}

/// `n` distinct code lines, so that any edit changes the hash of exactly its line.
fn code_lines(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("let v{i} = {i};")).collect()
}

fn join(lines: &[String]) -> String {
    lines.join("\n")
}

#[test]
fn ac1_syntax_highlighter_is_clone() {
    fn assert_clone<T: Clone>(_: &T) {}
    let highlighter = rust();
    assert_clone(&highlighter);
    let clone = highlighter.clone();
    let mut pane = Pane::new("let x = 1;", 2);
    let buf = pane.render(&clone);
    assert_eq!(buf[(0, 0)].symbol(), "l");
}

const BLOCK_COMMENT: &str = "/* first line\n   second line */\nlet x = 1;";

#[test]
fn ac2_lines_inside_a_block_comment_are_coloured_as_comment() {
    let reference = rust_reference(BLOCK_COMMENT);
    // The fixture is meaningful: the comment colour differs from the code colour.
    assert_ne!(reference[0][3], reference[2][0]);

    let buf = Pane::new(BLOCK_COMMENT, 3).render(&rust());
    let comment = color_at(&buf, 3, 0);
    for x in 3..13 {
        assert_eq!(color_at(&buf, x, 0), comment, "first line, column {x}");
    }
    for x in 3..14 {
        assert_eq!(color_at(&buf, x, 1), comment, "second line, column {x}");
    }
    assert_ne!(color_at(&buf, 0, 2), comment, "`let` on the third line");
}

#[test]
fn ac3_multiline_string_and_text_after_its_closing_quote() {
    let text = "let s = \"first line\nsecond line\"; let y = 1;\nlet z = 2;";
    let reference = rust_reference(text);
    // Fixture: string and keyword differ; `let` after the quote is a keyword again.
    assert_ne!(reference[0][9], reference[0][0]);
    assert_eq!(reference[1][14], reference[0][0]);

    let buf = Pane::new(text, 3).render(&rust());
    let string = color_at(&buf, 9, 0);
    for x in 0..11 {
        assert_eq!(color_at(&buf, x, 1), string, "second line, column {x}");
    }
    let keyword = color_at(&buf, 0, 0);
    assert_ne!(string, keyword);
    assert_eq!(
        color_at(&buf, 14, 1),
        keyword,
        "`let` after the closing quote"
    );
    assert_matches_reference(&buf, text, 0, 0..3);
}

#[test]
fn ac4_visible_lines_equal_a_sequential_pass() {
    let text = "use a;\n/*\nblock\n*/\nfn f() {\n    let s = \"x\n    y\";\n    s\n}\n";
    let mut pane = Pane::new(text, 9);
    let buf = pane.render(&rust());
    assert_matches_reference(&buf, text, 0, 0..9);
}

#[test]
fn ac4_a_line_comment_ends_with_its_line() {
    for (ext, text) in [("rs", "// note\nlet x = 1;"), ("py", "# note\nx = 1")] {
        let expected = reference(text, &syntax(ext), &theme("dracula"));
        // Fixture: the code after the comment is not coloured as comment.
        assert_ne!(expected[0][3], expected[1][0], "{ext}");

        let highlighter = SyntaxHighlighter::new("dracula", ext).unwrap();
        let buf = Pane::new(text, 2).render(&highlighter);
        assert_matches(&buf, text, &expected, 0, 0..2);
    }
}

#[test]
fn ac4_multibyte_and_wide_characters_equal_a_sequential_pass() {
    let text = "let s = \"café 日本\nñandú\"; /* über\n€ 漢字 */ let n = 1;\nlet z = 'ß';";
    let mut pane = Pane::new(text, 4);
    let buf = pane.render(&rust());
    assert_matches_reference(&buf, text, 0, 0..4);
    // Fixture: wide characters take two cells, so the columns after them are offset.
    assert_eq!(buf[(2, 2)].symbol(), "漢");
    assert_eq!(buf[(4, 2)].symbol(), "字");
}

#[test]
fn ac4_scrolled_view_inside_a_block_comment_equals_a_sequential_pass() {
    let mut lines = code_lines(60);
    lines[3] = "/* opens above the view".to_string();
    lines[40] = "closes inside */".to_string();
    let text = join(&lines);
    let mut pane = Pane::new(&text, 20);
    pane.scroll_to(20);
    let buf = pane.render(&rust());
    assert_matches_reference(&buf, &text, 20, 0..20);
    // The opening `/*` is above the view, yet the visible lines are comment.
    assert_ne!(color_at(&buf, 0, 0), rust_reference("let a = 1;")[0][0]);
}

#[test]
fn ac5_typing_a_comment_opener_recolours_the_lines_below() {
    let mut lines = code_lines(6);
    let mut pane = Pane::new(&join(&lines), 6);
    let highlighter = rust();
    let before = pane.render(&highlighter);
    assert_matches_reference(&before, &join(&lines), 0, 0..6);

    lines[1] = format!("/* {}", lines[1]);
    let text = join(&lines);
    pane.set_text(&text);
    let after = pane.render(&highlighter);
    assert_ne!(
        color_at(&before, 0, 4),
        color_at(&after, 0, 4),
        "fixture: the lines below change colour"
    );
    assert_matches_reference(&after, &text, 0, 0..6);
}

#[test]
fn ac5_deleting_a_comment_opener_recolours_the_lines_below() {
    let mut lines = code_lines(6);
    lines[1] = format!("/* {}", lines[1]);
    let mut pane = Pane::new(&join(&lines), 6);
    let highlighter = rust();
    let before = pane.render(&highlighter);
    assert_matches_reference(&before, &join(&lines), 0, 0..6);

    lines[1] = code_lines(2)[1].clone();
    let text = join(&lines);
    pane.set_text(&text);
    let after = pane.render(&highlighter);
    assert_ne!(color_at(&before, 0, 4), color_at(&after, 0, 4));
    assert_matches_reference(&after, &text, 0, 0..6);
}

#[test]
fn ac6_an_edit_highlights_again_only_from_its_line_to_the_bottom() {
    let mut lines = code_lines(50);
    let mut pane = Pane::new(&join(&lines), 10);
    let highlighter = rust();
    pane.render(&highlighter);
    assert!(highlighter.highlighted_line_count() >= 10);

    // Edit on line 4 of a view showing lines 0 to 9: lines 4 to 9 again, none above.
    lines[4] = "let edited = 4;".to_string();
    pane.set_text(&join(&lines));
    let before = highlighter.highlighted_line_count();
    pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count() - before, 6);

    // Edit on line 0: the whole view.
    lines[0] = "let edited = 0;".to_string();
    pane.set_text(&join(&lines));
    let before = highlighter.highlighted_line_count();
    pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count() - before, 10);
}

#[test]
fn ac6_an_edit_below_the_view_highlights_no_line() {
    let mut lines = code_lines(50);
    let mut pane = Pane::new(&join(&lines), 10);
    let highlighter = rust();
    pane.render(&highlighter);
    let before = highlighter.highlighted_line_count();
    assert!(before > 0);

    lines[30] = "let edited = 30;".to_string();
    pane.set_text(&join(&lines));
    pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count(), before);
}

#[test]
fn ac6_lines_deleted_or_appended_at_the_end_highlight_only_the_new_lines() {
    let mut lines = code_lines(20);
    lines[12] = "/* opens in the view".to_string();
    let mut pane = Pane::new(&join(&lines), 10);
    pane.scroll_to(10);
    let highlighter = rust();
    pane.render(&highlighter);

    // Deleting the last lines leaves the cached prefix valid: no line highlighted again.
    lines.truncate(16);
    let text = join(&lines);
    pane.set_text(&text);
    let before = highlighter.highlighted_line_count();
    let buf = pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count(), before);
    assert_matches_reference(&buf, &text, 10, 0..6);

    // Appending lines highlights only the new ones, from the state of the line above.
    lines.extend(["*/".to_string(), "let a = 1;".to_string()]);
    let text = join(&lines);
    pane.set_text(&text);
    let before = highlighter.highlighted_line_count();
    let buf = pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count() - before, 2);
    assert_matches_reference(&buf, &text, 10, 0..8);
}

#[test]
fn ac7_an_unchanged_buffer_highlights_no_line_again() {
    let text = join(&code_lines(30));
    let mut pane = Pane::new(&text, 10);
    let highlighter = rust();
    pane.render(&highlighter);
    let before = highlighter.highlighted_line_count();
    assert!(before > 0);
    pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count(), before);
}

#[test]
fn ac7_a_clone_that_did_not_render_before_highlights_no_line() {
    let text = join(&code_lines(30));
    let mut pane = Pane::new(&text, 10);
    let highlighter = rust();
    pane.render(&highlighter);
    let before = highlighter.highlighted_line_count();
    assert!(before > 0);

    let clone = highlighter.clone();
    let mut other = Pane::new(&text, 10);
    let buf = other.render(&clone);
    assert_eq!(clone.highlighted_line_count(), before);
    assert_eq!(highlighter.highlighted_line_count(), before);
    assert_matches_reference(&buf, &text, 0, 0..10);
}

#[test]
fn ac8_first_render_highlights_only_up_to_the_bottom_of_the_view() {
    let text = join(&code_lines(1000));
    let mut pane = Pane::new(&text, 10);
    let highlighter = rust();
    pane.render(&highlighter);
    let count = highlighter.highlighted_line_count();
    assert!(count > 0 && count <= 10, "highlighted {count} lines");
}

#[test]
fn ac8_scrolling_down_highlights_from_the_first_uncached_line_to_the_bottom() {
    let mut lines = code_lines(1000);
    lines[3] = "/* opens at the top".to_string();
    lines[700] = "closes far below */".to_string();
    let text = join(&lines);
    let mut pane = Pane::new(&text, 10);
    let highlighter = rust();
    pane.render(&highlighter);
    let first = highlighter.highlighted_line_count();
    assert!(first > 0 && first <= 10);

    pane.scroll_to(500);
    let buf = pane.render(&highlighter);
    let second = highlighter.highlighted_line_count() - first;
    // The first render cached lines 0 to `first - 1`; lines 500 to 509 are in view.
    assert_eq!(
        second,
        510 - first,
        "highlighted when scrolling to line 500"
    );
    assert_matches_reference(&buf, &text, 500, 0..10);
}

#[test]
fn ac9_lines_inserted_above_the_view_invalidate_from_the_first_differing_line() {
    let mut lines = code_lines(100);
    lines[3] = "/* opens above the view".to_string();
    lines[80] = "closes below */".to_string();
    let mut pane = Pane::new(&join(&lines), 10);
    pane.scroll_to(50);
    let highlighter = rust();
    pane.render(&highlighter);

    // Close the comment before the view: the lines in view become code.
    lines.insert(10, "*/".to_string());
    let text = join(&lines);
    pane.set_text(&text);
    pane.scroll_to(50);
    let before = highlighter.highlighted_line_count();
    let buf = pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count() - before, 50);
    assert_matches_reference(&buf, &text, 50, 0..10);
}

#[test]
fn ac9_lines_deleted_above_the_view_are_coloured_as_a_sequential_pass() {
    let mut lines = code_lines(100);
    lines[3] = "/* opens above the view".to_string();
    lines[80] = "closes below */".to_string();
    let mut pane = Pane::new(&join(&lines), 10);
    pane.scroll_to(50);
    let highlighter = rust();
    let first = pane.render(&highlighter);

    // Delete the opener: the lines in view stop being comment.
    lines.remove(3);
    let text = join(&lines);
    pane.set_text(&text);
    pane.scroll_to(50);
    let buf = pane.render(&highlighter);
    assert_ne!(color_at(&first, 0, 0), color_at(&buf, 0, 0));
    assert_matches_reference(&buf, &text, 50, 0..10);
}

#[test]
fn ac10_clones_used_for_two_buffers_colour_each_from_its_own_text() {
    let text_a = BLOCK_COMMENT.to_string();
    let text_b = "let a = 1;\n/* other\nbuffer */\nlet b = 2;".to_string();
    let mut pane_a = Pane::new(&text_a, 4);
    let mut pane_b = Pane::new(&text_b, 4);
    let highlighter = rust();
    let clone_a = highlighter.clone();
    let clone_b = highlighter.clone();
    for _ in 0..3 {
        let buf_a = pane_a.render(&clone_a);
        assert_matches_reference(&buf_a, &text_a, 0, 0..3);
        let buf_b = pane_b.render(&clone_b);
        assert_matches_reference(&buf_b, &text_b, 0, 0..4);
    }
}

#[test]
fn ac11_new_with_sets_custom_theme_and_custom_syntax_ref_colour_multiline_text() {
    let python = "x = 1\n\"\"\"first\nsecond\"\"\"\ny = 2";

    // `new` with another extension.
    let by_new = SyntaxHighlighter::new("dracula", "py").unwrap();
    let buf = Pane::new(python, 4).render(&by_new);
    let expected = reference(python, &syntax("py"), &theme("dracula"));
    assert_eq!(row_colors(&buf, 2, expected[2].len()), expected[2]);

    // `with_sets`.
    let by_sets = SyntaxHighlighter::with_sets(
        theme("monokai"),
        THEME_SET.clone(),
        syntax("py"),
        SYNTAX_SET.clone(),
    );
    let buf = Pane::new(python, 4).render(&by_sets);
    let expected = reference(python, &syntax("py"), &theme("monokai"));
    assert_eq!(row_colors(&buf, 2, expected[2].len()), expected[2]);

    // `custom_theme`.
    let by_theme = by_new.clone().custom_theme(theme("zenburn"));
    let buf = Pane::new(python, 4).render(&by_theme);
    let expected = reference(python, &syntax("py"), &theme("zenburn"));
    assert_eq!(row_colors(&buf, 2, expected[2].len()), expected[2]);
}

#[test]
fn ac11_custom_syntax_ref_is_the_grammar_the_cache_uses() {
    let python = "x = 1\n\"\"\"first\nsecond\"\"\"\ny = 2";
    let highlighter = rust().custom_syntax_ref(syntax("py"));
    let mut pane = Pane::new(python, 4);
    let buf = pane.render(&highlighter);
    let python_pass = reference(python, &syntax("py"), &theme("dracula"));
    let rust_pass = reference(python, &syntax("rs"), &theme("dracula"));
    assert_ne!(
        python_pass, rust_pass,
        "fixture: the grammars colour it differently"
    );
    for (row, expected) in python_pass.iter().enumerate().take(4) {
        assert_eq!(row_colors(&buf, row as u16, expected.len()), *expected);
    }
    // Rendered again through a clone, still the Python colours, from the cache.
    let before = highlighter.highlighted_line_count();
    let buf = pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count(), before);
    for (row, expected) in python_pass.iter().enumerate().take(4) {
        assert_eq!(row_colors(&buf, row as u16, expected.len()), *expected);
    }
}

#[test]
fn ac12_plain_text_grammar_draws_the_text() {
    let plain = SyntaxHighlighter::with_sets(
        theme("dracula"),
        THEME_SET.clone(),
        SYNTAX_SET.find_syntax_plain_text().clone(),
        SYNTAX_SET.clone(),
    );
    let mut pane = Pane::new("hello\n/* world", 3);
    let buf = pane.render(&plain);
    let symbols: String = (0..5).map(|x| buf[(x, 0)].symbol().to_string()).collect();
    assert_eq!(symbols, "hello");
    // No special case: a second render, through another clone, is served from the cache.
    let before = plain.highlighted_line_count();
    assert!(before > 0);
    pane.render(&plain);
    assert_eq!(plain.highlighted_line_count(), before);
}

#[test]
fn ac12_empty_buffer_does_not_panic() {
    let highlighter = rust();
    let mut pane = Pane::new("", 3);
    let buf = pane.render(&highlighter);
    assert_eq!(buf[(0, 0)].symbol(), " ");
    pane.render(&highlighter);
}

#[test]
fn ac13_clones_share_one_cache() {
    let text = join(&code_lines(20));
    let highlighter = rust();
    let clone = highlighter.clone();
    Pane::new(&text, 10).render(&highlighter);
    let count = highlighter.highlighted_line_count();
    assert!(count > 0);
    // The count lives in the shared cache, and the clone finds the lines already done.
    assert_eq!(clone.highlighted_line_count(), count);
    Pane::new(&text, 10).render(&clone);
    assert_eq!(highlighter.highlighted_line_count(), count);
}

#[test]
fn ac13_one_highlighter_used_alternately_for_two_buffers_re_highlights_on_each_switch() {
    let text_a = join(&code_lines(20));
    let text_b = format!("/* a different first line\n{}", join(&code_lines(20)));
    let mut pane_a = Pane::new(&text_a, 10);
    let mut pane_b = Pane::new(&text_b, 10);
    let highlighter = rust();
    for _ in 0..2 {
        let before = highlighter.highlighted_line_count();
        let buf = pane_a.render(&highlighter);
        assert_matches_reference(&buf, &text_a, 0, 0..10);
        assert_eq!(
            highlighter.highlighted_line_count() - before,
            10,
            "switch to A"
        );

        let before = highlighter.highlighted_line_count();
        let buf = pane_b.render(&highlighter);
        assert_matches_reference(&buf, &text_b, 0, 0..10);
        assert_eq!(
            highlighter.highlighted_line_count() - before,
            10,
            "switch to B"
        );
    }
}

#[test]
fn ac14_custom_theme_has_a_new_empty_cache_not_shared() {
    let text = BLOCK_COMMENT;
    let original = rust();
    Pane::new(text, 3).render(&original);
    let original_count = original.highlighted_line_count();
    assert!(original_count > 0);

    let themed = original.clone().custom_theme(theme("zenburn"));
    assert_eq!(themed.highlighted_line_count(), 0, "new, empty cache");
    let mut pane = Pane::new(text, 3);
    let buf = pane.render(&themed);
    assert_eq!(
        themed.highlighted_line_count(),
        3,
        "whole view highlighted again"
    );
    let expected = reference(text, &syntax("rs"), &theme("zenburn"));
    assert_eq!(row_colors(&buf, 1, expected[1].len()), expected[1]);
    assert_eq!(
        original.highlighted_line_count(),
        original_count,
        "original untouched"
    );

    // The new highlighter's clones keep its own cache valid.
    let themed_clone = themed.clone();
    pane.render(&themed_clone);
    assert_eq!(themed.highlighted_line_count(), 3);
    // And the original's cache is still valid.
    Pane::new(text, 3).render(&original);
    assert_eq!(original.highlighted_line_count(), original_count);
}

#[test]
fn ac14_custom_syntax_ref_has_a_new_empty_cache_not_shared() {
    let text = "x = 1\n\"\"\"first\nsecond\"\"\"";
    let original = rust();
    Pane::new(text, 3).render(&original);
    let original_count = original.highlighted_line_count();
    assert!(original_count > 0);

    let python = original.clone().custom_syntax_ref(syntax("py"));
    assert_eq!(python.highlighted_line_count(), 0, "new, empty cache");
    let mut pane = Pane::new(text, 3);
    pane.render(&python);
    assert_eq!(python.highlighted_line_count(), 3);
    assert_eq!(original.highlighted_line_count(), original_count);

    let python_clone = python.clone();
    pane.render(&python_clone);
    assert_eq!(python.highlighted_line_count(), 3);
    Pane::new(text, 3).render(&original);
    assert_eq!(original.highlighted_line_count(), original_count);
}

#[test]
fn theme_by_name_has_a_new_empty_cache_not_shared() {
    let original = rust();
    Pane::new(BLOCK_COMMENT, 3).render(&original);
    let original_count = original.highlighted_line_count();

    let themed = original.clone().theme("zenburn").unwrap();
    assert_eq!(themed.highlighted_line_count(), 0, "new, empty cache");
    let buf = Pane::new(BLOCK_COMMENT, 3).render(&themed);
    let expected = reference(BLOCK_COMMENT, &syntax("rs"), &theme("zenburn"));
    assert_matches(&buf, BLOCK_COMMENT, &expected, 0, 0..3);
    assert_eq!(original.highlighted_line_count(), original_count);
}

#[test]
fn extension_has_a_new_empty_cache_not_shared() {
    let text = "x = 1\n\"\"\"first\nsecond\"\"\"";
    let original = rust();
    Pane::new(text, 3).render(&original);
    let original_count = original.highlighted_line_count();

    let python = original.clone().extension("py").unwrap();
    assert_eq!(python.highlighted_line_count(), 0, "new, empty cache");
    let buf = Pane::new(text, 3).render(&python);
    let expected = reference(text, &syntax("py"), &theme("dracula"));
    assert_matches(&buf, text, &expected, 0, 0..3);
    assert_eq!(original.highlighted_line_count(), original_count);
}
