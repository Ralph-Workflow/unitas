use std::error::Error;

use unitas_core::EntityId;
use unitas_physics::terrain::{
    DetailInstance, DetailPrototype, DetailRenderMode, TerrainData, TreeInstance, TreePrototype,
    WindZone,
};
use unitas_render::Mat4;
use unitas_runtime::{GpuMeshBinding, Runtime, scene_gpu_meshes};

const TERRAIN_SIZE: [f64; 3] = [6000.0, 10.0, 6000.0];
const TERRAIN_CENTER: [f64; 3] = [0.0, 0.0, 0.0];
const CAMERA_POSITION: [f32; 3] = [0.0, 0.0, -40.0];
const TREE_SCALE: f64 = 4.0;
const TREE_ROTATION: f64 = 0.5;

fn terrain_world(normalized: [f64; 2]) -> [f32; 3] {
    [
        (TERRAIN_CENTER[0] - TERRAIN_SIZE[0] * 0.5 + normalized[0] * TERRAIN_SIZE[0]) as f32,
        0.0,
        (TERRAIN_CENTER[2] - TERRAIN_SIZE[2] * 0.5 + normalized[1] * TERRAIN_SIZE[2]) as f32,
    ]
}

fn camera(runtime: &mut Runtime) -> Result<u64, Box<dyn Error>> {
    let entity = runtime.create_runtime_object("TerrainCamera")?;
    let handle = runtime.register_render_camera(Some(entity));
    runtime.set_runtime_object_transform(
        entity,
        CAMERA_POSITION.map(f64::from),
        [0.0, 0.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    )?;
    let mut params = runtime
        .scene_camera()
        .ok_or("the scene camera")?
        .params;
    params.far_clip_plane = 10000.0;
    if !runtime.set_render_camera_params(handle, params) {
        return Err("the camera params".into());
    }
    Ok(handle)
}

fn flat_terrain_data() -> Result<TerrainData, Box<dyn Error>> {
    let data = TerrainData::new(3, TERRAIN_SIZE)?;
    let heights: Vec<([usize; 2], f64)> = (0..3)
        .flat_map(|row| (0..3).map(move |column| ([column, row], 0.0)))
        .collect();
    data.set_heights(&heights);
    Ok(data)
}

fn tree(prototype: usize, normalized: [f64; 2], rotation: f64) -> TreeInstance {
    TreeInstance {
        prototype,
        normalized_position: normalized,
        height_offset: 0.0,
        rotation_y: rotation,
        scale: TREE_SCALE,
    }
}

fn detail(normalized: [f64; 2]) -> DetailInstance {
    DetailInstance {
        prototype: 0,
        normalized_position: normalized,
        height_offset: 0.0,
        scale: 1.0,
    }
}

fn grass_prototype() -> DetailPrototype {
    DetailPrototype {
        name: String::from("Grass"),
        render_mode: DetailRenderMode::GrassBillboard,
        use_instancing: true,
        healthy_color: [0.3, 0.6, 0.2],
        dry_color: [0.6, 0.5, 0.2],
    }
}

fn translation(model: &Mat4) -> [f32; 3] {
    [model.get(3, 0), model.get(3, 1), model.get(3, 2)]
}

fn scale_of(model: &Mat4) -> f32 {
    let axis = [model.get(1, 0), model.get(1, 1), model.get(1, 2)];
    (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt()
}

fn yaw_of(model: &Mat4) -> f32 {
    (-model.get(0, 2)).atan2(model.get(0, 0))
}

fn vegetation(bindings: &[GpuMeshBinding]) -> Vec<&GpuMeshBinding> {
    bindings
        .iter()
        .filter(|binding| !binding.instance_transforms.is_empty())
        .collect()
}

fn batch_at<'a>(batches: &[&'a GpuMeshBinding], position: [f32; 3]) -> Option<&'a GpuMeshBinding> {
    batches.iter().copied().find(|binding| {
        binding
            .instance_transforms
            .iter()
            .any(|model| (translation(model)[2] - position[2]).abs() < 1e-3)
    })
}

