use unitas_render::RenderError;
use unitas_render::RenderScene;
use unitas_render::capture::{CaptureFrame, CaptureInstance};
use unitas_render::gpu::CaptureUiOverlay;
use unitas_render::{ShadowCastingMode, particle_quad};

use crate::canvas_gpu::canvas_ui_items;
use crate::presenter::gpu_scene::{billboard_mat4, particle_camera_basis};
use crate::presenter::{
    GpuFramePresenter, effect_model_mat4, scene_gpu_meshes_for_frustum, transform_to_mat4,
};
use crate::runtime::Runtime;

const UNNAMED_OBJECT: &str = "object";

#[derive(Debug)]
pub enum CaptureError {
    Render(RenderError),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Render(error) => write!(formatter, "capture render failed: {error}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl From<RenderError> for CaptureError {
    fn from(error: RenderError) -> Self {
        CaptureError::Render(error)
    }
}

pub fn capture_offscreen(
    presenter: &mut GpuFramePresenter<'_>,
    runtime: &Runtime,
    width: u32,
    height: u32,
) -> Result<CaptureFrame, CaptureError> {
    if presenter.meshes().is_empty() {
        // The capture renders through the presenter's camera, so the staging
        // seam culls against that camera and the capture's own dimensions.
        let camera = presenter.camera_binding().entity;
        let frustum =
            camera.and_then(|entity| runtime.camera_frustum_for_entity(entity, (width, height)));
        presenter.set_meshes(scene_gpu_meshes_for_frustum(runtime, frustum.as_ref()));
    }
    let (camera, view, background) = presenter.resolved_camera_and_view(runtime, width, height);
    let light = *presenter.light();
    let instances = capture_instances(presenter, runtime);
    let canvas = canvas_ui_items(runtime, width, height);
    let ui = CaptureUiOverlay::new(&canvas, instances.len() as u32 + 1);
    let frame = presenter.renderer().render_offscreen_with_ids_and_ui(
        &instances,
        RenderScene {
            camera: &camera,
            view,
            light: &light,
            background,
        },
        (width, height),
        ui,
    )?;
    Ok(frame)
}

fn capture_instances<'a>(
    presenter: &'a GpuFramePresenter<'_>,
    runtime: &'a Runtime,
) -> Vec<CaptureInstance<'a>> {
    let mut instances = Vec::with_capacity(presenter.meshes().len());
    for entry in presenter.meshes() {
        if !entry.enabled {
            continue;
        }
        let model = match entry
            .entity
            .and_then(|entity| runtime.world_transform_of(entity))
        {
            Some(transform) => transform_to_mat4(&transform),
            None if entry.entity.is_some() => continue,
            None => entry.model,
        };
        let name = entry
            .entity
            .and_then(|entity| runtime.entity_name(entity))
            .unwrap_or(UNNAMED_OBJECT);
        instances.push(CaptureInstance {
            name,
            mesh: &entry.mesh,
            model,
            color: entry.color,
            lit: entry.lit,
            shadow_casting_mode: entry.shadow_casting_mode,
        });
    }
    let effect_mesh = runtime.effect_mesh();
    let (particle_mesh, _particle_attributes) = particle_quad();
    let particle_basis = particle_camera_basis(runtime);
    for item in runtime.particle_draw_list() {
        let name = runtime.entity_name(item.entity).unwrap_or(UNNAMED_OBJECT);
        instances.push(CaptureInstance {
            name,
            mesh: particle_mesh,
            model: billboard_mat4(item.position, item.size, particle_basis),
            color: [item.color[0], item.color[1], item.color[2]],
            lit: true,
            shadow_casting_mode: ShadowCastingMode::Off,
        });
    }
    for item in runtime.trail_draw_list() {
        let name = runtime.entity_name(item.entity).unwrap_or(UNNAMED_OBJECT);
        instances.push(CaptureInstance {
            name,
            mesh: effect_mesh,
            model: effect_model_mat4(item.position, item.width),
            color: [item.color[0], item.color[1], item.color[2]],
            lit: true,
            shadow_casting_mode: ShadowCastingMode::Off,
        });
    }
    instances
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use unitas_core::EntityId;
    use unitas_render::mesh::cube;

    fn load_cooked_fixture(
        runtime: &mut Runtime,
        path: &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let cooked = unitas_asset::cooked_scene::cook_scene_file(path, None)?;
        let bytes = cooked.encode()?;
        runtime.load_cooked_scene_bytes(&bytes)?;
        Ok(())
    }

    fn fixture_scene() -> PathBuf {
        // Anchored to the crate dir so the binary runs from any cwd.
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scene_with_script.unity")
    }
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 64;

    fn presenter_or_skip() -> Option<GpuFramePresenter<'static>> {
        match GpuFramePresenter::from_new_renderer() {
            Ok(presenter) => Some(presenter),
            Err(error) => {
                eprintln!("skipping runtime capture test, no GPU device available: {error}");
                None
            }
        }
    }

    /// Builds the two-element HUD canvas scene (one sprite rect, one text)
    /// the interleaved capture assertions read back, plus the sprite image
    /// the canvas rect references.
    fn write_hud_canvas_scene(dir: &Path, sprite_guid: &str) -> Option<PathBuf> {
        use std::fs;
        let _ = fs::remove_dir_all(dir);
        let scenes_dir = dir.join("Assets").join("Scenes");
        fs::create_dir_all(&scenes_dir).ok()?;
        let mut sprite_rgba = unitas_render::Rgba8::new(2, 2);
        sprite_rgba.pixels.copy_from_slice(&[
            255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255,
        ]);
        unitas_render::ui_pass::register_ui_sprite_image(sprite_guid, sprite_rgba);
        let scene_yaml = format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1\nGameObject:\n  m_Name: HudCanvas\n--- !u!224 &2\nRectTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n  m_AnchorMin: {{x: 0, y: 0}}\n  m_AnchorMax: {{x: 1, y: 1}}\n  m_AnchoredPosition: {{x: 0, y: 0}}\n  m_SizeDelta: {{x: 0, y: 0}}\n  m_Pivot: {{x: 0.5, y: 0.5}}\n--- !u!223 &3\nCanvas:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_RenderMode: 0\n  m_SortingOrder: 0\n--- !u!1 &5\nGameObject:\n  m_Name: BadgeImage\n--- !u!224 &6\nRectTransform:\n  m_GameObject: {{fileID: 5}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 8, y: -8}}\n  m_SizeDelta: {{x: 16, y: 16}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &7\nMonoBehaviour:\n  m_GameObject: {{fileID: 5}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}}\n  m_Color: {{r: 1, g: 0.5, b: 0.25, a: 0.75}}\n  m_Sprite: {{fileID: 21300000, guid: {sprite_guid}, type: 3}}\n--- !u!1 &8\nGameObject:\n  m_Name: HeaderLabel\n--- !u!224 &9\nRectTransform:\n  m_GameObject: {{fileID: 8}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 28, y: -8}}\n  m_SizeDelta: {{x: 30, y: 10}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &10\nMonoBehaviour:\n  m_GameObject: {{fileID: 8}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}}\n  m_Text: \"Score\"\n  m_FontSize: 8\n  m_Color: {{r: 1, g: 1, b: 1, a: 1}}\n"
        );
        let scene_path = scenes_dir.join("Hud.unity");
        fs::write(&scene_path, scene_yaml).ok()?;
        Some(scene_path)
    }

    #[test]
    fn capture_names_objects_after_their_scene_entities() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut presenter = match presenter_or_skip() {
            Some(presenter) => presenter,
            None => return Ok(()),
        };
        let mut runtime = Runtime::new()?;
        load_cooked_fixture(&mut runtime, &fixture_scene())?;
        let entity = runtime
            .find_entity_by_name("ScriptedObject")
            .ok_or("scene entity ScriptedObject was not loaded")?;
        presenter.set_meshes(vec![crate::presenter::GpuMeshBinding::for_entity(
            entity,
            cube(1.0),
            [0.2, 0.4, 0.8],
            true,
        )]);
        let frame = capture_offscreen(&mut presenter, &runtime, WIDTH, HEIGHT)?;
        assert_eq!(frame.id_map.len(), (WIDTH * HEIGHT) as usize);
        assert_eq!(frame.objects.len(), 1);
        assert_eq!(frame.objects[0].id, 1);
        assert_eq!(frame.objects[0].name, "ScriptedObject");
        assert!(frame.objects[0].bounds.width > 0);
        assert!(frame.objects[0].bounds.height > 0);
        Ok(())
    }

    #[test]
    fn capture_of_a_standalone_mesh_uses_the_unnamed_object_name()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut presenter = match presenter_or_skip() {
            Some(presenter) => presenter,
            None => return Ok(()),
        };
        let runtime = Runtime::new()?;
        presenter.set_meshes(vec![crate::presenter::GpuMeshBinding::standalone(
            cube(1.0),
            unitas_render::Mat4::identity(),
            [0.2, 0.4, 0.8],
            true,
        )]);
        let frame = capture_offscreen(&mut presenter, &runtime, WIDTH, HEIGHT)?;
        assert_eq!(frame.objects.len(), 1);
        assert_eq!(frame.objects[0].name, UNNAMED_OBJECT);
        Ok(())
    }

    #[test]
    fn capture_error_reports_the_render_failure() {
        let error = CaptureError::from(RenderError::InvalidSize(0, 0));
        assert_eq!(
            error.to_string(),
            "capture render failed: invalid render target size 0x0"
        );
        let _ = EntityId::new(0);
    }

    #[test]
    fn headless_entry_point_and_presenter_offscreen_produce_byte_identical_bmps()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut presenter = match presenter_or_skip() {
            Some(presenter) => presenter,
            None => return Ok(()),
        };
        let mut runtime = Runtime::new()?;
        load_cooked_fixture(&mut runtime, &fixture_scene())?;
        let entity = runtime
            .find_entity_by_name("ScriptedObject")
            .ok_or("scene entity ScriptedObject was not loaded")?;
        let mesh = cube(1.0);
        let positions: Vec<unitas_render::Vec3> = mesh.positions.clone();
        let normals: Vec<unitas_render::Vec3> = mesh.normals.clone();
        let indices: Vec<u32> = mesh.indices.clone();
        let mesh_handle = runtime.register_render_mesh(positions, normals, indices);
        let material_handle = runtime.register_render_material([0.2, 0.4, 0.8, 1.0]);
        let _renderer_handle = runtime.register_render_renderer(
            Some(entity),
            Some(mesh_handle),
            Some(material_handle),
        );
        let camera_handle = runtime.register_render_camera(None);
        presenter.bind_scene(&runtime);
        let headless_bmp = runtime
            .render_frame(camera_handle, WIDTH, HEIGHT)
            .map_err(|error| error.to_string())?;
        let presenter_bmp = presenter
            .render_offscreen(&runtime, WIDTH, HEIGHT)?
            .to_bmp_bytes();
        assert_eq!(headless_bmp, presenter_bmp);
        Ok(())
    }

    #[test]
    fn headless_id_map_resolves_known_object_inside_bounds()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut presenter = match presenter_or_skip() {
            Some(presenter) => presenter,
            None => return Ok(()),
        };
        let mut runtime = Runtime::new()?;
        load_cooked_fixture(&mut runtime, &fixture_scene())?;
        let entity = runtime
            .find_entity_by_name("ScriptedObject")
            .ok_or("scene entity ScriptedObject was not loaded")?;
        let mesh = cube(1.0);
        let mesh_handle = runtime.register_render_mesh(
            mesh.positions.clone(),
            mesh.normals.clone(),
            mesh.indices.clone(),
        );
        let material_handle = runtime.register_render_material([0.2, 0.4, 0.8, 1.0]);
        let _renderer_handle = runtime.register_render_renderer(
            Some(entity),
            Some(mesh_handle),
            Some(material_handle),
        );
        let camera_handle = runtime.register_render_camera(None);
        presenter.bind_scene(&runtime);
        let frame = capture_offscreen(&mut presenter, &runtime, WIDTH, HEIGHT)?;
        let id_bytes = runtime
            .render_id_map(camera_handle, WIDTH, HEIGHT)
            .map_err(|error| error.to_string())?;
        assert_eq!(id_bytes.len(), (WIDTH * HEIGHT * 4) as usize);
        let mut ids = Vec::with_capacity((WIDTH * HEIGHT) as usize);
        for chunk in id_bytes.chunks_exact(4) {
            ids.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        assert_eq!(ids.len(), (WIDTH * HEIGHT) as usize);
        assert_eq!(ids, frame.id_map);
        let object = frame.objects.first().ok_or("expected captured object")?;
        let found = (object.bounds.y..object.bounds.y + object.bounds.height).any(|y| {
            (object.bounds.x..object.bounds.x + object.bounds.width)
                .any(|x| ids[(y * WIDTH + x) as usize] == object.id)
        });
        assert!(found);
        Ok(())
    }

    /// A scene canvas behind a mesh sprite must capture with interleaved
    /// draw order kept end to end: capture-object names follow the ordered
    /// ui-rect-*/ui-text-* contract, IDs continue after the scene instances,
    /// and every record's bounds match the canvas rect.
    #[test]
    fn runtime_capture_carries_interleaved_canvas_ui_objects_in_draw_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut presenter = match presenter_or_skip() {
            Some(presenter) => presenter,
            None => return Ok(()),
        };
        let dir = std::env::temp_dir().join(format!(
            "unitas_capture_interleaved_ui_{}",
            std::process::id()
        ));
        let sprite_guid = "42424242424242424242424242424242";
        let Some(scene_path) = write_hud_canvas_scene(&dir, sprite_guid) else {
            return Ok(());
        };
        let mut runtime = Runtime::new()?;
        load_cooked_fixture(&mut runtime, &scene_path)?;
        let _ = std::fs::remove_dir_all(&dir);
        let entity = runtime
            .find_entity_by_name("BadgeImage")
            .ok_or("the HUD canvas scene lost its badge element")?;
        presenter.set_meshes(vec![crate::presenter::GpuMeshBinding::for_entity(
            entity,
            cube(1.0),
            [0.2, 0.4, 0.8],
            true,
        )]);

        let draw = runtime.ui_draw_items_for([64.0, 64.0]);
        assert_eq!(draw.len(), 2, "the HUD scene must draw a rect and a text");
        let frame = capture_offscreen(&mut presenter, &runtime, WIDTH, HEIGHT)?;

        let mut scene_objects = 0usize;
        let mut records: Vec<unitas_render::capture::CaptureObject> = Vec::new();
        let mut ui_ids: Vec<u32> = Vec::new();
        for object in &frame.objects {
            if object.name.starts_with("ui-") {
                ui_ids.push(object.id);
                records.push(object.clone());
            } else {
                scene_objects += 1;
            }
        }
        assert_eq!(scene_objects, 1, "the scene mesh must keep its record");
        assert_eq!(
            records.len(),
            draw.len(),
            "every canvas element must carry a capture-object record"
        );
        let first_ui_id = ui_ids
            .first()
            .copied()
            .ok_or("the capture lost every ui record")?;
        for (offset, id) in ui_ids.iter().enumerate() {
            assert_eq!(
                *id,
                first_ui_id + offset as u32,
                "ui ids must be assigned in draw order"
            );
        }
        for (index, record) in records.iter().enumerate() {
            let item = &draw[index];
            match item {
                crate::canvas::UiDrawItem {
                    rect_px,
                    sprite: Some(_),
                    text: None,
                    ..
                } => {
                    assert_eq!(record.name, "ui-rect-0");
                    assert_eq!(record.bounds.width, rect_px[2] as u32);
                    assert_eq!(record.bounds.height, rect_px[3] as u32);
                }
                crate::canvas::UiDrawItem {
                    rect_px,
                    text: Some(_),
                    ..
                } => {
                    assert_eq!(record.name, "ui-text-0");
                    assert_eq!(record.bounds.width, rect_px[2] as u32);
                    assert_eq!(record.bounds.height, rect_px[3] as u32);
                }
                other => {
                    let shape = (other.sprite.is_some(), other.text.is_some());
                    assert_eq!(
                        shape,
                        (false, false),
                        "unexpected draw item shape: neither sprite nor text"
                    );
                }
            }
            assert!(record.bounds.width > 0);
            assert!(record.bounds.height > 0);
        }
        Ok(())
    }
}
