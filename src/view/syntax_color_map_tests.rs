//! Tests for story S104: converting syntax colours with a caller's function, on upstream's
//! multiline highlighter.
//!
//! Every test renders through `EditorView` and reads the foreground colours from the buffer. The
//! colours a conversion should give come from one sequential syntect pass over the whole text
//! (`reference`), with the conversion applied to each colour, alpha included. Themes with a
//! palette index in `r` are built by hand (`flat_theme`): a theme with only a default foreground
//! colours every character with it.

use crate::{
    helper::char_width,
    syntect::{
        easy::HighlightLines,
        highlighting::{Color as SynColor, Theme, ThemeSettings},
        parsing::SyntaxReference,
        util::LinesWithEndings,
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
const TAB_WIDTH: usize = 4;

fn syntax(ext: &str) -> SyntaxReference {
    SYNTAX_SET.find_syntax_by_extension(ext).unwrap().clone()
}

fn theme(name: &str) -> Theme {
    THEME_SET.themes.get(name).unwrap().clone()
}

fn rust() -> SyntaxHighlighter {
    SyntaxHighlighter::new("dracula", "rs").unwrap()
}

/// A theme whose every character has the foreground `fg`, alpha included.
fn flat_theme(fg: SynColor) -> Theme {
    Theme {
        settings: ThemeSettings {
            foreground: Some(fg),
            ..ThemeSettings::default()
        },
        ..Theme::default()
    }
}

fn flat_highlighter(r: u8, a: u8) -> SyntaxHighlighter {
    SyntaxHighlighter::with_sets(
        flat_theme(SynColor { r, g: 0, b: 0, a }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
}

/// A conversion that inverts the RGB channels and ignores the alpha.
fn invert(c: SynColor) -> Color {
    Color::Rgb(255 - c.r, 255 - c.g, 255 - c.b)
}

fn rgb(c: SynColor) -> Color {
    Color::Rgb(c.r, c.g, c.b)
}

/// The `ansi` theme convention: alpha 0 is the palette index in `r`, alpha 1 the terminal's
/// default colour, anything else an RGB colour.
fn ansi(c: SynColor) -> Color {
    match c.a {
        0 => Color::Indexed(c.r),
        1 => Color::Reset,
        _ => Color::Rgb(c.r, c.g, c.b),
    }
}

/// One sequential syntect pass over `text`: the converted colour of every character, its line
/// terminator excluded.
fn reference(
    text: &str,
    syntax: &SyntaxReference,
    theme: &Theme,
    convert: fn(SynColor) -> Color,
) -> Vec<Vec<Color>> {
    let mut pass = HighlightLines::new(syntax, theme);
    LinesWithEndings::from(text)
        .map(|line| {
            let mut colors = Vec::new();
            for (style, piece) in pass.highlight_line(line, &SYNTAX_SET).unwrap() {
                let chars = piece.chars().filter(|&c| c != '\n');
                colors.extend(chars.map(|_| convert(style.foreground)));
            }
            colors
        })
        .collect()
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

    fn render(&mut self, highlighter: &SyntaxHighlighter) -> Buffer {
        let area = Rect::new(0, 0, WIDTH, self.height);
        let mut buf = Buffer::empty(area);
        let theme = EditorTheme::default()
            .cursor_style(Style::default())
            .hide_status_line();
        EditorView::new(&mut self.state)
            .theme(theme)
            .wrap(false)
            .tab_width(TAB_WIDTH)
            .syntax_highlighter(Some(highlighter.clone()))
            .render(area, &mut buf);
        buf
    }

    /// Moves the cursor to the start of `row`, renders, and returns the buffer with the first
    /// text row it shows.
    fn render_at(&mut self, row: usize, highlighter: &SyntaxHighlighter) -> (Buffer, usize) {
        self.state.cursor = Index2::new(row, 0);
        let buf = self.render(highlighter);
        (buf, self.state.view.viewport.y)
    }
}

/// The colour of the first cell of each character of `line`, drawn on `row` from column 0.
fn char_colors(buf: &Buffer, row: u16, line: &str) -> Vec<Color> {
    let mut col = 0;
    line.chars()
        .map(|ch| {
            let color = buf[(col, row)].fg;
            col += char_width(ch, TAB_WIDTH) as u16;
            color
        })
        .collect()
}

/// Asserts that the lines of `text` drawn from text row `first`, one per buffer row, are in the
/// colours of `expected`.
fn assert_matches_from(buf: &Buffer, text: &str, first: usize, expected: &[Vec<Color>]) {
    for (row, line) in text
        .lines()
        .skip(first)
        .take(buf.area.height as usize)
        .enumerate()
    {
        assert_eq!(
            char_colors(buf, row as u16, line),
            expected[first + row],
            "colours of text line {}",
            first + row
        );
    }
}

fn assert_matches(buf: &Buffer, text: &str, expected: &[Vec<Color>]) {
    assert_matches_from(buf, text, 0, expected);
}

const CODE: &str = "fn main() { let x = 1; }\n// a comment\nlet s = \"text\";";
const BLOCK_COMMENT: &str = "/* open\nstill comment\nend */ let y = 2;\nlet z = 3;";

/// A long buffer whose lines past the first are inside a block comment until the very end.
fn long_comment() -> String {
    let mut text = String::from("/* open\n");
    for i in 0..1200 {
        text.push_str(&format!("still comment {i}\n"));
    }
    text.push_str("end */ let y = 2;\nlet z = 3;");
    text
}

#[test]
fn ac1_every_colour_is_the_result_of_the_conversion() {
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let buf = Pane::new("fn main() { let x = 1; }", 1).render(&highlighter);
    for x in 0.."fn main() { let x = 1; }".len() as u16 {
        assert_eq!(buf[(x, 0)].fg, Color::Indexed(1), "column {x}");
    }
}

#[test]
fn ac1_a_block_comment_over_three_lines_is_converted_on_every_line() {
    let text = "/* one\ntwo\nthree */\nlet x = 1;";
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let buf = Pane::new(text, 4).render(&highlighter);
    for (row, line) in text.lines().enumerate() {
        for (x, _) in line.chars().enumerate() {
            assert_eq!(
                buf[(x as u16, row as u16)].fg,
                Color::Indexed(1),
                "{row},{x}"
            );
        }
    }
}

#[test]
fn ac1_the_conversion_maps_each_syntect_colour() {
    let reference = reference(CODE, &syntax("rs"), &theme("dracula"), invert);
    // The fixture is meaningful: the line has more than one colour.
    assert!(reference[0].iter().any(|c| *c != reference[0][0]));

    let buf = Pane::new(CODE, 3).render(&rust().color_map(invert));
    assert_matches(&buf, CODE, &reference);
}

#[test]
fn ac1_multiline_colours_depending_on_earlier_lines_are_converted() {
    let reference = reference(BLOCK_COMMENT, &syntax("rs"), &theme("dracula"), invert);
    // The fixture is meaningful: the comment and the code differ in colour.
    assert_ne!(reference[1][0], reference[3][0]);

    let buf = Pane::new(BLOCK_COMMENT, 4).render(&rust().color_map(invert));
    assert_matches(&buf, BLOCK_COMMENT, &reference);
}

#[test]
fn ac1_tabs_and_wide_characters_are_converted_on_every_line() {
    let text = "/* open \u{65e5}\u{672c}\n\tstill comment\nend */\tlet s = \"\u{6f22}\u{5b57}\";";
    let reference = reference(text, &syntax("rs"), &theme("dracula"), invert);
    // The fixture is meaningful: the comment and the code differ in colour.
    assert_ne!(reference[1][1], reference[2][8]);

    let buf = Pane::new(text, 3).render(&rust().color_map(invert));
    assert_matches(&buf, text, &reference);
}

#[test]
fn ac1_the_conversion_receives_the_alpha() {
    let highlighter = flat_highlighter(7, 0).color_map(|c| Color::Rgb(c.a, c.r, c.g.max(c.b)));
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(0, 7, 0));
    assert_eq!(buf[(9, 0)].fg, Color::Rgb(0, 7, 0));
}

#[test]
fn ac1_the_last_conversion_set_wins() {
    let highlighter = rust()
        .color_map(|_| Color::Indexed(1))
        .color_map(|_| Color::Indexed(2));
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(2));
}

#[test]
fn ac1_a_new_conversion_does_not_serve_cached_colours() {
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let mut pane = Pane::new("let x = 1;", 1);
    let first = pane.render(&highlighter);
    assert_eq!(first[(0, 0)].fg, Color::Indexed(1));

    // The editor state keeps the parse cache; a new conversion must still colour afresh.
    let remapped = highlighter.clone().color_map(|_| Color::Indexed(2));
    let second = pane.render(&remapped);
    assert_eq!(second[(0, 0)].fg, Color::Indexed(2));
    assert_eq!(second[(9, 0)].fg, Color::Indexed(2));

    // The original keeps its own conversion.
    let third = pane.render(&highlighter);
    assert_eq!(third[(0, 0)].fg, Color::Indexed(1));
    assert_eq!(third[(9, 0)].fg, Color::Indexed(1));
}

#[test]
fn ac2_without_a_conversion_colours_are_rgb() {
    let reference = reference(CODE, &syntax("rs"), &theme("dracula"), rgb);
    let buf = Pane::new(CODE, 3).render(&rust());
    assert_matches(&buf, CODE, &reference);
    assert!(matches!(buf[(0, 0)].fg, Color::Rgb(..)));
}

#[test]
fn ac2_without_a_conversion_a_block_comment_is_rgb() {
    let reference = reference(BLOCK_COMMENT, &syntax("rs"), &theme("dracula"), rgb);
    let buf = Pane::new(BLOCK_COMMENT, 4).render(&rust());
    assert_matches(&buf, BLOCK_COMMENT, &reference);
}

#[test]
fn ac2_without_a_conversion_alpha_is_ignored() {
    let buf = Pane::new("let x = 1;", 1).render(&flat_highlighter(3, 0));
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(3, 0, 0));
}

#[test]
fn ac3_a_clone_keeps_the_conversion() {
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let cold = highlighter.clone();
    let buf = Pane::new("let x = 1;", 1).render(&cold);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(1));
    assert_eq!(buf[(9, 0)].fg, Color::Indexed(1));

    // A clone taken after a render keeps the conversion too.
    let mut pane = Pane::new("let y = 2;", 1);
    pane.render(&highlighter);
    let warm = highlighter.clone();
    let buf = pane.render(&warm);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(1));
    assert_eq!(buf[(9, 0)].fg, Color::Indexed(1));
}

