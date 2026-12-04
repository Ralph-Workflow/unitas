//! Dropdown, grid layout and aspect-ratio fitter behavior on the canvas.

use unitas_asset::scene::{CanvasComponent, CanvasRenderMode, RectTransformComponent, UiBinding};
use unitas_asset::scene_ui::{
    AspectRatioMode, GridLayoutConstraint, UiAspectRatioFitterComponent, UiDropdownComponent,
    UiGridLayoutGroupComponent,
};
use unitas_core::EntityId;
use unitas_runtime::canvas::CanvasState;

const SCREEN: [f32; 2] = [400.0, 300.0];

fn canvas() -> CanvasComponent {
    CanvasComponent {
        entity: EntityId::new(1),
        render_mode: CanvasRenderMode::ScreenSpaceOverlay,
        sorting_order: 0,
        scaler: None,
    }
}

fn rect(
    entity: u64,
    parent: Option<u64>,
    anchor_min: [f32; 2],
    anchor_max: [f32; 2],
    anchored_position: [f32; 2],
    size_delta: [f32; 2],
    pivot: [f32; 2],
) -> RectTransformComponent {
    RectTransformComponent {
        entity: EntityId::new(entity),
        parent: parent.map(EntityId::new),
        anchor_min,
        anchor_max,
        anchored_position,
        size_delta,
        pivot,
    }
}

fn binding(
    rects: Vec<RectTransformComponent>,
    dropdowns: Vec<UiDropdownComponent>,
    grid_layout_groups: Vec<UiGridLayoutGroupComponent>,
    aspect_ratio_fitters: Vec<UiAspectRatioFitterComponent>,
) -> UiBinding {
    UiBinding {
        canvases: vec![canvas()],
        rect_transforms: rects,
        elements: Vec::new(),
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns,
        grid_layout_groups,
        aspect_ratio_fitters,
    }
}

#[test]
fn dropdown_renders_its_option_list_and_reports_the_selection() {
    let entity = EntityId::new(2);
    let state = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [100.0, 200.0],
                [120.0, 30.0],
                [0.5, 0.5],
            ),
        ],
        vec![UiDropdownComponent {
            entity,
            options: vec!["Alpha".to_string(), "Beta".to_string(), "Gamma".to_string()],
            selected_index: 0,
        }],
        Vec::new(),
        Vec::new(),
    ));

    assert!(state.set_dropdown_open(entity, true));
    let items = state.draw_items(SCREEN);
    assert_eq!(items.len(), 6);
    assert_eq!(items[0].rect_px, [40.0, 61.0, 120.0, 24.0]);
    assert!(items[0].text.is_none());
    assert_eq!(items[1].rect_px, [40.0, 61.0, 120.0, 24.0]);
    let first = items[1].text.as_ref().map(|text| text.text.as_str());
    assert_eq!(first, Some("Alpha"));
    assert_eq!(items[2].rect_px, [40.0, 37.0, 120.0, 24.0]);
    assert_eq!(items[4].rect_px, [40.0, 13.0, 120.0, 24.0]);
    let last = items[5].text.as_ref().map(|text| text.text.as_str());
    assert_eq!(last, Some("Gamma"));

    assert!(state.set_dropdown_value(entity, 2));
    let events = state.take_dropdown_value_changed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].entity, entity);
    assert_eq!(events[0].value, 2);
    assert!(state.take_dropdown_value_changed().is_empty());

    assert!(state.set_dropdown_value(entity, 0));
    let back = state.take_dropdown_value_changed();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].value, 0);

    assert!(state.set_dropdown_value(entity, 9));
    let clamped = state.take_dropdown_value_changed();
    assert_eq!(clamped.len(), 1);
    assert_eq!(clamped[0].value, 2);
    assert!(state.take_dropdown_value_changed().is_empty());
}

