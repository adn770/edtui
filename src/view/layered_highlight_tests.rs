//! Tests for story S002: highlight ranges are layered over the style underneath.
//!
//! Every test renders the same editor twice, once without highlight ranges (the reference) and
//! once with them, and compares cell by cell: a cell inside a range must equal the reference
//! cell with the range's style patched over it (`Style::patch`), a cell outside must be equal
//! to the reference cell.

use crate::{
    state::selection::Selection, EditorState, EditorTheme, EditorView, Highlight, Index2, Lines,
};
use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};

const WIDTH: u16 = 40;
const HEIGHT: u16 = 4;
const GREEN: Color = Color::Rgb(0x20, 0x40, 0x20);

/// Which path draws the text.
#[derive(Clone, Copy, Debug)]
enum Mode {
    #[cfg(feature = "syntax-highlighting")]
    Syntax,
    Plain,
}

/// The theme's base style: it sets every field a range might leave unset.
fn base() -> Style {
    Style::default()
        .fg(Color::Rgb(0xee, 0xee, 0xee))
        .bg(Color::Rgb(0x10, 0x10, 0x30))
        .add_modifier(Modifier::ITALIC | Modifier::BOLD)
}

fn render(
    text: &str,
    cursor_row: usize,
    mode: Mode,
    highlights: Vec<Highlight>,
    selection: Option<Selection>,
    selection_style: Style,
) -> Buffer {
    let mut state = EditorState::new(Lines::from(text));
    state.cursor = Index2::new(cursor_row, 0);
    state.highlights = highlights;
    state.selection = selection;
    let theme = EditorTheme::default()
        .base(base())
        .selection_style(selection_style)
        .hide_status_line();
    let view = EditorView::new(&mut state).theme(theme).wrap(false);
    #[cfg(feature = "syntax-highlighting")]
    let view = match mode {
        Mode::Syntax => {
            let highlighter = crate::SyntaxHighlighter::new("dracula", "rs").unwrap();
            view.syntax_highlighter(Some(highlighter))
        }
        Mode::Plain => view,
    };
    #[cfg(not(feature = "syntax-highlighting"))]
    let Mode::Plain = mode;
    let area = Rect::new(0, 0, WIDTH, HEIGHT);
    let mut buf = Buffer::empty(area);
    view.render(area, &mut buf);
    buf
}

fn render_with(text: &str, mode: Mode, highlights: Vec<Highlight>) -> Buffer {
    // The cursor sits on the last line, which the tests never inspect.
    let cursor_row = text.lines().count() - 1;
    render(text, cursor_row, mode, highlights, None, Style::default())
}

fn range(start: (usize, usize), end: (usize, usize), style: Style) -> Highlight {
    Highlight::new(
        Index2::new(start.0, start.1),
        Index2::new(end.0, end.1),
        style,
    )
}

fn text_of(buf: &Buffer, row: u16, cols: std::ops::Range<u16>) -> String {
    cols.map(|x| buf[(x, row)].symbol().to_string()).collect()
}

/// What the cell must look like once `style` is layered over `reference`.
fn layered(reference: &Cell, style: Style) -> Cell {
    let mut cell = reference.clone();
    cell.set_style(style);
    cell
}

/// Asserts that, on `rows`, every cell for which `inside(row, col)` holds equals the reference
/// with `style` patched over it, and every other cell equals the reference.
fn assert_layered(
    reference: &Buffer,
    buf: &Buffer,
    rows: std::ops::Range<u16>,
    style: Style,
    inside: impl Fn(u16, u16) -> bool,
) {
    for row in rows {
        for col in 0..WIDTH {
            let reference_cell = &reference[(col, row)];
            let expected = if inside(row, col) {
                layered(reference_cell, style)
            } else {
                reference_cell.clone()
            };
            assert_eq!(
                &buf[(col, row)],
                &expected,
                "cell at row {row}, column {col} ({:?})",
                reference_cell.symbol()
            );
        }
    }
}

