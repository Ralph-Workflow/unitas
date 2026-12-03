//! Authored per-entity layer plumbing for scene loads.
//!
//! The scene assembly records the Unity `m_Layer` of every game object.
//! This module carries that map from the assembly into the runtime so a
//! layer-masked navmesh surface filters an entity by the layer it was
//! authored with.

use std::path::Path;

use unitas_asset::cooked_scene::CookedScene;
use unitas_asset::meta::GuidIndex;
use unitas_asset::scene::{assemble_scene_file_bundle, assemble_scene_file_with_index};
use unitas_core::EntityId;

use super::error::RuntimeError;
use super::runtime::cooked_project_settings;
use super::runtime::{CookedSceneRecords, LoadSceneMode, Runtime};

/// The authored layer of every game object in a Unity source scene, read
/// from the same assembly the payload was cooked from. A scene that cannot
/// be assembled again yields no layers, and the runtime keeps its fallback.
pub(crate) fn authored_entity_layers_for_source(
    path: &Path,
) -> std::collections::BTreeMap<EntityId, u32> {
    let assembled = assemble_scene_file_bundle(path).ok().or_else(|| {
        path.parent()
            .and_then(|parent| GuidIndex::build(parent).ok())
            .and_then(|index| assemble_scene_file_with_index(path, &index).ok())
    });
    assembled
        .map(|scene| scene.entity_layers)
        .unwrap_or_default()
}

impl Runtime {
    /// render-only entity by the layer it was authored with.
    pub(crate) fn load_cooked_scene_bytes_with_hook_and_layers<H>(
        &mut self,
        bytes: &[u8],
        mode: LoadSceneMode,
        mut hook: H,
        entity_layers: std::collections::BTreeMap<EntityId, u32>,
    ) -> Result<usize, RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let cooked = CookedScene::decode(bytes)
            .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
        let settings = cooked_project_settings(&cooked.project_settings);
        let records = CookedSceneRecords::from_cooked(&cooked)?;
        // A load consumes the pending local physics scene, so a load that
        // fails leaves none behind for the next one.
        let local_scene = self.physics.take_pending_local_scene();
        self.prepare_scene_load(mode, &settings, &mut hook);
        if mode == LoadSceneMode::Single {
            // A single load replaces the scene set, so the local physics
            // scenes of the replaced scenes go with it.
            self.physics.clear_local_scenes_except(local_scene);
        }
        let entity_base = self.next_entity_base();
        let loaded = self.materialize_cooked_scene(
            &cooked,
            records,
            entity_base,
            &entity_layers,
            local_scene,
        )?;
        let (scene, entity_layers) = loaded;
        self.finish_scene_load(scene, entity_layers)
    }
}
