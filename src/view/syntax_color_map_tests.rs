//! Tests for story S063: converting syntax colours with a caller's function.
//!
//! Every test renders through `EditorView` and reads the foreground colours from the buffer. The
//! colours a conversion should give come from one sequential syntect pass over the whole text
//! (`reference`), with the conversion applied to each colour, alpha included. Themes with a
//! palette index in `r` are built by hand (`flat_theme`): a theme with only a default foreground
//! colours every character with it.

use crate::{
    helper::display_cell,
    syntect::{
        easy::HighlightLines,
        highlighting::{Color as SynColor, Theme, ThemeSettings},
        parsing::SyntaxReference,
        util::LinesWithEndings,
    },
    EditorState, EditorTheme, EditorView, Lines, SyntaxHighlighter, SYNTAX_SET, THEME_SET,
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

/// A conversion that inverts the RGB channels and ignores the alpha.
fn invert(c: SynColor) -> Color {
    Color::Rgb(255 - c.r, 255 - c.g, 255 - c.b)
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
            .syntax_highlighter(Some(highlighter.clone()))
            .render(area, &mut buf);
        buf
    }
}

/// The colour of the first cell of each character of `line`, drawn on `row` from column 0;
/// a wide character takes two cells and a tab up to the next tab stop.
fn char_colors(buf: &Buffer, row: u16, line: &str) -> Vec<Color> {
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len())
        .map(|index| buf[(display_cell(&chars, index, 4).0 as u16, row)].fg)
        .collect()
}

/// Asserts that every line of `text` is drawn, one per row from the top, in the colours of
/// `expected`.
fn assert_matches(buf: &Buffer, text: &str, expected: &[Vec<Color>]) {
    for (row, line) in text.lines().enumerate() {
        assert_eq!(
            char_colors(buf, row as u16, line),
            expected[row],
            "colours of text line {row}"
        );
    }
}

const CODE: &str = "fn main() { let x = 1; }\n// a comment\nlet s = \"text\";";
const BLOCK_COMMENT: &str = "/* open\nstill comment\nend */ let y = 2;\nlet z = 3;";

#[test]
fn ac1_every_colour_is_the_result_of_the_conversion() {
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let buf = Pane::new("fn main() { let x = 1; }", 1).render(&highlighter);
    for x in 0.."fn main() { let x = 1; }".len() as u16 {
        assert_eq!(buf[(x, 0)].fg, Color::Indexed(1), "column {x}");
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
fn ac1_the_conversion_receives_the_alpha() {
    let highlighter = SyntaxHighlighter::with_sets(
        flat_theme(SynColor {
            r: 7,
            g: 8,
            b: 9,
            a: 0,
        }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
    .color_map(|c| Color::Rgb(c.a, c.r, c.g.max(c.b)));
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(0, 7, 9));
    assert_eq!(buf[(9, 0)].fg, Color::Rgb(0, 7, 9));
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

    // The clone shares the warm cache; a new conversion must not reuse its colours.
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
    let reference = reference(CODE, &syntax("rs"), &theme("dracula"), |c| {
        Color::Rgb(c.r, c.g, c.b)
    });
    let buf = Pane::new(CODE, 3).render(&rust());
    assert_matches(&buf, CODE, &reference);
    assert!(matches!(buf[(0, 0)].fg, Color::Rgb(..)));
}

#[test]
fn ac2_without_a_conversion_alpha_is_ignored() {
    let highlighter = SyntaxHighlighter::with_sets(
        flat_theme(SynColor {
            r: 3,
            g: 4,
            b: 5,
            a: 0,
        }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    );
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(3, 4, 5));
}

#[test]
fn ac3_a_clone_keeps_the_conversion() {
    let highlighter = rust().color_map(|_| Color::Indexed(1));
    let cold = highlighter.clone();
    let buf = Pane::new("let x = 1;", 1).render(&cold);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(1));
    assert_eq!(buf[(9, 0)].fg, Color::Indexed(1));

    // A clone of a highlighter whose cache is warm keeps the conversion too.
    let mut pane = Pane::new("let y = 2;", 1);
    pane.render(&highlighter);
    let warm = highlighter.clone();
    let buf = pane.render(&warm);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(1));
    assert_eq!(buf[(9, 0)].fg, Color::Indexed(1));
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
fn ac3_theme_by_name_keeps_the_conversion() {
    let highlighter = rust().color_map(invert).theme("monokai").unwrap();
    let reference = reference(CODE, &syntax("rs"), &theme("monokai"), invert);
    let buf = Pane::new(CODE, 3).render(&highlighter);
    assert_matches(&buf, CODE, &reference);
}

#[test]
fn ac3_the_cache_gives_the_sequential_pass_through_the_conversion() {
    let reference = reference(BLOCK_COMMENT, &syntax("rs"), &theme("dracula"), invert);
    // The fixture is meaningful: the comment and the code differ in colour.
    assert_ne!(reference[1][0], reference[3][0]);

    let highlighter = rust().color_map(invert);
    let mut pane = Pane::new(BLOCK_COMMENT, 4);
    let first = pane.render(&highlighter);
    assert_matches(&first, BLOCK_COMMENT, &reference);

    // A second render of the unchanged buffer is served from the cache, still converted.
    let before = highlighter.highlighted_line_count();
    let second = pane.render(&highlighter);
    assert_eq!(highlighter.highlighted_line_count(), before);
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
fn ac4_an_indexed_colour_is_drawn_as_indexed() {
    let highlighter = SyntaxHighlighter::with_sets(
        flat_theme(SynColor {
            r: 5,
            g: 0,
            b: 0,
            a: 0,
        }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
    .color_map(ansi);
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
    for x in 0..10 {
        assert_eq!(buf[(x, 0)].fg, Color::Indexed(5), "column {x}");
    }
}

#[test]
fn ac4_alpha_one_is_drawn_as_the_default_colour() {
    let highlighter = SyntaxHighlighter::with_sets(
        flat_theme(SynColor {
            r: 0,
            g: 0,
            b: 0,
            a: 1,
        }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
    .color_map(ansi);
    let buf = Pane::new("let x = 1;", 1).render(&highlighter);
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
    let highlighter = SyntaxHighlighter::with_sets(
        flat_theme(SynColor {
            r: 12,
            g: 0,
            b: 0,
            a: 0,
        }),
        THEME_SET.clone(),
        syntax("rs"),
        SYNTAX_SET.clone(),
    )
    .color_map(ansi);
    let mut pane = Pane::new("let x = 1;\nlet y = 2;", 2);
    pane.render(&highlighter);
    let buf = pane.render(&highlighter);
    assert_eq!(buf[(0, 0)].fg, Color::Indexed(12));
    assert_eq!(buf[(0, 1)].fg, Color::Indexed(12));
}