#[test]
fn terrain_trees_in_and_out_of_frustum_yield_filtered_instanced_draw_batches()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    camera(&mut runtime)?;
    let entity = EntityId::new(42);
    let data = flat_terrain_data()?;
    data.add_tree_prototype(TreePrototype::tree_creator("Pine", 1));
    data.set_tree_instances(&[
        tree(0, [0.5, 0.5], TREE_ROTATION),
        tree(0, [0.5, 0.495], 0.0),
        tree(0, [0.5, 0.9], 0.0),
    ]);
    data.add_detail_prototype(grass_prototype());
    data.set_detail_instances(&[detail([0.5, 0.505]), detail([0.5, 0.52])]);
    runtime.terrain_mut().register_terrain(entity, &data, TERRAIN_CENTER)?;
    runtime.apply_terrain_render_meshes();

    let bindings = scene_gpu_meshes(&runtime);
    let batches = vegetation(&bindings);
    assert_eq!(
        batches.len(),
        2,
        "the tree batch and the detail batch draw as instanced batches"
    );

    let tree_batch = batch_at(&batches, terrain_world([0.5, 0.5])).ok_or("the tree batch")?;
    assert_eq!(
        tree_batch.instance_transforms.len(),
        1,
        "the tree the camera sees is the only tree of the batch that draws"
    );
    let model = &tree_batch.instance_transforms[0];
    let position = translation(model);
    assert!(
        (position[0] - terrain_world([0.5, 0.5])[0]).abs() < 1e-3
            && (position[1] - terrain_world([0.5, 0.5])[1]).abs() < 1e-3
            && (position[2] - terrain_world([0.5, 0.5])[2]).abs() < 1e-3,
        "the tree draws at the world position of its instance, {position:?}"
    );
    assert!(
        (scale_of(model) - TREE_SCALE as f32).abs() < 1e-4,
        "the tree draws at the scale of its instance"
    );
    assert!(
        (yaw_of(model) - TREE_ROTATION as f32).abs() < 1e-4,
        "the tree draws at the rotation of its instance"
    );

    assert!(
        batch_at(&batches, terrain_world([0.5, 0.495])).is_none(),
        "the tree behind the camera draws nothing"
    );
    assert!(
        batch_at(&batches, terrain_world([0.5, 0.9])).is_none(),
        "the tree beyond the tree distance draws nothing"
    );

    let detail_batch = batch_at(&batches, terrain_world([0.5, 0.505])).ok_or("the detail batch")?;
    assert_eq!(
        detail_batch.instance_transforms.len(),
        1,
        "the detail patch beyond the detail distance draws nothing"
    );
    Ok(())
}

#[test]
fn terrain_without_trees_adds_nothing_to_draw_list() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    camera(&mut runtime)?;
    let entity = EntityId::new(43);
    let data = flat_terrain_data()?;
    runtime
        .terrain_mut()
        .register_terrain(entity, &data, TERRAIN_CENTER)?;
    runtime.apply_terrain_render_meshes();

    let bindings = scene_gpu_meshes(&runtime);
    assert!(
        bindings
            .iter()
            .all(|binding| binding.instance_transforms.is_empty()),
        "a terrain without trees adds no vegetation to the draw list"
    );
    Ok(())
}

#[test]
fn a_tree_beyond_the_billboard_range_draws_nothing() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    camera(&mut runtime)?;
    let entity = EntityId::new(46);
    let data = flat_terrain_data()?;
    data.add_tree_prototype(TreePrototype::tree_creator("Pine", 1));
    data.set_tree_instances(&[tree(0, [0.5, 0.5], 0.0)]);
    runtime
        .terrain_mut()
        .register_terrain(entity, &data, TERRAIN_CENTER)?;
    runtime.apply_terrain_render_meshes();
    {
        let world = runtime.terrain_mut();
        let terrain = world.terrain_mut(entity).ok_or("the terrain")?;
        *terrain = terrain.clone().with_billboard_start(3000.0);
    }

    let bindings = scene_gpu_meshes(&runtime);
    assert!(
        bindings
            .iter()
            .all(|binding| binding.instance_transforms.is_empty()),
        "a tree whose billboard range is empty draws nothing"
    );
    Ok(())
}

#[test]
fn a_wind_zone_sways_the_trees_and_reports_the_wind_excluded_prototype()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    camera(&mut runtime)?;
    let entity = EntityId::new(44);
    let data = flat_terrain_data()?;
    data.add_tree_prototype(TreePrototype::tree_creator("Pine", 1));
    data.add_tree_prototype(TreePrototype::speed_tree_8("SpeedTree", 8));
    data.set_tree_instances(&[tree(0, [0.5, 0.5], 0.0), tree(1, [0.5, 0.51], 0.0)]);
    runtime
        .terrain_mut()
        .register_terrain(entity, &data, TERRAIN_CENTER)?;
    runtime.register_terrain_wind_zone(
        entity,
        WindZone::directional([1.0, 0.0, 0.0], 1.0, 0.0),
    );
    runtime.apply_terrain_render_meshes();

    let bindings = scene_gpu_meshes(&runtime);
    let batches = vegetation(&bindings);
    let swaying = batch_at(&batches, terrain_world([0.5, 0.5])).ok_or("the swaying tree batch")?;
    assert_eq!(
        swaying.instance_transforms.len(),
        1,
        "the tree the camera sees draws once"
    );
    let swayed = translation(&swaying.instance_transforms[0]);
    assert!(
        swayed[0] > terrain_world([0.5, 0.5])[0],
        "the wind zone pushes the tree downwind, {swayed:?}"
    );

    let still = batch_at(&batches, terrain_world([0.5, 0.51])).ok_or("the excluded tree batch")?;
    assert_eq!(still.instance_transforms.len(), 1, "the excluded tree draws once");
    let held = translation(&still.instance_transforms[0]);
    assert!(
        (held[0] - terrain_world([0.5, 0.51])[0]).abs() < 1e-3,
        "a prototype the wind excludes does not sway, {held:?}"
    );

    let diagnostics = runtime.terrain_wind_diagnostics();
    assert!(
        diagnostics
            .iter()
            .any(|(id, message)| *id == entity && message.contains("SpeedTree")),
        "the wind exclusion is reported, {diagnostics:?}"
    );
    assert!(
        runtime
            .diagnostics()
            .iter()
            .any(|(id, message)| *id == entity && message.contains("SpeedTree")),
        "the runtime reports the wind exclusion"
    );
    Ok(())
}
