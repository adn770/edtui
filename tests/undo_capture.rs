//! Public undo capture (mend story S005). These tests use only the public
//! API of the crate, as a program embedding edtui would.
use edtui::{EditorMode, EditorState, Index2, Lines};

const FIVE: &str = "a\nb\nc\nd\ne";
/// Five lines wide enough to hold a cursor at a non-zero column.
const WIDE: &str = "a\nbb\ncc\ndd\ne";
const REPLACED: &str = "a\nX\nY\ne";

fn state(text: &str) -> EditorState {
    EditorState::new(Lines::from(text))
}

/// Records a step, then replaces rows 1 to 3 of five lines with two others.
fn record_and_replace(s: &mut EditorState) {
    s.capture();
    s.lines = Lines::from(REPLACED);
}

#[test]
fn ac1_capture_is_callable_in_every_mode() {
    for mode in [
        EditorMode::Normal,
        EditorMode::Insert,
        EditorMode::Visual,
        EditorMode::Search,
    ] {
        let mut s = state(WIDE);
        s.mode = mode;
        s.cursor = Index2::new(2, 1);
        s.capture();
        s.lines = Lines::from(REPLACED);
        s.cursor = Index2::new(0, 0);
        s.undo();
        assert_eq!(s.lines, Lines::from(WIDE), "mode {mode:?}");
        assert_eq!(s.cursor, Index2::new(2, 1), "mode {mode:?}");
    }
}

#[test]
fn ac2_one_undo_restores_text_and_cursor() {
    let mut s = state(WIDE);
    s.cursor = Index2::new(3, 1);
    s.capture();
    s.lines = Lines::from(REPLACED);
    s.cursor = Index2::new(1, 0);
    s.undo();
    assert_eq!(s.lines, Lines::from(WIDE));
    assert_eq!(s.cursor, Index2::new(3, 1));
}

#[test]
fn ac3_redo_restores_the_replacement_in_one_step() {
    let mut s = state(FIVE);
    record_and_replace(&mut s);
    s.undo();
    s.redo();
    assert_eq!(s.lines, Lines::from(REPLACED));
    // A second redo finds nothing left: the replacement was one step.
    s.redo();
    assert_eq!(s.lines, Lines::from(REPLACED));
}

#[test]
fn ac4_second_undo_does_nothing_without_an_earlier_step() {
    let mut s = state(FIVE);
    record_and_replace(&mut s);
    s.undo();
    s.undo();
    assert_eq!(s.lines, Lines::from(FIVE));
}

#[test]
fn ac4_two_recorded_replacements_undo_one_per_undo() {
    let mut s = state(FIVE);
    s.cursor = Index2::new(4, 0);
    s.capture();
    s.lines = Lines::from(REPLACED);
    s.cursor = Index2::new(2, 0);
    s.capture();
    s.lines = Lines::from("a\nZ\ne");
    s.cursor = Index2::new(0, 0);
    s.undo();
    assert_eq!(s.lines, Lines::from(REPLACED));
    assert_eq!(s.cursor, Index2::new(2, 0));
    s.undo();
    assert_eq!(s.lines, Lines::from(FIVE));
    assert_eq!(s.cursor, Index2::new(4, 0));
}

#[test]
fn ac5_capture_clears_the_redo_history() {
    let mut s = state(FIVE);
    record_and_replace(&mut s);
    s.undo();
    assert_eq!(s.lines, Lines::from(FIVE));
    s.capture();
    s.lines = Lines::from("a\nW\ne");
    s.redo();
    assert_eq!(s.lines, Lines::from("a\nW\ne"));
}

#[test]
fn ac6_only_the_latest_100_steps_can_be_undone() {
    let mut s = state("0");
    for i in 1..=101 {
        s.capture();
        s.lines = Lines::from(i.to_string().as_str());
    }
    for _ in 0..200 {
        s.undo();
    }
    // 101 recordings, 100 kept: the oldest (text "0") is gone.
    assert_eq!(s.lines, Lines::from("1"));
}

#[test]
fn ac7_direct_change_without_capture_is_not_undone() {
    let mut s = state(FIVE);
    s.lines = Lines::from(REPLACED);
    s.undo();
    assert_eq!(s.lines, Lines::from(REPLACED));
}

#[test]
fn ac7_unrecorded_change_is_not_a_step_of_its_own() {
    let mut s = state(FIVE);
    s.capture();
    s.lines = Lines::from(REPLACED);
    // A direct change with no recorded step before it.
    s.lines = Lines::from("a\nZ\ne");
    s.undo();
    // One undo goes straight back to the recorded step, past both changes.
    assert_eq!(s.lines, Lines::from(FIVE));
    s.undo();
    assert_eq!(s.lines, Lines::from(FIVE));
}

#[test]
fn ac7_capture_does_not_change_text_or_cursor() {
    let mut s = state(FIVE);
    s.cursor = Index2::new(2, 0);
    s.capture();
    assert_eq!(s.lines, Lines::from(FIVE));
    assert_eq!(s.cursor, Index2::new(2, 0));
}
