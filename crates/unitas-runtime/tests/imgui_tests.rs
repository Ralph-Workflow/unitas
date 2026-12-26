//! The immediate-mode GUI of the runtime: the windows the scripts opened,
//! the controls they drew and the draw list the renderer shows after the
//! cameras.

use unitas_runtime::canvas::ImguiState;

const WINDOW_ID: u64 = 7;
const BUTTON_ID: u64 = 11;

fn window_rect() -> [f32; 4] {
    [100.0, 50.0, 200.0, 120.0]
}

fn button_rect() -> [f32; 4] {
    [120.0, 80.0, 60.0, 20.0]
}

#[test]
fn imgui_window_drag_moves_the_window_and_intercepts_the_pointer() {
    let mut state = ImguiState::default();
    state.set_window_rect(WINDOW_ID, window_rect());

    // The pointer lands on the window and holds the left button.
    assert!(
        state.drag_window(WINDOW_ID, (140.0, 60.0), true, true),
        "the press on the window starts the drag"
    );

    // The window follows the pointer, keeping the grab offset.
    assert!(
        state.drag_window(WINDOW_ID, (190.0, 90.0), false, true),
        "the drag keeps moving the window"
    );
    let moved = state.window_rect(WINDOW_ID);
    assert!(moved.is_some(), "the window exists");
    let moved = moved.unwrap_or_default();
    assert_eq!(moved[0], 150.0, "the window moved with the pointer");
    assert_eq!(moved[1], 80.0, "the window moved with the pointer");

    // The pointer stays inside the window, so the click never reaches the
    // scene behind the overlay.
    assert!(
        state.pointer_hit((160.0, 90.0)),
        "the window intercepts the pointer"
    );
    assert!(
        !state.pointer_hit((10.0, 10.0)),
        "the pointer outside the window reaches the scene"
    );
}

#[test]
fn imgui_button_consumes_the_press_under_the_pointer() {
    let mut state = ImguiState::default();
    state.begin_frame();
    state.set_frame_rect(BUTTON_ID, button_rect());

    assert!(
        state.pointer_hit((130.0, 85.0)),
        "the button under the pointer takes the press"
    );
    assert!(
        !state.pointer_hit((10.0, 10.0)),
        "the press outside the button reaches the scene"
    );

    // The control rectangles belong to the frame they were drawn in.
    state.begin_frame();
    assert!(
        !state.pointer_hit((130.0, 85.0)),
        "the next frame starts without the control rectangles"
    );
}

#[test]
fn imgui_draw_list_sorts_by_depth_and_keeps_the_window_between_the_frames() {
    let mut state = ImguiState::default();
    state.set_window_rect(WINDOW_ID, window_rect());
    state.push_rect([0.0, 0.0, 10.0, 10.0], [1.0, 1.0, 1.0, 1.0], 0);
    state.push_text(
        [0.0, 0.0, 10.0, 10.0],
        "hello".to_string(),
        12.0,
        [1.0, 1.0, 1.0, 1.0],
        -1,
    );

    let items = state.draw_items();
    assert_eq!(items.len(), 2, "the draw list holds both entries");
    assert_eq!(items[0].text, None, "the deeper depth draws first");
    assert!(
        items[1].text.is_some(),
        "the lower depth draws last, so it lands on top"
    );

    // The window keeps its place between the frames, the draw list does not.
    state.begin_frame();
    assert!(state.draw_items().is_empty(), "the draw list resets");
    assert_eq!(
        state.window_rect(WINDOW_ID),
        Some(window_rect()),
        "the window keeps its place"
    );
}
