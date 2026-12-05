use jagged::index::RowIndex;
use ratatui_core::{layout::Rect, text::Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{EditorMode, EditorState, Index2, Lines};

/// Inserts a character into the lines data at the given `index`.
///
/// Returns whether the character was inserted. It is not when `index.row`
/// lies past the end of `lines` (beyond the row just after the last one,
/// which gets a new empty line).
pub(crate) fn insert_char(
    lines: &mut Lines,
    index: &mut Index2,
    ch: char,
    skip_move: bool,
) -> bool {
    if lines.len() == index.row {
        lines.push(Vec::new());
    }
    if ch == '\n' {
        line_break(lines, index);
    } else {
        let Some(len_col) = lines.len_col(index.row) else {
            return false;
        };
        if index.col > len_col {
            index.col = len_col.saturating_sub(1);
        }
        lines.insert(*index, ch);
        if !skip_move {
            index.col += 1;
        }
    }
    true
}

/// Inserts a string into the lines data at the given `index`.
pub(crate) fn insert_str(lines: &mut Lines, index: &mut Index2, text: &str) {
    for (i, ch) in text.chars().enumerate() {
        let is_last = i == text.len().saturating_sub(1);
        insert_char(lines, index, ch, is_last);
    }
}

/// Appends a string into the lines data next to a given `index`.
pub(crate) fn append_str(lines: &mut Lines, index: &mut Index2, text: &str) {
    if !lines.is_empty() && lines.len_col(index.row).unwrap_or_default() > 0 {
        index.col += 1;
    }
    for ch in text.chars() {
        insert_char(lines, index, ch, false);
    }
    index.col = index.col.saturating_sub(1);
}

/// Inserts a line break at a given index. Forces a splitting of lines if
/// the index is in the middle of a line.
pub(crate) fn line_break(lines: &mut Lines, index: &mut Index2) {
    if index.col == 0 {
        lines.insert(RowIndex::new(index.row), vec![]);
    } else if index.col >= lines.len_col(index.row).unwrap_or_default() {
        if index.row == lines.len() {
            lines.insert(RowIndex::new(index.row), vec![]);
        } else {
            lines.insert(RowIndex::new(index.row + 1), vec![]);
        }
    } else {
        let mut rest = lines.split_off(*index);
        lines.append(&mut rest);
    }
    index.row += 1;
    index.col = 0;
}

/// Returns the maximum permissible column value. In normal mode
/// the limit is `len() - 1`, in visual and insert mode the limit is `len()`.
pub(crate) fn max_col(lines: &Lines, index: &Index2, mode: EditorMode) -> usize {
    if mode == EditorMode::Normal {
        max_col_normal(lines, index)
    } else {
        max_col_insert(lines, index)
    }
}

/// Returns the maximum permissible column value.
pub(crate) fn max_col_normal(lines: &Lines, index: &Index2) -> usize {
    if lines.is_empty() {
        return 0;
    }
    let Some(len_col) = lines.len_col(index.row) else {
        return 0;
    };
    len_col.saturating_sub(1)
}

/// Returns the maximum permissible column value.
pub(crate) fn max_col_insert(lines: &Lines, index: &Index2) -> usize {
    if lines.is_empty() {
        return 0;
    }
    lines.len_col(index.row).unwrap_or_default()
}

/// Returns the maximum permissible column value. In normal or visual
/// mode the limit is `len() - 1`, in insert mode the limit is `len()`.
pub(crate) fn max_row(state: &EditorState) -> usize {
    if state.mode == EditorMode::Insert {
        state.lines.len()
    } else {
        state.lines.len().saturating_sub(1)
    }
}

/// Skip whitespaces moving to the right. Stop at the end of the line.
pub(crate) fn skip_whitespace(lines: &Lines, index: &mut Index2) {
    if let Some(line) = lines.get(RowIndex::new(index.row)) {
        for (i, &ch) in line.iter().enumerate().skip(index.col) {
            if !ch.is_ascii_whitespace() {
                index.col = i;
                break;
            }
        }
    }
}

/// Skip empty lines.
pub(crate) fn skip_empty_lines(lines: &Lines, row_index: &mut usize) {
    for line in lines.iter_row().skip(*row_index) {
        if !line.is_empty() {
            break;
        }
        *row_index += 1;
    }
}

/// Skip whitespaces moving to the left. Stop at the start of the line.
pub(crate) fn skip_whitespace_rev(lines: &Lines, index: &mut Index2) {
    if let Some(line) = lines.get(RowIndex::new(index.row)) {
        let skip = line.len().saturating_sub(index.col + 1);
        for &ch in line.iter().rev().skip(skip) {
            if !ch.is_ascii_whitespace() {
                break;
            }
            index.col = index.col.saturating_sub(1);
        }
    }
}

/// Get the number of columns in the current line.
#[must_use]
pub(crate) fn len_col(state: &EditorState) -> usize {
    state.lines.len_col(state.cursor.row).unwrap_or_default()
}

/// Checks whether an index is out of bounds of the `Lines` buffer.
pub(crate) fn is_out_of_bounds(lines: &Lines, index: &Index2) -> bool {
    if index.row >= lines.len() {
        return true;
    }

    if index.col >= lines.len_col_unchecked(index.row) {
        return true;
    }

    false
}

/// Finds the index of the matching (closing or opening) bracket from a given starting point.
#[must_use]
pub(crate) fn find_matching_bracket(lines: &Lines, index: Index2) -> Option<Index2> {
    let &opening_bracket = lines.get(index)?;

    let (closing_bracket, reverse) = match opening_bracket {
        '{' => ('}', false),
        '}' => ('{', true),
        '(' => (')', false),
        ')' => ('(', true),
        '[' => (']', false),
        ']' => ('[', true),
        _ => return None,
    };

    let mut counter = 0;

    let iter: Box<dyn Iterator<Item = (Option<&char>, Index2)>> = if reverse {
        Box::new(lines.iter().from(index).rev().skip(1))
    } else {
        Box::new(lines.iter().from(index).skip(1))
    };

    for (value, index) in iter {
        let Some(&value) = value else { continue };

        if value == opening_bracket {
            counter += 1;
        }

        if value == closing_bracket {
            if counter == 0 {
                return Some(index);
            }
            counter -= 1;
        }
    }

    None
}

/// How a character of a line is drawn on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glyph {
    /// A tab: blanks up to the next tab stop.
    Tab,
    /// A C0 control character or DEL, in caret notation (`^[`, `^?`).
    Caret(char),
    /// A C1 control character, as its code in angle brackets (`<9b>`).
    Hex(u32),
    /// Any other character, drawn as itself.
    Plain(char),
}