#[test]
fn clicking_an_option_selects_it_and_closes_the_list() {
    let entity = EntityId::new(2);
    let mut state = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [100.0, 200.0],
                [120.0, 30.0],
                [0.5, 0.5],
            ),
        ],
        vec![UiDropdownComponent {
            entity,
            options: vec!["Alpha".to_string(), "Beta".to_string()],
            selected_index: 0,
        }],
        Vec::new(),
        Vec::new(),
    ));

    assert!(state.set_dropdown_open(entity, true));
    state.release_pointer((50.0, 50.0), SCREEN);

    let events = state.take_dropdown_value_changed();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].entity, entity);
    assert_eq!(events[0].value, 1);
    assert!(!state.dropdown_is_open(entity));
    assert_eq!(state.draw_items(SCREEN).len(), 0);
}

#[test]
fn a_pointer_over_a_closed_dropdown_targets_the_dropdown() {
    let entity = EntityId::new(2);
    let state = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [100.0, 200.0],
                [120.0, 30.0],
                [0.5, 0.5],
            ),
        ],
        vec![UiDropdownComponent {
            entity,
            options: vec!["Alpha".to_string(), "Beta".to_string()],
            selected_index: 0,
        }],
        Vec::new(),
        Vec::new(),
    ));

    assert_eq!(
        state.hit_test_pointer_target((100.0, 100.0), SCREEN),
        Some(entity)
    );
    assert_eq!(state.hit_test_pointer_target((300.0, 250.0), SCREEN), None);
}

#[test]
fn grid_layout_group_places_children_on_its_cells() {
    let state = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [400.0, 300.0],
                [0.5, 0.5],
            ),
            rect(
                3,
                Some(2),
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                4,
                Some(2),
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                5,
                Some(2),
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
        ],
        Vec::new(),
        vec![UiGridLayoutGroupComponent {
            entity: EntityId::new(2),
            cell_size: [100.0, 50.0],
            spacing: [10.0, 10.0],
            constraint: GridLayoutConstraint::FixedColumns,
            constraint_count: 2,
            enabled: true,
        }],
        Vec::new(),
    ));

    let cells: Vec<[f32; 4]> = [EntityId::new(3), EntityId::new(4), EntityId::new(5)]
        .iter()
        .filter_map(|id| state.element_rect(*id, SCREEN).map(|entry| entry.0))
        .collect();
    assert_eq!(cells.len(), 3);
    for cell in &cells {
        assert_eq!((cell[2], cell[3]), (100.0, 50.0));
    }
    assert!((cells[1][0] - cells[0][0] - 110.0).abs() < 0.01);
    assert!((cells[2][1] - cells[0][1]).abs() - 60.0 < 0.01);
}

#[test]
fn aspect_ratio_fitter_keeps_the_configured_ratio() {
    let width_driven = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [100.0, 100.0],
                [200.0, 50.0],
                [0.5, 0.5],
            ),
        ],
        Vec::new(),
        Vec::new(),
        vec![UiAspectRatioFitterComponent {
            entity: EntityId::new(2),
            aspect_ratio: 2.0,
            mode: AspectRatioMode::WidthControlsHeight,
            fit_mode: unitas_asset::scene_ui::AspectRatioFitMode::FitInParent,
            enabled: true,
        }],
    ));
    let width_driven_rect = width_driven.element_rect(EntityId::new(2), SCREEN);
    assert_eq!(
        width_driven_rect.map(|entry| entry.0),
        Some([0.0, 150.0, 200.0, 100.0])
    );

    let height_driven = CanvasState::new(binding(
        vec![
            rect(
                1,
                None,
                [0.0, 0.0],
                [1.0, 1.0],
                [0.0, 0.0],
                [0.0, 0.0],
                [0.5, 0.5],
            ),
            rect(
                2,
                Some(1),
                [0.0, 0.0],
                [0.0, 0.0],
                [100.0, 100.0],
                [200.0, 50.0],
                [0.5, 0.5],
            ),
        ],
        Vec::new(),
        Vec::new(),
        vec![UiAspectRatioFitterComponent {
            entity: EntityId::new(2),
            aspect_ratio: 2.0,
            mode: AspectRatioMode::HeightControlsWidth,
            fit_mode: unitas_asset::scene_ui::AspectRatioFitMode::FitInParent,
            enabled: true,
        }],
    ));
    let height_driven_rect = height_driven.element_rect(EntityId::new(2), SCREEN);
    assert_eq!(
        height_driven_rect.map(|entry| entry.0),
        Some([50.0, 175.0, 100.0, 50.0])
    );
}
