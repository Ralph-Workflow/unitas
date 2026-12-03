//! The sky the renderer draws behind the scene, and the cubemap it samples.
//!
//! A cubemap the scene names travels with the sky settings, so the renderer
//! uploads it once and binds it for the sky pass.

use std::sync::Arc;

use super::{Renderer, lock};
use crate::skybox::{SkyboxCubemap, SkyboxSettings, create_skybox_cubemap_bind_group};

impl Renderer {
    /// Sets the sky drawn behind the scene. A cubemap the scene names is
    /// uploaded once and bound for the sky pass.
    pub fn set_skybox_settings(&self, settings: SkyboxSettings) {
        let cubemap = settings.cubemap.clone();
        {
            let mut state = lock(&self.lighting);
            state.environment.skybox = settings;
        }
        if let Some(cubemap) = cubemap {
            self.bind_skybox_cubemap(cubemap);
        }
    }

    /// Uploads the cubemap the sky samples, unless it is already bound.
    fn bind_skybox_cubemap(&self, cubemap: Arc<SkyboxCubemap>) {
        {
            let bound = lock(&self.bound_skybox_cubemap);
            if bound
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &cubemap))
            {
                return;
            }
        }
        let bind_group = create_skybox_cubemap_bind_group(
            &self.device,
            &self.queue,
            &self.skybox_cubemap_layout,
            &cubemap,
            true,
        );
        *lock(&self.skybox_cubemap_bind_group) = Some(bind_group);
        *lock(&self.bound_skybox_cubemap) = Some(cubemap);
    }
}
