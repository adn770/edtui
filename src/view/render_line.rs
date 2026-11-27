use ratatui_core::{
    buffer::Buffer,
    layout::{Position, Rect},
    text::{Line, Span},
    widgets::Widget,
};

use crate::{helper::rect_indent_y, Index2};

use super::internal::find_position_in_wrapped_spans;

/// An internal data type that represents a line for rendering.
/// A vector of spans represents a line. Wrapped lines consist
/// of an array of lines.
pub(super) enum RenderLine<'a> {
    Wrapped(Vec<Vec<Span<'a>>>),
    Single(Vec<Span<'a>>),
}

impl RenderLine<'_> {
    pub(super) fn num_lines(&self) -> usize {
        match self {
            RenderLine::Wrapped(lines) => lines.len().max(1),
            RenderLine::Single(_) => 1,
        }
    }

    /// Transforms the cursor's place in the line to its screen position: `cursor_x` is the
    /// screen column where the cursor's character starts and `drawn_chars` the number of
    /// characters drawn before it, both from the start of the line, with the first `offset_x`
    /// columns scrolled out of view. A single line needs only the column; a wrapped line
    /// needs the count (see [`crate::helper::drawn_char_count`]).
    pub(super) fn screen_position(
        &self,
        cursor_x: usize,
        drawn_chars: usize,
        offset_x: usize,
        area: Rect,
    ) -> Position {
        let index2 = match self {
            RenderLine::Wrapped(lines) => {
                find_position_in_wrapped_spans(lines, drawn_chars, area.width as usize)
            }
            RenderLine::Single(_) => Index2::new(0, cursor_x.saturating_sub(offset_x)),
        };

        Position::new(
            area.left() + (index2.col as u16).min(area.width),
            area.top() + index2.row as u16,
        )
    }

    pub(super) fn render(self, mut area: Rect, buf: &mut Buffer) {
        match self {
            RenderLine::Wrapped(lines) => {
                for line in lines {
                    if area.height == 0 {
                        break;
                    }

                    render_line(area, buf, line);
                    area = rect_indent_y(area, 1);
                }
            }
            RenderLine::Single(line) => render_line(area, buf, line),
        }
    }
}

fn render_line(area: Rect, buf: &mut Buffer, line: Vec<Span>) {
    Line::from(line).render(area, buf);
}
