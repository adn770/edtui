use crate::helper::{cells, split_str_at};
use ratatui_core::text::Span;

#[derive(Default)]
pub(crate) struct LineWrapper;

impl LineWrapper {
    /// Splits a line into the rows it is drawn on (see [`Self::wrap_rows`]), with tab stops
    /// every `tab_width` columns from the start of the line. Each row lists, for every
    /// character drawn on it, the index in `line` of the character it is drawn for and its
    /// width. A tab is drawn as several blanks and may continue on the next row. A control
    /// character's notation that does not fit in the columns left on a row starts the next
    /// row; only one wider than a whole row continues on the rows after it.
    pub(crate) fn wrap_line(
        line: &[char],
        max_width: usize,
        tab_width: usize,
    ) -> Vec<Vec<(usize, usize)>> {
        let mut rows = Vec::new();
        let mut row = Vec::new();
        let mut row_width = 0;

        // Starts a new row when `width` more columns do not fit on the current one; a
        // character on a row of its own stays there, however wide.
        let make_room = |rows: &mut Vec<_>, row: &mut Vec<_>, row_width: &mut usize, width| {
            if *row_width + width > max_width && !row.is_empty() {
                rows.push(std::mem::take(row));
                *row_width = 0;
            }
        };

        for cell in cells(line.iter().copied(), tab_width) {
            if cell.is_notation() {
                make_room(&mut rows, &mut row, &mut row_width, cell.width);
            }
            let width = cell.drawn_char_width();
            for _ in 0..cell.drawn_len() {
                make_room(&mut rows, &mut row, &mut row_width, width);
                row.push((cell.index, width));
                row_width += width;
            }
        }

        if !row.is_empty() {
            rows.push(row);
        }

        rows
    }

    /// Splits the spans of a line's drawn text (with tabs and control characters already
    /// replaced, see [`crate::helper::Cell::push_visible`]) into the `rows` [`Self::wrap_line`] found for the
    /// line, so the drawing, the cursor and the mouse share one layout.
    pub(crate) fn wrap_rows<'a>(
        spans: Vec<Span<'a>>,
        rows: &[Vec<(usize, usize)>],
    ) -> Vec<Vec<Span<'a>>> {
        let mut wrapped = Vec::with_capacity(rows.len());
        let mut row = Vec::new();
        let mut row_index = 0;
        let mut left = rows.first().map_or(usize::MAX, Vec::len);

        for span in spans {
            let mut rest = span.content.into_owned();
            while !rest.is_empty() {
                let len = rest.chars().count();
                if len <= left || row_index + 1 >= rows.len() {
                    left = left.saturating_sub(len);
                    row.push(Span::styled(rest, span.style));
                    break;
                }
                let (head, tail) = split_str_at(&rest, left);
                if !head.is_empty() {
                    row.push(Span::styled(head, span.style));
                }
                wrapped.push(std::mem::take(&mut row));
                row_index += 1;
                left = rows.get(row_index).map_or(usize::MAX, Vec::len);
                rest = tail;
            }
        }

        if !row.is_empty() {
            wrapped.push(row);
        }

        wrapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(spans: Vec<Span<'_>>, max_width: usize) -> Vec<Vec<Span<'_>>> {
        let line: Vec<char> = spans.iter().flat_map(|s| s.content.chars()).collect();
        let rows = LineWrapper::wrap_line(&line, max_width, 4);
        LineWrapper::wrap_rows(spans, &rows)
    }

    #[test]
    fn test_wrap_spans() {
        let spans = vec![Span::raw("Hello"), Span::raw("World")];
        let wrapped_spans = wrap(spans, 3);

        assert_eq!(wrapped_spans[0], vec![Span::raw("Hel")]);
        assert_eq!(wrapped_spans[1], vec![Span::raw("lo"), Span::raw("W")]);
        assert_eq!(wrapped_spans[2], vec![Span::raw("orl")]);
        assert_eq!(wrapped_spans[3], vec![Span::raw("d")]);
    }

    #[test]
    fn test_wrap_spans_with_emoji() {
        let spans = vec![Span::raw("Hell🙂!")];
        let wrapped_spans = wrap(spans, 4);

        assert_eq!(wrapped_spans[0], vec![Span::raw("Hell")]);
        assert_eq!(wrapped_spans[1], vec![Span::raw("🙂!")]);
    }

    #[test]
    fn test_line_wrapper_row_count() {
        let line: Vec<char> = "abcde".chars().collect();
        assert_eq!(LineWrapper::wrap_line(&line, 3, 4).len(), 2);

        let line: Vec<char> = "abcdef".chars().collect();
        assert_eq!(LineWrapper::wrap_line(&line, 3, 4).len(), 2);
    }
}