impl Glyph {
    /// The single place that decides how each character is drawn.
    fn of(ch: char) -> Self {
        match ch {
            '\t' => Self::Tab,
            '\u{0}'..='\u{1f}' => Self::Caret(char::from(b'@' + ch as u8)),
            '\u{7f}' => Self::Caret('?'),
            '\u{80}'..='\u{9f}' => Self::Hex(ch as u32),
            _ => Self::Plain(ch),
        }
    }

    /// The number of columns the glyph takes when it starts in screen column `col`. A
    /// `tab_width` of 0 draws a tab as nothing, as edtui did before tab stops.
    fn width(self, col: usize, tab_width: usize) -> usize {
        match self {
            Self::Tab if tab_width == 0 => 0,
            Self::Tab => tab_width - col % tab_width,
            Self::Caret(_) => 2,
            Self::Hex(_) => 4,
            Self::Plain(ch) => ch.width().unwrap_or(0),
        }
    }

    /// Appends the text drawn for the glyph when it takes `width` columns.
    fn push(self, out: &mut String, width: usize) {
        match self {
            Self::Tab => out.extend(std::iter::repeat_n(' ', width)),
            Self::Caret(c) => {
                out.push('^');
                out.push(c);
            }
            Self::Hex(code) => out.push_str(&format!("<{code:02x}>")),
            Self::Plain(ch) => out.push(ch),
        }
    }
}

/// A character of a line as laid out on screen, with tab stops measured from the start of the
/// line (see [`cells`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The index of the character in the line.
    pub(crate) index: usize,
    /// The screen column where the character starts, counted from the start of the line.
    pub(crate) start: usize,
    /// The number of columns the character takes.
    pub(crate) width: usize,
    glyph: Glyph,
}

impl Cell {
    /// The screen column right after the character.
    pub(crate) fn end(&self) -> usize {
        self.start + self.width
    }

