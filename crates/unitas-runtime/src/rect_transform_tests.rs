use super::*;

const SCREEN: [f32; 2] = [1000.0, 600.0];
const CANVAS_ID: EntityId = EntityId::new(100);
const PANEL_ID: EntityId = EntityId::new(200);

fn canvas() -> CanvasState {
    CanvasState::new(UiBinding {
        canvases: vec![CanvasComponent {
            entity: CANVAS_ID,
            render_mode: CanvasRenderMode::ScreenSpaceOverlay,
            sorting_order: 0,
            scaler: None,
        }],
        rect_transforms: vec![RectTransformComponent {
            entity: CANVAS_ID,
            parent: None,
            anchor_min: [0.0, 0.0],
            anchor_max: [1.0, 1.0],
            anchored_position: [0.0, 0.0],
            size_delta: [0.0, 0.0],
            pivot: [0.5, 0.5],
        }],
        ..UiBinding::default()
    })
}

fn panel(
    anchor_min: [f32; 2],
    pivot: [f32; 2],
    size: [f32; 2],
    position: [f32; 2],
) -> RectTransformComponent {
    RectTransformComponent {
        entity: PANEL_ID,
        parent: Some(CANVAS_ID),
        anchor_min,
        anchor_max: anchor_min,
        anchored_position: position,
        size_delta: size,
        pivot,
    }
}

#[test]
fn rect_transform_set_and_corners_round_trip_the_unity_anchor_math() {
    let mut state = canvas();
    assert!(
        state.set_rect_transform(
            PANEL_ID,
            panel([0.0, 1.0], [0.0, 1.0], [120.0, 40.0], [30.0, -20.0]),
            SCREEN,
        ),
        "a runtime-created object takes the rect the setter pushes"
    );
    assert_eq!(
        state.rect_transform_corners(PANEL_ID, SCREEN),
        Some([[30.0, 540.0], [30.0, 580.0], [150.0, 580.0], [150.0, 540.0]]),
        "the corners follow the Unity anchor, pivot, size, and position maths"
    );

    assert!(
        state.set_rect_transform(
            PANEL_ID,
            panel([0.5, 0.5], [0.5, 0.5], [200.0, 100.0], [10.0, 20.0]),
            SCREEN,
        ),
        "the second mutation replaces the first"
    );
    assert_eq!(
        state.rect_transform_corners(PANEL_ID, SCREEN),
        Some([
            [410.0, 270.0],
            [410.0, 370.0],
            [610.0, 370.0],
            [610.0, 270.0]
        ]),
        "the re-resolved corners follow the new anchors, pivot, size, and position"
    );
}
