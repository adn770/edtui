use jagged::Index2;

use crate::Lines;

use super::selection::Selection;

/// Represents the state of a search operation
/// Including the search pattern, matched indices and selected index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct SearchState {
    pub(crate) start_cursor: Index2,
    pub(crate) pattern: String,
    pub(crate) matches: Vec<Index2>,
    pub(crate) selected_index: Option<usize>,
}

impl SearchState {
    pub(crate) fn len(&self) -> usize {
        self.pattern.chars().count()
    }

    pub(crate) fn start(&mut self, start_cursor: Index2) {
        self.clear();
        self.start_cursor = start_cursor;
    }

    pub(crate) fn clear(&mut self) {
        self.pattern.clear();
        self.matches.clear();
    }

    /// Finds every match of the pattern in `lines`, with smartcase: a pattern
    /// containing an upper-case character matches exactly, any other pattern
    /// matches regardless of case.
    pub(crate) fn trigger_search(&mut self, lines: &Lines) {
        let pattern: Vec<char> = self.pattern.chars().collect();
        let chars_match = if pattern.iter().any(|ch| ch.is_uppercase()) {
            exact_eq
        } else {
            caseless_eq
        };
        self.matches = find_matches(lines, &pattern, chars_match);
    }

    pub(crate) fn push_char(&mut self, ch: char) {
        self.pattern.push(ch);
    }

    pub(crate) fn remove_char(&mut self) {
        self.pattern.pop();
    }

    pub(crate) fn first(&mut self) -> Option<&Index2> {
        for (i, index) in self.matches.iter().enumerate() {
            if index >= &self.start_cursor {
                self.selected_index = Some(i);
                return Some(index);
            }
        }
        match self.matches.first() {
            Some(index) => {
                self.selected_index = Some(0);
                Some(index)
            }
            None => None,
        }
    }

    pub(crate) fn current(&self) -> Option<&Index2> {
        self.selected_index.and_then(|i| self.matches.get(i))
    }

    pub(crate) fn next(&mut self) -> Option<&Index2> {
        if let Some(selected) = self.selected_index {
            let new_selected = if selected + 1 >= self.matches.len() {
                0
            } else {
                selected + 1
            };
            self.selected_index = Some(new_selected);
            return self.matches.get(new_selected);
        }
        None
    }

    pub(crate) fn previous(&mut self) -> Option<&Index2> {
        let len = self.matches.len();
        if len == 0 {
            return None;
        }

        let new_selected = match self.selected_index {
            Some(0) | None => len - 1,
            Some(i) => i - 1,
        };

        self.selected_index = Some(new_selected);
        self.matches.get(new_selected)
    }
}

/// Positions of the disjoint matches of `pattern` in `lines`, row by row and
/// left to right; a match never spans a line break.
fn find_matches(
    lines: &Lines,
    pattern: &[char],
    chars_match: fn(char, char) -> bool,
) -> Vec<Index2> {
    let mut matches = Vec::new();
    if pattern.is_empty() {
        return matches;
    }
    for (row, line) in lines.iter_row().enumerate() {
        let mut col = 0;
        while let Some(window) = line.get(col..col + pattern.len()) {
            if window.iter().zip(pattern).all(|(&a, &b)| chars_match(a, b)) {
                matches.push(Index2::new(row, col));
                col += pattern.len();
            } else {
                col += 1;
            }
        }
    }
    matches
}

fn exact_eq(a: char, b: char) -> bool {
    a == b
}

/// Equal characters match, and so do characters whose lower-case forms are
/// the same single character; forms that change length are not expanded, so
/// a match always has the pattern's length.
fn caseless_eq(a: char, b: char) -> bool {
    a == b || matches!((single_lowercase(a), single_lowercase(b)), (Some(a), Some(b)) if a == b)
}

fn single_lowercase(ch: char) -> Option<char> {
    let mut lower = ch.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(lower), None) => Some(lower),
        _ => None,
    }
}

