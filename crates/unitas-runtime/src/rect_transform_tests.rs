use super::*;
use crate::runtime::{LoadSceneMode, Runtime};
use crate::{
    test_read_path_buffer, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_object_create, unitas_runtime_path_buffer,
    unitas_runtime_ui_rect_transform_corners_get, unitas_runtime_ui_rect_transform_get,
    unitas_runtime_ui_rect_transform_set,
};
use std::path::PathBuf;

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

fn seeded_panel_canvas() -> CanvasState {
    let mut state = canvas();
    state.ensure_canvas_and_rect(PANEL_ID, SCREEN);
    assert!(
        state.set_rect_transform(
            PANEL_ID,
            panel([0.0, 1.0], [0.0, 1.0], [120.0, 40.0], [30.0, -20.0]),
            SCREEN,
        ),
        "the panel must exist before the round-trip assertions run"
    );
    state
}

fn snapshot_rect(state: &CanvasState, entity: EntityId) -> Option<RectTransformComponent> {
    state.rect_transform(entity).cloned()
}

fn write_ui_scene(label: &str, panel_name: &str) -> PathBuf {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_runtime_rect_{label}_{}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&temp_dir);
    let scene_path = temp_dir.join(format!("{label}.unity"));
    let yaml = format!(
        "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1
GameObject:
  m_Name: HudCanvas
--- !u!224 &2
RectTransform:
  m_GameObject: {{fileID: 1}}
  m_Father: {{fileID: 0}}
  m_AnchorMin: {{x: 0, y: 0}}
  m_AnchorMax: {{x: 1, y: 1}}
  m_AnchoredPosition: {{x: 0, y: 0}}
  m_SizeDelta: {{x: 0, y: 0}}
  m_Pivot: {{x: 0.5, y: 0.5}}
--- !u!223 &3
Canvas:
  m_GameObject: {{fileID: 1}}
  m_Enabled: 1
  m_RenderMode: 0
  m_SortingOrder: 0
--- !u!1 &5
GameObject:
  m_Name: {panel_name}
--- !u!224 &6
RectTransform:
  m_GameObject: {{fileID: 5}}
  m_Father: {{fileID: 2}}
  m_AnchorMin: {{x: 0.5, y: 0.5}}
  m_AnchorMax: {{x: 0.5, y: 0.5}}
  m_AnchoredPosition: {{x: 10, y: 20}}
  m_SizeDelta: {{x: 100, y: 40}}
  m_Pivot: {{x: 0.5, y: 0.5}}
"
    );
    let _ = std::fs::write(&scene_path, yaml);
    scene_path
}

fn entity_id_named(runtime: &Runtime, scene_index: usize, name: &str) -> Option<EntityId> {
    let scene = runtime.scene(scene_index)?;
    scene.graph.breadth_first_order().into_iter().find(|&id| {
        scene
            .graph
            .entity(id)
            .is_some_and(|entity| entity.name == name)
    })
}

