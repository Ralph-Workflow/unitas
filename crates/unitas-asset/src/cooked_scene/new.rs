use std::collections::BTreeMap;

use super::CookedScene;
use crate::cooked_project::default_project;

impl CookedScene {
    /// An empty payload: every section empty and the default project
    /// settings, ready to be filled in and encoded.
    pub fn new(scene_name: impl Into<String>) -> Self {
        Self {
            scene_name: scene_name.into(),
            digest: 0,
            nodes: Vec::new(),
            scripts: Vec::new(),
            bodies: Vec::new(),
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            rigidbodies_2d: Vec::new(),
            audio: Vec::new(),
            reverb_zones: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers: Vec::new(),
            lights: Vec::new(),
            lights_2d: Vec::new(),
            environment: None,
            sprites: Vec::new(),
            particles: Vec::new(),
            trails: Vec::new(),
            animators: Vec::new(),
            nav_agents: Vec::new(),
            nav_obstacles: Vec::new(),
            nav_links: Vec::new(),
            nav_surfaces: Vec::new(),
            terrains: Vec::new(),
            canvases: Vec::new(),
            rect_transforms: Vec::new(),
            ui_elements: Vec::new(),
            layout_groups: Vec::new(),
            content_size_fitters: Vec::new(),
            dropdowns: Vec::new(),
            grid_layout_groups: Vec::new(),
            aspect_ratio_fitters: Vec::new(),
            tilemaps: Vec::new(),
            volumes: Vec::new(),
            volume_profiles: Vec::new(),
            cloths: Vec::new(),
            entity_layers: BTreeMap::new(),
            project_settings: default_project(),
        }
    }
}