#[cfg(feature = "syntax-highlighting")]
/// Distinct syntax colours on a row, to prove a test can tell layering from replacing.
fn distinct_fgs(buf: &Buffer, row: u16, cols: std::ops::Range<u16>) -> usize {
    let mut fgs: Vec<Color> = cols.map(|x| buf[(x, row)].fg).collect();
    fgs.sort_by_key(|c| format!("{c:?}"));
    fgs.dedup();
    fgs.len()
}

const LET_LINE: &str = "let x = 1;\nz";

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac1_background_only_range_keeps_syntax_foreground() {
    let reference = render_with(LET_LINE, Mode::Syntax, vec![]);
    assert!(
        distinct_fgs(&reference, 0, 0..10) > 1,
        "the line must have several syntax colours"
    );
    assert_ne!(
        reference[(0, 0)].fg,
        base().fg.unwrap(),
        "syntax colour differs from the base colour"
    );

    let style = Style::default().bg(GREEN);
    let buf = render_with(LET_LINE, Mode::Syntax, vec![range((0, 0), (0, 9), style)]);

    for col in 0..10 {
        assert_eq!(buf[(col, 0)].bg, GREEN, "background of column {col}");
        assert_eq!(
            buf[(col, 0)].fg,
            reference[(col, 0)].fg,
            "foreground of column {col} must keep its syntax colour"
        );
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 10);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac2_underline_keeps_foreground_and_modifiers() {
    let reference = render_with(LET_LINE, Mode::Syntax, vec![]);
    let style = Style::default().add_modifier(Modifier::UNDERLINED);
    let buf = render_with(LET_LINE, Mode::Syntax, vec![range((0, 0), (0, 9), style)]);

    for col in 0..10 {
        let cell = &buf[(col, 0)];
        assert_eq!(
            cell.fg,
            reference[(col, 0)].fg,
            "foreground of column {col}"
        );
        assert!(cell.modifier.contains(Modifier::UNDERLINED), "column {col}");
        assert!(
            cell.modifier.contains(Modifier::ITALIC | Modifier::BOLD),
            "other modifiers of column {col} must stay"
        );
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 10);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac2_underline_with_colour_keeps_foreground_and_adds_underline_colour() {
    let reference = render_with(LET_LINE, Mode::Syntax, vec![]);
    let style = Style::default()
        .add_modifier(Modifier::UNDERLINED)
        .underline_color(Color::Red);
    let buf = render_with(LET_LINE, Mode::Syntax, vec![range((0, 0), (0, 9), style)]);

    for col in 0..10 {
        let cell = &buf[(col, 0)];
        assert_eq!(
            cell.fg,
            reference[(col, 0)].fg,
            "foreground of column {col}"
        );
        assert!(cell.modifier.contains(Modifier::UNDERLINED), "column {col}");
        assert_eq!(cell.underline_color, Color::Red, "column {col}");
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 10);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac3_range_fields_combine_like_style_patch_with_syntax() {
    ac3_fields_combine(Mode::Syntax);
}

#[test]
fn ac3_range_fields_combine_like_style_patch_without_syntax() {
    ac3_fields_combine(Mode::Plain);
}

fn ac3_fields_combine(mode: Mode) {
    let reference = render_with(LET_LINE, mode, vec![]);
    let styles = [
        Style::default().fg(Color::Red),
        Style::default().fg(Color::Red).bg(Color::Blue),
        Style::default().bg(Color::Blue).add_modifier(Modifier::DIM),
        Style::default()
            .fg(Color::Red)
            .remove_modifier(Modifier::BOLD),
        Style::default()
            .add_modifier(Modifier::UNDERLINED)
            .underline_color(Color::Magenta),
    ];
    for style in styles {
        let buf = render_with(LET_LINE, mode, vec![range((0, 0), (0, 9), style)]);
        assert_layered(&reference, &buf, 0..1, style, |_, col| col < 10);
    }
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac3_foreground_of_range_wins_over_syntax_colour() {
    let reference = render_with(LET_LINE, Mode::Syntax, vec![]);
    let style = Style::default().fg(Color::Red);
    let buf = render_with(LET_LINE, Mode::Syntax, vec![range((0, 0), (0, 2), style)]);

    for col in 0..3 {
        assert_eq!(buf[(col, 0)].fg, Color::Red, "column {col}");
        // The fields the range leaves unset keep the underlying value.
        assert_eq!(buf[(col, 0)].bg, reference[(col, 0)].bg, "column {col}");
        assert_eq!(buf[(col, 0)].modifier, reference[(col, 0)].modifier);
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 3);
}

#[cfg(feature = "syntax-highlighting")]
const TOKEN_LINES: &str = "let s = \"hello world\"; // note here\nlet n = 12345; let q = 2;\nz";

#[cfg(feature = "syntax-highlighting")]
/// Columns of the first row: `let` 0..3, the string literal 8..21, the comment 24..35.
fn ac4_check(highlight: Highlight, inside: impl Fn(u16, u16) -> bool) {
    let reference = render_with(TOKEN_LINES, Mode::Syntax, vec![]);
    // The tokens under test have syntax colours that differ from each other.
    assert_ne!(reference[(0, 0)].fg, reference[(10, 0)].fg);
    assert_ne!(reference[(10, 0)].fg, reference[(26, 0)].fg);

    let style = Style::default()
        .bg(GREEN)
        .add_modifier(Modifier::UNDERLINED);
    let mut highlight = highlight;
    highlight.style = style;
    let buf = render_with(TOKEN_LINES, Mode::Syntax, vec![highlight]);
    assert_layered(&reference, &buf, 0..2, style, inside);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac4_range_inside_one_token_styles_only_its_characters() {
    // Characters 12 to 15 of the string literal `"hello world"`.
    ac4_check(range((0, 12), (0, 15), Style::default()), |row, col| {
        row == 0 && (12..=15).contains(&col)
    });
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac4_range_starting_and_ending_inside_tokens_across_several_tokens() {
    // From the middle of `let` to the middle of the string literal.
    ac4_check(range((0, 1), (0, 12), Style::default()), |row, col| {
        row == 0 && (1..=12).contains(&col)
    });
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac4_range_across_the_end_of_a_line() {
    // From inside the comment of row 0 to inside the number `12345` of row 1.
    ac4_check(range((0, 28), (1, 10), Style::default()), |row, col| {
        (row == 0 && (28..35).contains(&col)) || (row == 1 && col <= 10)
    });
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac4_range_ending_inside_a_token_leaves_the_rest_of_the_token() {
    // Ends after `1234` of `12345` (columns 8 to 12 on row 1).
    ac4_check(range((1, 4), (1, 12), Style::default()), |row, col| {
        row == 1 && (4..=12).contains(&col)
    });
}

#[test]
fn ac5_range_without_syntax_keeps_base_foreground() {
    let reference = render_with("let x = 1;\nz", Mode::Plain, vec![]);
    let style = Style::default().bg(GREEN);
    let buf = render_with(
        "let x = 1;\nz",
        Mode::Plain,
        vec![range((0, 0), (0, 9), style)],
    );

    for col in 0..10 {
        assert_eq!(buf[(col, 0)].fg, base().fg.unwrap(), "foreground of {col}");
        assert_eq!(buf[(col, 0)].bg, GREEN, "background of {col}");
        assert!(buf[(col, 0)]
            .modifier
            .contains(Modifier::ITALIC | Modifier::BOLD));
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 10);
}

const NON_ASCII: &str = "éééé = 1; let q = 2;\nz";

fn ac6_check(mode: Mode) {
    let reference = render_with(NON_ASCII, mode, vec![]);
    let style = Style::default().bg(Color::Red);
    let buf = render_with(NON_ASCII, mode, vec![range((0, 10), (0, 12), style)]);

    let styled: String = (0..WIDTH)
        .filter(|&x| buf[(x, 0)].bg == Color::Red)
        .map(|x| buf[(x, 0)].symbol().to_string())
        .collect();
    assert_eq!(
        styled, "let",
        "{mode:?}: only the cells of `let` are styled"
    );
    assert_eq!(text_of(&buf, 0, 10..13), "let");
    assert_layered(&reference, &buf, 0..1, style, |_, col| {
        (10..=12).contains(&col)
    });
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac6_range_columns_are_character_indices_with_syntax() {
    ac6_check(Mode::Syntax);
}

#[test]
fn ac6_range_columns_are_character_indices_without_syntax() {
    ac6_check(Mode::Plain);
}

fn ac7_selection_style() -> Style {
    Style::default().bg(Color::Yellow)
}

fn ac7_selection() -> Selection {
    Selection::new(Index2::new(0, 4), Index2::new(0, 8))
}

fn ac7_check(mode: Mode, highlights: Vec<Highlight>) {
    let buf = render(
        LET_LINE,
        1,
        mode,
        highlights,
        Some(ac7_selection()),
        ac7_selection_style(),
    );
    let selected: Vec<u16> = (0..WIDTH)
        .filter(|&x| buf[(x, 0)].bg == Color::Yellow)
        .collect();
    assert_eq!(selected, vec![4, 5, 6, 7, 8], "{mode:?}: selected columns");
    for col in selected {
        // The selection style replaces the style underneath: the selected text shows the
        // selection style over the theme's base, never the syntax colours.
        assert_eq!(
            buf[(col, 0)].fg,
            base().fg.unwrap(),
            "{mode:?}: column {col}"
        );
    }
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac7_selection_is_not_combined_with_syntax_colours() {
    ac7_check(Mode::Syntax, vec![]);
}

#[test]
fn ac7_selection_is_not_combined_without_syntax() {
    ac7_check(Mode::Plain, vec![]);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac7_selection_wins_over_an_overlapping_range_with_syntax() {
    let overlapping = range((0, 0), (0, 9), Style::default().bg(GREEN));
    ac7_check(Mode::Syntax, vec![overlapping]);
}

#[test]
fn ac7_selection_wins_over_an_overlapping_range_without_syntax() {
    let overlapping = range((0, 0), (0, 9), Style::default().bg(GREEN));
    ac7_check(Mode::Plain, vec![overlapping]);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac8_range_over_whitespace_applies_its_style_with_syntax() {
    ac8_check(Mode::Syntax);
}

#[test]
fn ac8_range_over_whitespace_applies_its_style_without_syntax() {
    ac8_check(Mode::Plain);
}

fn ac8_check(mode: Mode) {
    // Indentation, spaces between tokens and trailing spaces carry no token style of their own.
    let text = "    let x =   1;    \nz";
    let reference = render_with(text, mode, vec![]);
    let style = Style::default()
        .bg(GREEN)
        .add_modifier(Modifier::UNDERLINED)
        .underline_color(Color::Red);
    let buf = render_with(text, mode, vec![range((0, 0), (0, 19), style)]);

    for col in [0u16, 1, 2, 3, 11, 12, 13, 16, 17, 18, 19] {
        let cell = &buf[(col, 0)];
        assert_eq!(cell.symbol(), " ", "column {col} is whitespace");
        assert_eq!(cell.bg, GREEN, "{mode:?}: background of column {col}");
        assert!(cell.modifier.contains(Modifier::UNDERLINED), "column {col}");
        assert_eq!(cell.underline_color, Color::Red, "column {col}");
    }
    assert_layered(&reference, &buf, 0..1, style, |_, col| col < 20);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac8_range_past_the_end_of_the_text_with_syntax() {
    ac8_past_end_check(Mode::Syntax);
}

#[test]
fn ac8_range_past_the_end_of_the_text_without_syntax() {
    ac8_past_end_check(Mode::Plain);
}

fn ac8_past_end_check(mode: Mode) {
    // The range ends far beyond the last character of `let x = 1;` (columns 0 to 9). It styles
    // the text it covers; the cells past the text are not drawn by edtui (painting a whole row
    // is left to the embedding program), so they stay as they are without the range.
    let reference = render_with(LET_LINE, mode, vec![]);
    let style = Style::default()
        .bg(GREEN)
        .add_modifier(Modifier::UNDERLINED);
    let buf = render_with(LET_LINE, mode, vec![range((0, 4), (0, 30), style)]);

    assert_layered(&reference, &buf, 0..2, style, |row, col| {
        row == 0 && (4..10).contains(&col)
    });
}

/// `中` is one character drawn in two screen columns.
const WIDE: &str = "中中 = 1; let q = 2;\nz";

fn ac6_wide_check(mode: Mode) {
    // Characters 8 to 10 are `let`; the two wide characters before them push it to screen
    // columns 10 to 12.
    let reference = render_with(WIDE, mode, vec![]);
    let style = Style::default().bg(Color::Red);
    let buf = render_with(WIDE, mode, vec![range((0, 8), (0, 10), style)]);

    let styled: String = (0..WIDTH)
        .filter(|&x| buf[(x, 0)].bg == Color::Red)
        .map(|x| buf[(x, 0)].symbol().to_string())
        .collect();
    assert_eq!(
        styled, "let",
        "{mode:?}: only the cells of `let` are styled"
    );
    assert_eq!(text_of(&buf, 0, 10..13), "let");
    assert_layered(&reference, &buf, 0..1, style, |_, col| {
        (10..=12).contains(&col)
    });
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac6_range_columns_are_character_indices_after_wide_characters_with_syntax() {
    ac6_wide_check(Mode::Syntax);
}

#[test]
fn ac6_range_columns_are_character_indices_after_wide_characters_without_syntax() {
    ac6_wide_check(Mode::Plain);
}

/// Overlapping ranges: a background over the whole line, an underline over `x = 1` and a
/// foreground over `x` given last, each patched over the result of the ranges before it.
fn ac9_check(mode: Mode) {
    let reference = render_with(LET_LINE, mode, vec![]);
    let line = Style::default().bg(GREEN);
    let words = Style::default()
        .add_modifier(Modifier::UNDERLINED)
        .underline_color(Color::Red)
        .bg(Color::Blue);
    let mark = Style::default().fg(Color::Magenta);
    let buf = render_with(
        LET_LINE,
        mode,
        vec![
            range((0, 0), (0, 9), line),
            range((0, 4), (0, 8), words),
            range((0, 4), (0, 4), mark),
        ],
    );

    for col in 0..WIDTH {
        let reference_cell = &reference[(col, 0)];
        let expected = match col {
            4 => layered(&layered(&layered(reference_cell, line), words), mark),
            5..=8 => layered(&layered(reference_cell, line), words),
            0..=3 | 9 => layered(reference_cell, line),
            _ => reference_cell.clone(),
        };
        assert_eq!(
            &buf[(col, 0)],
            &expected,
            "{mode:?}: cell at column {col} ({:?})",
            reference_cell.symbol()
        );
    }
}

/// Two ranges over the same cells setting the same field: the one given last wins.
fn ac9_order_check(mode: Mode) {
    let reference = render_with(LET_LINE, mode, vec![]);
    let first = Style::default()
        .bg(GREEN)
        .add_modifier(Modifier::UNDERLINED);
    let second = Style::default().bg(Color::Blue);
    let buf = render_with(
        LET_LINE,
        mode,
        vec![range((0, 0), (0, 9), first), range((0, 0), (0, 9), second)],
    );
    for col in 0..10 {
        let cell = &buf[(col, 0)];
        assert_eq!(cell.bg, Color::Blue, "{mode:?}: background of column {col}");
        assert!(
            cell.modifier.contains(Modifier::UNDERLINED),
            "{mode:?}: the first range's underline stays at column {col}"
        );
        assert_eq!(cell.fg, reference[(col, 0)].fg, "{mode:?}: column {col}");
    }
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac9_overlapping_ranges_layer_in_order_with_syntax() {
    ac9_check(Mode::Syntax);
}

#[test]
fn ac9_overlapping_ranges_layer_in_order_without_syntax() {
    ac9_check(Mode::Plain);
}

#[cfg(feature = "syntax-highlighting")]
#[test]
fn ac9_later_range_wins_on_the_same_field_with_syntax() {
    ac9_order_check(Mode::Syntax);
}

#[test]
fn ac9_later_range_wins_on_the_same_field_without_syntax() {
    ac9_order_check(Mode::Plain);
}