    /// Whether the character is drawn as a caret or hexadecimal notation (`^[`, `<9b>`), which
    /// a wrapped line keeps whole on one row.
    pub(crate) fn is_notation(&self) -> bool {
        matches!(self.glyph, Glyph::Caret(_) | Glyph::Hex(_))
    }

    /// The number of characters drawn for the character: one for a character drawn as
    /// itself, one per column for a tab or a control character's notation.
    pub(crate) fn drawn_len(&self) -> usize {
        match self.glyph {
            Glyph::Plain(_) => 1,
            Glyph::Tab | Glyph::Caret(_) | Glyph::Hex(_) => self.width,
        }
    }

    /// The number of columns each character drawn for the character takes.
    pub(crate) fn drawn_char_width(&self) -> usize {
        match self.glyph {
            Glyph::Plain(_) => self.width,
            Glyph::Tab | Glyph::Caret(_) | Glyph::Hex(_) => 1,
        }
    }

    /// Appends to `out` the text drawn for the character right of screen column `edge`. A
    /// tab becomes spaces up to its stop, a C0 control character or DEL its caret notation
    /// (`^@` to `^_`, `^?`), a C1 control character its code in angle brackets (`<80>` to
    /// `<9f>`). When `edge` falls inside the character, the columns right of it show the
    /// remaining part of a tab or a notation, or blanks for a wide character.
    pub(crate) fn push_visible(&self, out: &mut String, edge: usize) {
        if self.start >= edge {
            self.glyph.push(out, self.width);
        } else if self.end() > edge {
            let cut = edge - self.start;
            if let Glyph::Plain(_) = self.glyph {
                out.extend(std::iter::repeat_n(' ', self.width - cut));
            } else {
                let mut drawn = String::new();
                self.glyph.push(&mut drawn, self.width);
                out.extend(drawn.chars().skip(cut));
            }
        }
    }
}

/// Lays out the characters of a line from screen column 0, with tab stops every `tab_width`
/// columns and control characters in caret or hexadecimal notation.
pub(crate) fn cells(
    chars: impl IntoIterator<Item = char>,
    tab_width: usize,
) -> impl Iterator<Item = Cell> {
    chars
        .into_iter()
        .enumerate()
        .scan(0, move |col, (index, ch)| {
            let glyph = Glyph::of(ch);
            let start = *col;
            let width = glyph.width(start, tab_width);
            *col += width;
            Some(Cell {
                index,
                start,
                width,
                glyph,
            })
        })
}

/// Determines the screen width of a line drawn from column 0 (see [`cells`]).
pub(crate) fn chars_width(chars: &[char], tab_width: usize) -> usize {
    cells(chars.iter().copied(), tab_width)
        .last()
        .map_or(0, |cell| cell.end())
}

/// Returns the screen column where character `col` of `line` starts and the number of columns
/// it takes. Positions past the end of the line take one column each, as a cursor there does.
pub(crate) fn display_cell(line: &[char], col: usize, tab_width: usize) -> (usize, usize) {
    match cells(line.iter().copied(), tab_width).nth(col) {
        Some(cell) => (cell.start, cell.width),
        None => (chars_width(line, tab_width) + (col - line.len()), 1),
    }
}

/// Returns the character of `line` drawn in screen column `x`, counted from the start of the
/// line: the inverse of [`display_cell`]. Columns past the end of the line count one
/// character each, as positions there do.
pub(crate) fn char_at_column(line: &[char], x: usize, tab_width: usize) -> usize {
    let mut end = 0;
    for cell in cells(line.iter().copied(), tab_width) {
        if x < cell.end() {
            return cell.index;
        }
        end = cell.end();
    }
    line.len() + (x - end)
}

/// Counts the characters drawn, from the start of the line, for the characters of `line`
/// before position `col` (see [`Cell::drawn_len`]). Positions past the end of the line count
/// one each.
///
/// Wrapped rows are found by counting drawn characters rather than columns, because a row
/// may end short of the view's width when the wide character or the control character's
/// notation after it moved to the next row.
pub(crate) fn drawn_char_count(line: &[char], col: usize, tab_width: usize) -> usize {
    let in_line = col.min(line.len());
    let drawn: usize = cells(line[..in_line].iter().copied(), tab_width)
        .map(|cell| cell.drawn_len())
        .sum();
    drawn + (col - in_line)
}