#[test]
fn ac3_theme_by_name_keeps_the_conversion() {
    let highlighter = rust().color_map(invert).theme("monokai").unwrap();
    let reference = reference(CODE, &syntax("rs"), &theme("monokai"), invert);
    let buf = Pane::new(CODE, 3).render(&highlighter);
    assert_matches(&buf, CODE, &reference);
}

#[test]
fn ac3_with_sets_then_conversion_converts_that_theme() {
    let highlighter = SyntaxHighlighter::with_sets(
        theme("monokai"),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
    .color_map(invert);
    let reference = reference(CODE, &syntax("rs"), &theme("monokai"), invert);
    let buf = Pane::new(CODE, 3).render(&highlighter);
    assert_matches(&buf, CODE, &reference);
}

#[test]
fn ac3_custom_theme_keeps_the_conversion() {
    let highlighter = rust().color_map(invert).custom_theme(theme("monokai"));
    let reference = reference(CODE, &syntax("rs"), &theme("monokai"), invert);
    let buf = Pane::new(CODE, 3).render(&highlighter);
    assert_matches(&buf, CODE, &reference);
}

#[test]
fn ac3_custom_syntax_ref_keeps_the_conversion() {
    let text = "def f():\n    return \"a\"  # note";
    let highlighter = rust().color_map(invert).custom_syntax_ref(syntax("py"));
    let reference = reference(text, &syntax("py"), &theme("dracula"), invert);
    let buf = Pane::new(text, 2).render(&highlighter);
    assert_matches(&buf, text, &reference);
}

#[test]
fn ac3_a_second_render_from_the_cache_is_still_converted() {
    let reference = reference(BLOCK_COMMENT, &syntax("rs"), &theme("dracula"), invert);
    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(BLOCK_COMMENT, 4);
    let first = pane.render(&highlighter);
    assert_matches(&first, BLOCK_COMMENT, &reference);

    let second = pane.render(&highlighter);
    assert_matches(&second, BLOCK_COMMENT, &reference);
}

#[test]
fn ac3_an_edit_recolours_through_the_conversion() {
    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(BLOCK_COMMENT, 4);
    pane.render(&highlighter);

    let edited = "/* open\nstill comment */\nlet y = 2;\nlet z = 3;";
    pane.state.lines = Lines::from(edited);
    let reference = reference(edited, &syntax("rs"), &theme("dracula"), invert);
    let buf = pane.render(&highlighter);
    assert_matches(&buf, edited, &reference);
}

#[test]
fn ac3_scrolling_matches_a_full_pass_through_the_conversion() {
    let text = long_comment();
    let reference = reference(&text, &syntax("rs"), &theme("dracula"), invert);
    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(&text, 10);

    for row in [5, 30, 120, 250, 120, 40, 41, 42, 10] {
        let (buf, first) = pane.render_at(row, &highlighter);
        assert_matches_from(&buf, &text, first, &reference);
    }
}

#[test]
fn ac3_a_jump_down_the_buffer_matches_a_full_pass_through_the_conversion() {
    let text = long_comment();
    let reference = reference(&text, &syntax("rs"), &theme("dracula"), invert);
    // The fixture is meaningful: far down, still inside the comment, then code after it.
    assert_ne!(reference[450][0], reference[1202][0]);
    // Jumps stay within the 500 rows upstream parses ahead of its newest checkpoint: beyond
    // that upstream draws from a fresh parser state and is not equal to a full pass (reported).

    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(&text, 10);
    pane.render(&highlighter);
    for row in [450, 130, 400, 20] {
        let (buf, first) = pane.render_at(row, &highlighter);
        assert_matches_from(&buf, &text, first, &reference);
    }
}

#[test]
fn ac3_an_edit_above_the_view_recolours_the_rows_below() {
    let text = long_comment();
    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(&text, 10);
    pane.render_at(150, &highlighter);

    // Close the comment on the second line: everything after it is code.
    pane.state.lines.insert(Index2::new(1, 0), '/');
    pane.state.lines.insert(Index2::new(1, 0), '*');
    let edited = pane.state.lines.to_string();
    let reference = reference(&edited, &syntax("rs"), &theme("dracula"), invert);
    let (buf, first) = pane.render_at(150, &highlighter);
    assert_matches_from(&buf, &edited, first, &reference);
}

#[test]
fn ac4_an_indexed_colour_is_drawn_as_indexed() {
    let buf = Pane::new("let x = 1;", 1).render(&flat_highlighter(5, 0).color_map(ansi));
    for x in 0..10 {
        assert_eq!(buf[(x, 0)].fg, Color::Indexed(5), "column {x}");
    }
}

#[test]
fn ac4_alpha_one_is_drawn_as_the_default_colour() {
    let buf = Pane::new("let x = 1;", 1).render(&flat_highlighter(0, 1).color_map(ansi));
    for x in 0..10 {
        assert_eq!(buf[(x, 0)].fg, Color::Reset, "column {x}");
    }
}

#[test]
fn ac4_a_conversion_giving_reset_is_drawn_as_reset() {
    let buf = Pane::new("let x = 1;", 1).render(&rust().color_map(|_| Color::Reset));
    assert_eq!(buf[(0, 0)].fg, Color::Reset);
    assert_eq!(buf[(9, 0)].fg, Color::Reset);
}

#[test]
fn ac4_indexed_colours_survive_a_cached_render() {
    let highlighter = flat_highlighter(12, 0).color_map(ansi);
    let mut pane = Pane::new("let x = 1;\nlet y = 2;", 2);
    pane.render(&highlighter);
    let buf = pane.render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(12));
    assert_eq!(buf[(0, 1)].fg, Color::Indexed(12));
}

#[test]
fn ac5_the_conversion_may_be_a_closure_over_owned_state() {
    let palette = [Color::Indexed(9), Color::Indexed(10)];
    let highlighter: SyntaxHighlighter = rust().color_map(move |c| palette[(c.r % 2) as usize]);
    // `Send + Sync + 'static`: the highlighter can move to another thread.
    let buf = std::thread::spawn(move || Pane::new("let x = 1;", 1).render(&highlighter))
        .join()
        .unwrap();
    assert!(matches!(buf[(0, 0)].fg, Color::Indexed(9 | 10)));
}
