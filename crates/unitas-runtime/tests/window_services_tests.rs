//! Window services: frame pacing, the pending window reconfigure seam, and
//! IME ingestion into the char queue.

use unitas_runtime::input::InputState;
use unitas_runtime::presenter::{
    unitas_runtime_display_reset, unitas_runtime_display_set_resolution, with_display_settings,
};
use unitas_runtime::window_services::{
    apply_ime_commit, apply_ime_preedit, end_frame_with_pacing, take_pending_window_reconfigure,
};

#[test]
fn pacing_requests_the_next_redraw_before_it_waits() {
    let steps = std::cell::RefCell::new(Vec::new());
    end_frame_with_pacing(
        Some(std::time::Duration::from_millis(1)),
        &mut || steps.borrow_mut().push("redraw"),
        &mut || steps.borrow_mut().push("pump"),
    );
    assert_eq!(
        steps.borrow().first(),
        Some(&"redraw"),
        "the redraw must go out before the pacing wait, or the frame misses a display tick"
    );
}

#[test]
fn pending_window_reconfigure_stays_queued_until_a_window_can_apply_it() {
    unitas_runtime_display_reset();
    assert_eq!(unitas_runtime_display_set_resolution(800, 600, 1), 0);
    assert_eq!(
        with_display_settings(|display| display.take_pending_window_reconfigure()),
        Some((800, 600, true)),
        "the resolution request must queue a pending reconfigure"
    );
    assert_eq!(unitas_runtime_display_set_resolution(800, 600, 1), 0);
    assert_eq!(take_pending_window_reconfigure(false), None);
    assert_eq!(
        with_display_settings(|display| display.pending_window_reconfigure()),
        Some((800, 600, true)),
        "a reconfigure that arrives before the window exists must stay queued"
    );
    assert_eq!(
        take_pending_window_reconfigure(true),
        Some((800, 600, true))
    );
    unitas_runtime_display_reset();
}

#[test]
fn ime_commit_queues_the_characters_and_the_preedit_is_retrievable() {
    let mut input = InputState::with_default_axes();
    apply_ime_preedit(&mut input, "にほ", Some((6, 6)));
    assert_eq!(input.ime_preedit(), String::from("にほ"));
    assert_eq!(input.ime_preedit_caret(), Some((6, 6)));

    apply_ime_commit(&mut input, "本");
    assert_eq!(input.take_frame_chars(), vec!['本']);
    assert_eq!(input.ime_preedit(), String::new());
    assert_eq!(input.ime_preedit_caret(), None);
}
