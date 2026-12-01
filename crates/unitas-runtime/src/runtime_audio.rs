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
fn resolve_streamed_artifact(roots: &[PathBuf], artifact_path: &str) -> Option<PathBuf> {
    let relative = Path::new(artifact_path);
    let file_name = relative.file_name()?;
    let mut candidates: Vec<PathBuf> = Vec::with_capacity(roots.len() * 2 + 2);
    for root in roots {
        candidates.push(root.join(relative));
        candidates.push(root.join(file_name));
    }
    if let Ok(working) = std::env::current_dir() {
        candidates.push(working.join(relative));
        candidates.push(working.join(file_name));
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

impl Runtime {
    /// Binds a streamed cooked audio artifact to its source through the
    /// storage-backed music stream, so the track's samples never become
    /// resident. A missing or unreadable artifact is reported through the
    /// unsupported-clip diagnostic channel.
    pub(crate) fn bind_streamed_audio_artifact(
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

    /// Reports a streamed audio artifact the runtime could not bind, the
    /// way an unsupported clip is reported today.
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

    /// Logs the native audio diagnostics every fifteenth audio update.
    pub(crate) fn tick_audio_diagnostics(&mut self) {
        self.audio_diagnostic_frames += 1;
        if self.audio_diagnostic_frames.is_multiple_of(15) {
            self.log_audio_diagnostics();
        }
    }

    /// Logs the source, mixer route, cursor, and listener state of every source.
    fn log_audio_diagnostics(&self) {
        let mixer = self.audio.mixer();
        let sample = mixer.sample();
        for (entity, _) in self
            .scenes
            .iter()
            .flat_map(|scene| scene.audio_sources.iter())
        {
            let Some(source) = self.audio.source(*entity) else {
                continue;
            };
            let route = mixer.route_of(entity.as_u64()).unwrap_or("<default>");
            let (group_pitch, group_volume) = match mixer.group_index(route) {
                Some(index) => (
                    mixer.effective_pitch_at(index, sample),
                    mixer.effective_volume_at(index, sample),
                ),
                None => (-1.0, -1.0),
            };
            let clip = source.clip.and_then(|id| self.audio.clip(id));
            println!(
                "[audio-diag-native] entity={} state={:?} clip={:?} rate={:?} frames={:?} route={} gpitch={} gvol={} spitch={} svol={} time={} cursor={} one_shot={} listener={:?}",
                entity.as_u64(),
                source.state,
                source.clip,
                clip.map(|clip| clip.sample_rate),
                clip.map(|clip| clip.frame_count()),
                route,
                group_pitch,
                group_volume,
                source.pitch,
                source.volume,
                source.time,
                source.sample_cursor,
                source.one_shot_active,
                self.audio.listener().map(|listener| listener.position),
            );
        }
    }
}