/// Determines the screen width of a span of drawn text (see [`Cell::push_visible`]).
pub(crate) fn span_width(s: &Span) -> usize {
    s.content.as_ref().width()
}

/// Splits span into two at an index. Other than [`str::split_at`], this method
/// does not fail on splits outside of unicode character boundaries.
pub(crate) fn split_str_at<T: AsRef<str>>(s: T, mid: usize) -> (String, String) {
    let mut chars = s.as_ref().chars();
    let first_half: String = chars.by_ref().take(mid).collect();
    let second_half: String = chars.collect();

    (first_half, second_half)
}

pub(crate) fn rect_indent_y(rect: Rect, offset: usize) -> Rect {
    Rect {
        y: rect.y.saturating_add(offset as u16),
        height: rect.height.saturating_sub(offset as u16),
        ..rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_lines() -> Lines {
        Lines::from("Hello World!\n\n123.")
    }

    #[test]
    fn test_skip_whitespace() {
        let lines = Lines::from("  World!");
        let mut index = Index2::new(0, 0);

        skip_whitespace(&lines, &mut index);
        assert_eq!(index.col, 2);

        skip_whitespace(&lines, &mut index);
        assert_eq!(index.col, 2);
    }

    #[test]
    fn test_skip_empty_lines() {
        let lines = test_lines();

        let mut row_index = 0;
        skip_empty_lines(&lines, &mut row_index);
        assert_eq!(row_index, 0);

        let mut row_index = 1;
        skip_empty_lines(&lines, &mut row_index);
        assert_eq!(row_index, 2);

        let mut row_index = 2;
        skip_empty_lines(&lines, &mut row_index);
        assert_eq!(row_index, 2);
    }

    #[test]
    fn test_skip_whitespace_rev() {
        let lines = Lines::from("  x World!");
        let mut index = Index2::new(0, 3);

        skip_whitespace_rev(&lines, &mut index);
        assert_eq!(index.col, 2);

        skip_whitespace_rev(&lines, &mut index);
        assert_eq!(index.col, 2);

        index.col = 1;
        skip_whitespace_rev(&lines, &mut index);
        assert_eq!(index.col, 0);
    }

    #[test]
    fn test_insert_str() {
        let mut lines = test_lines();
        let mut index = Index2::new(0, 5);

        insert_str(&mut lines, &mut index, ",\n");
        assert_eq!(index, Index2::new(1, 0));
        assert_eq!(lines, Lines::from("Hello,\n World!\n\n123."));
    }

    #[test]
    fn test_insert_char() {
        let mut lines = test_lines();
        let mut index = Index2::new(0, 5);

        insert_char(&mut lines, &mut index, '?', false);
        assert_eq!(index, Index2::new(0, 6));
        assert_eq!(lines, Lines::from("Hello? World!\n\n123."));
    }

    #[test]
    fn test_insert_char_out_of_bounds() {
        let mut lines = test_lines();
        let mut index = Index2::new(99, 0);

        insert_char(&mut lines, &mut index, '?', false);
        assert_eq!(index, Index2::new(99, 0));
        assert_eq!(lines, Lines::from("Hello World!\n\n123."));
    }

    #[test]
    fn test_append_str() {
        let mut lines = test_lines();
        let mut index = Index2::new(0, 5);

        append_str(&mut lines, &mut index, ",\n");
        assert_eq!(index, Index2::new(1, 0));
        assert_eq!(lines, Lines::from("Hello ,\nWorld!\n\n123."));

        let mut lines = test_lines();
        let mut index = Index2::new(1, 0);
        append_str(&mut lines, &mut index, "abc");
        assert_eq!(index, Index2::new(1, 2));
        assert_eq!(lines, Lines::from("Hello World!\nabc\n123."));
    }

    #[test]
    fn test_find_matching_bracket() {
        let cursor = Index2::new(0, 0);
        let lines = Lines::from("{ab\n{{}}c}d");

        let closing_bracket = find_matching_bracket(&lines, cursor);
        assert_eq!(closing_bracket, Some(Index2::new(1, 5)));

        let cursor = Index2::new(1, 5);
        let closing_bracket = find_matching_bracket(&lines, cursor);
        assert_eq!(closing_bracket, Some(Index2::new(0, 0)));
    }
}