impl From<&SearchState> for Option<Selection> {
    fn from(value: &SearchState) -> Self {
        value
            .selected_index
            .and_then(|index| value.matches.get(index))
            .map(|&start| {
                let end = Index2::new(start.row, start.col + value.len().saturating_sub(1));
                Selection::new(start, end)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::search::{AppendCharToSearch, RemoveCharFromSearch, StartSearch};
    use crate::actions::Execute;
    use crate::events::{KeyEventHandler, KeyInput};
    use crate::{EditorMode, EditorState};

    /// Positions of all matches of `pattern` in `text`, as (row, col).
    fn find(text: &str, pattern: &str) -> Vec<(usize, usize)> {
        let mut search = SearchState {
            pattern: pattern.to_string(),
            ..Default::default()
        };
        search.trigger_search(&Lines::from(text));
        search.matches.iter().map(|i| (i.row, i.col)).collect()
    }

    /// Types `pattern` into the search of a state holding `text`.
    fn typed(text: &str, pattern: &str) -> EditorState {
        let mut state = EditorState::new(Lines::from(text));
        StartSearch.execute(&mut state);
        for ch in pattern.chars() {
            AppendCharToSearch(ch).execute(&mut state);
        }
        state
    }

    fn matches_of(state: &EditorState) -> Vec<(usize, usize)> {
        state
            .search
            .matches
            .iter()
            .map(|i| (i.row, i.col))
            .collect()
    }

    /// Feeds `/`, the pattern, Enter, as the vim key handler receives them.
    fn vim_search(handler: &mut KeyEventHandler, state: &mut EditorState, pattern: &str) {
        handler.on_event(KeyInput::new('/'), state);
        for ch in pattern.chars() {
            handler.on_event(KeyInput::new(ch), state);
        }
        handler.on_event(KeyInput::new(crossterm::event::KeyCode::Enter), state);
    }

    fn cursor(state: &EditorState) -> (usize, usize) {
        (state.cursor.row, state.cursor.col)
    }

    /// Selection (start, end) made from the selected match of `state`.
    fn selection_of(state: &EditorState) -> Option<(Index2, Index2)> {
        let selection: Option<crate::state::selection::Selection> = (&state.search).into();
        selection.map(|s| (s.start(), s.end()))
    }

    const FOO: &str = "foo Foo FOO";

    #[test]
    fn ac1_lower_case_pattern_matches_any_case() {
        assert_eq!(find(FOO, "foo"), vec![(0, 0), (0, 4), (0, 8)]);
    }

    #[test]
    fn ac2_pattern_with_upper_case_matches_exactly() {
        assert_eq!(find(FOO, "Foo"), vec![(0, 4)]);
        assert_eq!(find(FOO, "FOO"), vec![(0, 8)]);
    }

    #[test]
    fn ac3_rule_looks_at_whole_pattern() {
        assert_eq!(find("fOo foo Foo fOo", "fOo"), vec![(0, 0), (0, 12)]);
    }

    #[test]
    fn ac4_pattern_without_letters_matches_as_before() {
        assert_eq!(find("x1 X1 1", "1"), vec![(0, 1), (0, 4), (0, 6)]);
        assert_eq!(find("a-b A-B", "-"), vec![(0, 1), (0, 5)]);
        assert_eq!(find("a  b", "  "), vec![(0, 1)]);
        assert_eq!(find("1.5 1,5", "1.5"), vec![(0, 0)]);
    }

    #[test]
    fn ac4_digits_with_lower_case_letters_stay_case_insensitive() {
        assert_eq!(find("1a 1A", "1a"), vec![(0, 0), (0, 3)]);
    }

    #[test]
    fn ac5_non_ascii_letters_follow_the_rule() {
        let text = "Émile émile";
        assert_eq!(find(text, "émile"), vec![(0, 0), (0, 6)]);
        assert_eq!(find(text, "Émile"), vec![(0, 0)]);
        assert_eq!(find("é É", "é"), vec![(0, 0), (0, 2)]);
        assert_eq!(find("é É", "É"), vec![(0, 2)]);
    }

    #[test]
    fn ac6_positions_are_characters_in_order_across_lines() {
        let text = "ab foo\nFoo x foo\n\nFOO";
        assert_eq!(find(text, "foo"), vec![(0, 3), (1, 0), (1, 6), (3, 0)]);
    }

    #[test]
    fn ac6_columns_count_characters_not_bytes() {
        assert_eq!(find("éé Foo", "foo"), vec![(0, 3)]);
    }

    #[test]
    fn ac6_overlapping_occurrences_give_disjoint_matches() {
        assert_eq!(find("aaa", "aa"), vec![(0, 0)]);
        assert_eq!(find("aAaA", "aa"), vec![(0, 0), (0, 2)]);
    }

    #[test]
    fn ac6_matches_do_not_span_lines() {
        assert_eq!(find("fo\nO", "foo"), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn ac7_typing_upper_case_narrows_and_deleting_widens() {
        let mut state = typed(FOO, "fo");
        assert_eq!(matches_of(&state), vec![(0, 0), (0, 4), (0, 8)]);

        AppendCharToSearch('O').execute(&mut state);
        assert_eq!(state.search.pattern, "foO");
        assert_eq!(matches_of(&state), Vec::<(usize, usize)>::new());

        RemoveCharFromSearch.execute(&mut state);
        assert_eq!(state.search.pattern, "fo");
        assert_eq!(matches_of(&state), vec![(0, 0), (0, 4), (0, 8)]);
    }

    #[test]
    fn ac7_upper_case_early_in_pattern_narrows_until_removed() {
        let mut state = typed(FOO, "F");
        assert_eq!(matches_of(&state), vec![(0, 4), (0, 8)]);
        AppendCharToSearch('o').execute(&mut state);
        assert_eq!(matches_of(&state), vec![(0, 4)]);
        RemoveCharFromSearch.execute(&mut state);
        RemoveCharFromSearch.execute(&mut state);
        AppendCharToSearch('f').execute(&mut state);
        assert_eq!(matches_of(&state), vec![(0, 0), (0, 4), (0, 8)]);
    }

    #[test]
    fn ac8_vim_keys_visit_case_insensitive_matches_and_wrap() {
        let mut state = EditorState::new(Lines::from(FOO));
        let mut handler = KeyEventHandler::vim_mode();
        vim_search(&mut handler, &mut state, "foo");
        assert_eq!(state.mode, EditorMode::Normal);
        assert_eq!(cursor(&state), (0, 0));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 4));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 8));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 0));
        handler.on_event(KeyInput::shift('N'), &mut state);
        assert_eq!(cursor(&state), (0, 8));
        handler.on_event(KeyInput::shift('N'), &mut state);
        assert_eq!(cursor(&state), (0, 4));
    }

    #[test]
    fn ac8_vim_keys_exact_pattern_visits_only_exact_matches() {
        let mut state = EditorState::new(Lines::from("Foo foo\nFoo"));
        let mut handler = KeyEventHandler::vim_mode();
        vim_search(&mut handler, &mut state, "Foo");
        assert_eq!(cursor(&state), (0, 0));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (1, 0));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 0));
        handler.on_event(KeyInput::shift('N'), &mut state);
        assert_eq!(cursor(&state), (1, 0));
    }

    #[test]
    fn ac8_vim_keys_mixed_case_pattern_visits_only_exact_matches() {
        let mut state = EditorState::new(Lines::from("foo fOo foo fOo"));
        let mut handler = KeyEventHandler::vim_mode();
        vim_search(&mut handler, &mut state, "fOo");
        assert_eq!(cursor(&state), (0, 4));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 12));
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (0, 4));
    }

    #[test]
    fn ac9_empty_pattern_matches_nothing() {
        assert_eq!(find(FOO, ""), Vec::<(usize, usize)>::new());
        assert_eq!(find("", ""), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn ac9_pattern_deleted_to_empty_matches_nothing() {
        let mut state = typed(FOO, "f");
        assert!(!matches_of(&state).is_empty());
        RemoveCharFromSearch.execute(&mut state);
        assert_eq!(matches_of(&state), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn ac10_non_ascii_upper_case_counts_as_upper_case() {
        assert_eq!(find("ñ Ñ", "Ñ"), vec![(0, 2)]);
        assert_eq!(find("ñ Ñ", "ñ"), vec![(0, 0), (0, 2)]);
        assert_eq!(find("ç Ç", "Ç"), vec![(0, 2)]);
        assert_eq!(find("ç Ç", "ç"), vec![(0, 0), (0, 2)]);
        assert_eq!(find("é É", "É"), vec![(0, 2)]);
    }

    #[test]
    fn ac10_upper_case_anywhere_in_non_ascii_pattern_makes_it_exact() {
        assert_eq!(find("señor SEÑOR seÑor", "seÑor"), vec![(0, 12)]);
    }

    #[test]
    fn ac11_sharp_s_does_not_expand_to_ss() {
        // Insensitive matching must not make `strasse` match `Straße`.
        assert_eq!(
            find("Straße STRASSE strasse", "strasse"),
            vec![(0, 7), (0, 15)]
        );
        assert_eq!(find("ss SS ß", "ß"), vec![(0, 6)]);
        assert_eq!(find("ß", "ss"), Vec::<(usize, usize)>::new());
    }

    #[test]
    fn ac11_match_has_the_length_of_the_pattern() {
        // `straße` does not match `strasse`, and its match spans six characters.
        let mut state = typed("Straße strasse STRAßE", "straße");
        assert_eq!(matches_of(&state), vec![(0, 0), (0, 15)]);
        state.search.selected_index = Some(0);
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(0, 0), Index2::new(0, 5)))
        );
    }

    #[test]
    fn ac11_case_forms_that_change_length_do_not_match() {
        // `İ` lower-cases to two characters, so `i` does not match it.
        assert_eq!(find("İ i I", "i"), vec![(0, 2), (0, 4)]);
    }

    #[test]
    fn ac11_single_character_lower_case_forms_match() {
        // The Kelvin sign lower-cases to the single character `k`.
        assert_eq!(find("k K \u{212A}", "k"), vec![(0, 0), (0, 2), (0, 4)]);
    }

    #[test]
    fn ac12_selection_covers_the_characters_of_the_match() {
        let mut state = typed("un café noir", "café");
        assert_eq!(matches_of(&state), vec![(0, 3)]);
        state.search.selected_index = Some(0);
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(0, 3), Index2::new(0, 6)))
        );
    }

    #[test]
    fn ac12_multi_byte_character_in_the_middle_of_the_pattern() {
        let mut state = typed("une façade ici", "façade");
        assert_eq!(matches_of(&state), vec![(0, 4)]);
        state.search.selected_index = Some(0);
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(0, 4), Index2::new(0, 9)))
        );
    }

    #[test]
    fn ac12_multi_byte_characters_at_both_ends_of_the_pattern() {
        let mut state = typed("a ébè b", "ébè");
        assert_eq!(matches_of(&state), vec![(0, 2)]);
        state.search.selected_index = Some(0);
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(0, 2), Index2::new(0, 4)))
        );
    }

    #[test]
    fn ac12_vim_keys_select_the_match_characters() {
        let mut state = EditorState::new(Lines::from("un café noir\nun café"));
        let mut handler = KeyEventHandler::vim_mode();
        vim_search(&mut handler, &mut state, "café");
        assert_eq!(cursor(&state), (0, 3));
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(0, 3), Index2::new(0, 6)))
        );
        handler.on_event(KeyInput::new('n'), &mut state);
        assert_eq!(cursor(&state), (1, 3));
        assert_eq!(
            selection_of(&state),
            Some((Index2::new(1, 3), Index2::new(1, 6)))
        );
    }
}