#[test]
fn rect_transform_set_and_corners_round_trip_the_unity_anchor_math() {
    let mut state = canvas();
    state.ensure_canvas_and_rect(PANEL_ID, SCREEN);
    assert!(
        state.set_rect_transform(
            PANEL_ID,
            panel([0.0, 1.0], [0.0, 1.0], [120.0, 40.0], [30.0, -20.0]),
            SCREEN,
        ),
        "an owned rect accepts the setter values"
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

#[test]
fn rect_transform_set_rejects_unknown_and_zero_ids_without_materializing() {
    let mut state = canvas();
    let before = state.binding().rect_transforms.len();
    let unknown = EntityId::new(9_001);
    assert!(
        !state.set_rect_transform(
            unknown,
            panel([0.5, 0.5], [0.5, 0.5], [10.0, 10.0], [0.0, 0.0]),
            SCREEN,
        ),
        "an unknown id must not materialize a rect"
    );
    assert!(
        !state.has_rect_transform(unknown),
        "an unknown id must leave the rect map untouched"
    );
    assert_eq!(
        state.binding().rect_transforms.len(),
        before,
        "an unknown id must not append a binding slot"
    );
    assert!(
        !state.set_rect_transform(
            EntityId::new(0),
            panel([0.5, 0.5], [0.5, 0.5], [10.0, 10.0], [0.0, 0.0]),
            SCREEN,
        ),
        "a zero id must stay rejected"
    );
}

#[test]
fn rect_transform_get_reflects_native_authority_without_mutating() {
    let state = seeded_panel_canvas();
    let before = snapshot_rect(&state, PANEL_ID);
    let got = state.rect_transform(PANEL_ID).cloned();
    assert!(got.is_some(), "the seeded panel owns a rect");
    let Some(got) = got else {
        return;
    };
    assert_eq!(got.anchor_min, [0.0, 1.0]);
    assert_eq!(got.anchor_max, [0.0, 1.0]);
    assert_eq!(got.anchored_position, [30.0, -20.0]);
    assert_eq!(got.size_delta, [120.0, 40.0]);
    assert_eq!(got.pivot, [0.0, 1.0]);
    assert_eq!(
        snapshot_rect(&state, PANEL_ID),
        before,
        "a rect get must not change stored rect state"
    );
    let _ = state.rect_transform_corners(PANEL_ID, SCREEN);
    assert_eq!(
        snapshot_rect(&state, PANEL_ID),
        before,
        "a corners read must not change stored rect state"
    );
}

#[test]
fn abi_rect_transform_rejects_stale_ids_and_nonfinite_sets() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    assert_eq!(
        unitas_runtime_ui_rect_transform_set(
            handle, 0, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 10.0, 10.0, 0.5, 0.5
        ),
        -2,
        "a zero object id is invalid"
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_set(
            handle,
            42,
            f32::NAN,
            0.5,
            0.5,
            0.5,
            0.0,
            0.0,
            10.0,
            10.0,
            0.5,
            0.5
        ),
        -2,
        "nonfinite input stays rejected"
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_set(
            handle, 42, 0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 10.0, 10.0, 0.5, 0.5
        ),
        -4,
        "a stale id must not materialize into the first scene"
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_get(handle, 42, 0),
        -4,
        "a stale id has no native rect to read"
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_corners_get(handle, 42, 0),
        -4,
        "a stale id has no corners"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn abi_rect_transform_get_set_round_trip_and_reads_do_not_mutate() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    let object_id = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(object_id, 0);
    assert_eq!(
        unitas_runtime_ui_rect_transform_set(
            handle, object_id, 0.0, 1.0, 0.0, 1.0, 30.0, -20.0, 120.0, 40.0, 0.0, 1.0
        ),
        0,
        "an owned runtime object accepts a native rect set"
    );
    let byte_len = 10 * 4;
    let out_ptr = unitas_runtime_path_buffer(handle, byte_len as u64) as u64;
    assert_ne!(out_ptr, 0);
    assert_eq!(
        unitas_runtime_ui_rect_transform_get(handle, object_id, out_ptr),
        0,
        "native get reflects the authoritative rect"
    );
    let mut first_bytes = vec![0u8; byte_len];
    assert!(
        test_read_path_buffer(handle, &mut first_bytes).is_ok(),
        "rect get buffer"
    );
    let first = first_bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect::<Vec<_>>();
    assert_eq!(
        first,
        vec![0.0, 1.0, 0.0, 1.0, 30.0, -20.0, 120.0, 40.0, 0.0, 1.0]
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_corners_get(handle, object_id, 0),
        0
    );
    assert_eq!(
        unitas_runtime_ui_rect_transform_get(handle, object_id, out_ptr),
        0
    );
    let mut second_bytes = vec![0u8; byte_len];
    assert!(
        test_read_path_buffer(handle, &mut second_bytes).is_ok(),
        "rect get buffer after reads"
    );
    let second = second_bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect::<Vec<_>>();
    assert_eq!(
        second, first,
        "get and corners reads must leave native rect fields unchanged"
    );
    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn abi_rect_transform_routes_to_the_owning_scene() -> Result<(), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let _host = runtime.create_runtime_object("Host")?;
    let first_scene_path = write_ui_scene("scene_a", "PanelA");
    let second_scene_path = write_ui_scene("scene_b", "PanelB");
    runtime.load_cooked_scene_file_with_mode(&first_scene_path, LoadSceneMode::Additive)?;
    runtime.load_cooked_scene_file_with_mode(&second_scene_path, LoadSceneMode::Additive)?;
    assert_eq!(runtime.scene_count(), 3);

    let panel_b = entity_id_named(&runtime, 2, "PanelB").ok_or("PanelB missing")?;
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    crate::abi::with_runtime_state(handle, |state| {
        state.runtime = runtime;
    })
    .map_err(|_| "runtime handle missing")?;

    assert_eq!(
        unitas_runtime_ui_rect_transform_set(
            handle,
            panel_b.as_u64(),
            0.25,
            0.75,
            0.25,
            0.75,
            4.0,
            8.0,
            64.0,
            32.0,
            0.0,
            1.0
        ),
        0,
        "the owning scene accepts the mutation"
    );

    crate::abi::with_runtime_state(handle, |state| {
        assert!(
            !state.runtime.scenes[0]
                .ui
                .canvas()
                .has_rect_transform(panel_b),
            "a later-scene entity must not materialize into the first scene"
        );
        assert!(
            !state.runtime.scenes[1]
                .ui
                .canvas()
                .has_rect_transform(panel_b),
            "PanelB must not land in scene A"
        );
        let rect = state.runtime.scenes[2]
            .ui
            .canvas()
            .rect_transform(panel_b)
            .cloned();
        assert!(rect.is_some(), "PanelB stays on its owning scene");
        if let Some(rect) = rect {
            assert_eq!(rect.anchor_min, [0.25, 0.75]);
            assert_eq!(rect.anchored_position, [4.0, 8.0]);
            assert_eq!(rect.size_delta, [64.0, 32.0]);
            assert_eq!(rect.pivot, [0.0, 1.0]);
        }
    })
    .map_err(|_| "runtime handle missing")?;

    assert_eq!(unitas_runtime_destroy(handle), 0);
    let _ = std::fs::remove_dir_all(first_scene_path.parent().ok_or("temp dir")?);
    let _ = std::fs::remove_dir_all(second_scene_path.parent().ok_or("temp dir")?);
    Ok(())
}
