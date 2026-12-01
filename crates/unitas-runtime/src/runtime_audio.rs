use std::path::{Path, PathBuf};

use unitas_core::{EntityId, rotate_vector};

use crate::Runtime;

/// The directories a streamed cooked audio artifact may live in, for a
/// cooked scene loaded from `path`: the scene's own directory, that
/// directory's parent, and the project's audio import cache.
pub(crate) fn cooked_audio_roots(path: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(directory) = path.parent() {
        roots.push(directory.to_path_buf());
        if let Some(parent) = directory.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    roots.push(unitas_asset::audio_import::default_audio_cache_dir(
        &unitas_asset::audio_import::audio_asset_root(path),
    ));
    roots
}

/// Resolves a streamed cooked audio artifact to the file that holds it.
/// The artifact path is bundle relative, so it is probed against every
/// known root and against the working directory that the bytes route
/// falls back to.
#[cfg(not(target_arch = "wasm32"))]
fn resolve_streamed_artifact(roots: &[PathBuf], artifact_path: &str) -> Option<PathBuf> {
    let relative = Path::new(artifact_path);
    let file_name = relative.file_name()?;
    let mut candidates: Vec<PathBuf> = Vec::with_capacity(roots.len() * 2 + 16);
    for root in roots {
        candidates.push(root.join(relative));
        candidates.push(root.join(file_name));
    }
    if let Ok(working) = std::env::current_dir() {
        candidates.push(working.join(relative));
        candidates.push(working.join(file_name));
        // Bytes-only scene loads never prime `cooked_audio_roots`. Probe the
        // working tree for a staged bundle that holds the artifact under
        // Cooked/, the layout the device player and packaged bundles use.
        append_staged_bundle_candidates(&working, relative, file_name, &mut candidates);
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

/// Walks a shallow set of bundle-shaped directories under `working` looking
/// for `artifact_path` or `Cooked/<file_name>`.
#[cfg(not(target_arch = "wasm32"))]
fn append_staged_bundle_candidates(
    working: &Path,
    relative: &Path,
    file_name: &std::ffi::OsStr,
    candidates: &mut Vec<PathBuf>,
) {
    let mut stack = vec![working.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if visited >= 64 {
            break;
        }
        visited += 1;
        candidates.push(dir.join(relative));
        candidates.push(dir.join("Cooked").join(file_name));
        candidates.push(dir.join(file_name));
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if matches!(
                name.as_ref(),
                "target"
                    | "bundle"
                    | "Cooked"
                    | "staged"
                    | "device-lane"
                    | "Assets"
                    | "audio-cache"
            ) || name.starts_with("unitas")
            {
                stack.push(path);
            }
        }
    }
}

impl Runtime {
    /// Registers a streamed cooked audio artifact of a cooked scene. The
    /// wasm targets have no filesystem to open the artifact from, so the
    /// record stays pending until the host binds the bytes it fetched.
    pub(crate) fn register_cooked_streamed_audio(
        &mut self,
        entity: EntityId,
        artifact_path: &str,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        self.register_pending_audio_stream(entity, artifact_path);
        #[cfg(target_arch = "wasm32")]
        let _ = diagnostics;
        #[cfg(not(target_arch = "wasm32"))]
        self.bind_streamed_audio_artifact(entity, artifact_path, diagnostics);
    }

    /// Binds a streamed cooked audio artifact to its source through the
    /// storage-backed music stream, so the track's samples never become
    /// resident. A missing or unreadable artifact is reported through the
    /// unsupported-clip diagnostic channel.
    #[cfg(not(target_arch = "wasm32"))]
    fn bind_streamed_audio_artifact(
        &mut self,
        entity: EntityId,
        artifact_path: &str,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        let resolved = resolve_streamed_artifact(&self.cooked_audio_roots, artifact_path);
        let Some(path) = resolved else {
            self.report_unsupported_stream(
                entity,
                artifact_path,
                "the streamed audio artifact was not found",
                diagnostics,
            );
            return;
        };
        // A bytes-only load finds the artifact by probing; remember its
        // directory so later streamed sources in the same bundle resolve
        // without another tree walk.
        if self.cooked_audio_roots.is_empty() {
            self.cooked_audio_roots = cooked_audio_roots(&path);
        }
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(error) => {
                self.report_unsupported_stream(
                    entity,
                    artifact_path,
                    &error.to_string(),
                    diagnostics,
                );
                return;
            }
        };
        let reader: Box<dyn unitas_audio::ReadSeek> = Box::new(file);
        match self.audio.load_music_storage(reader) {
            Ok(stream) => {
                self.audio.set_source_music(entity, Some(stream));
                self.remove_pending_audio_stream(entity);
            }
            Err(error) => {
                self.report_unsupported_stream(
                    entity,
                    artifact_path,
                    &error.to_string(),
                    diagnostics,
                );
            }
        }
    }

    /// Registers a streamed cooked audio artifact the runtime still has to
    /// bind. The host fetches the artifact's bytes and binds them itself.
    pub(crate) fn register_pending_audio_stream(&mut self, entity: EntityId, artifact_path: &str) {
        self.pending_audio_streams
            .push((entity, artifact_path.to_string()));
    }

    /// Drops the pending record of an artifact the runtime bound.
    pub(crate) fn remove_pending_audio_stream(&mut self, entity: EntityId) {
        self.pending_audio_streams
            .retain(|(pending, _)| *pending != entity);
    }

    /// Reports a streamed audio artifact the runtime could not bind, the
    /// way an unsupported clip is reported today.
    #[cfg(not(target_arch = "wasm32"))]
    fn report_unsupported_stream(
        &mut self,
        entity: EntityId,
        artifact_path: &str,
        reason: &str,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        diagnostics.push((
            entity,
            format!(
                "AudioSource on entity {} failed to load streamed audio artifact '{}': {reason}",
                entity.as_u64(),
                artifact_path
            ),
        ));
        self.audio.mark_source_unsupported_clip(entity);
    }

    pub fn play_clip_at_point(
        &mut self,
        clip_id: u64,
        position: [f32; 3],
        volume: f32,
    ) -> EntityId {
        if clip_id == 0 || self.audio.clip(clip_id).is_none() {
            return EntityId::new(0);
        }
        let entity = self.ensure_audio_source(0);
        if !self
            .audio
            .play_clip_at_point(entity, clip_id, position, volume)
        {
            self.audio.remove_source(entity);
            return EntityId::new(0);
        }
        entity
    }

    /// Moves every audio source to the world position of its entity.
    pub(crate) fn sync_audio_source_positions(&mut self) {
        for scene in &self.scenes {
            for (entity, _) in &scene.audio_sources {
                if let Some(world_transform) = scene.graph.world_transform(*entity) {
                    self.audio
                        .set_source_position(*entity, world_transform.translation);
                }
            }
        }
    }

    /// Points the audio listener at the scene camera.
    pub(crate) fn sync_audio_listener(&mut self) {
        let Some(camera) = self.scene_camera() else {
            return;
        };
        let Some(entity) = camera.entity else {
            return;
        };
        let Some(transform) = self.entity_transform(entity) else {
            return;
        };
        let rotated = rotate_vector(transform.rotation, [0.0, 0.0, 1.0]);
        let len_sq = rotated[0] * rotated[0] + rotated[1] * rotated[1] + rotated[2] * rotated[2];
        let forward = if len_sq > 1e-8 {
            let inv_len = 1.0 / len_sq.sqrt();
            [
                rotated[0] * inv_len,
                rotated[1] * inv_len,
                rotated[2] * inv_len,
            ]
        } else {
            [0.0, 0.0, 1.0]
        };
        self.audio.set_listener(transform.translation, forward);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Runtime;

    #[test]
    fn a_pending_streamed_audio_record_registers_without_an_unsupported_clip_diagnostic() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let entity = EntityId::new(7);
        let artifact = "Cooked/music_ab12cd34.uaud";
        runtime.register_pending_audio_stream(entity, artifact);
        assert_eq!(
            runtime.pending_audio_streams,
            vec![(entity, artifact.to_string())]
        );
        let failed = runtime
            .audio()
            .source(entity)
            .map(|source| source.unsupported_clip)
            .unwrap_or(false);
        assert!(
            !failed,
            "a pending streamed artifact must not fail its audio source"
        );
    }

    #[test]
    fn binding_a_streamed_artifact_drops_its_pending_record() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let entity = EntityId::new(9);
        runtime.register_pending_audio_stream(entity, "Cooked/music_ab12cd34.uaud");
        runtime.remove_pending_audio_stream(entity);
        assert!(runtime.pending_audio_streams.is_empty());
    }
}
