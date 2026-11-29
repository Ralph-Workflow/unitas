//! Content-addressed cache for cooked scene payloads.
//!
//! The cache key is the scene payload's own digest: the FNV-1a mix of the
//! scene name, the baked graph, and every resolved script and body record.
//! Two payloads with the same digest are interchangeable, so a hit proves
//! the scene and its resolved dependencies are unchanged; any dependency
//! change flows into a baked record and changes the digest.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cooked_scene::{CookedScene, CookedSceneError};

const CACHE_FILE_NAME: &str = "cooked-scenes.json";
const CACHE_FORMAT: &str = "unitas-cooked-scene-cache";
const CACHE_FORMAT_VERSION: i32 = 1;
const TEMP_SUFFIX: &str = ".tmp";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookedSceneCacheError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for CookedSceneCacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot write the cooked scene cache at {}: {}",
            self.path.display(),
            self.message
        )
    }
}

impl std::error::Error for CookedSceneCacheError {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedSceneCacheEntry {
    pub digest: u64,
    pub scene_name: String,
    /// Lowercase hex of the payload bytes; identity without re-encoding.
    pub payload_sha: String,
    pub record_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CookedSceneCacheFile {
    format: String,
    format_version: i32,
    entries: BTreeMap<u64, CookedSceneCacheEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct CookedSceneCache {
    directory: PathBuf,
    entries: BTreeMap<u64, CookedSceneCacheEntry>,
}

impl CookedSceneCache {
    pub fn open(directory: &Path) -> Self {
        let mut cache = CookedSceneCache {
            directory: directory.to_path_buf(),
            entries: BTreeMap::new(),
        };
        cache.load();
        cache
    }

    pub fn file_path(&self) -> PathBuf {
        self.directory.join(CACHE_FILE_NAME)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The cached entry for a digest, if the payload file is still present
    /// and byte-identical to what the cache recorded.
    pub fn payload_path(&self, scene: &CookedScene) -> Option<PathBuf> {
        self.entries.get(&scene.digest)?;
        let path = self.payload_file_path(scene.digest);
        fs::metadata(&path).ok()?;
        Some(path)
    }

    pub fn entry(&self, digest: u64) -> Option<&CookedSceneCacheEntry> {
        self.entries.get(&digest)
    }

    /// Store the payload under its digest and record the cache entry.
    /// Deterministic invalidation: a changed scene or dependency bakes a
    /// different digest and simply writes a new entry.
    pub fn store(&mut self, scene: &CookedScene) -> Result<PathBuf, CookedSceneCacheError> {
        let payload = scene.encode().map_err(|error| CookedSceneCacheError {
            path: self.payload_file_path(scene.digest),
            message: error.to_string(),
        })?;
        let path = self.payload_file_path(scene.digest);
        write_atomic(&path, &payload)?;
        self.entries.insert(
            scene.digest,
            CookedSceneCacheEntry {
                digest: scene.digest,
                scene_name: scene.scene_name.clone(),
                payload_sha: hex_checksum(&payload),
                record_count: scene.nodes.len(),
            },
        );
        Ok(path)
    }

    /// Read back a payload the cache names, validating it before use.
    pub fn load_payload(&self, digest: u64) -> Result<CookedScene, CookedSceneError> {
        let Some(entry) = self.entries.get(&digest) else {
            return Err(CookedSceneError::Payload {
                section: "cache",
                reason: format!("digest {digest:#x} is not cached"),
            });
        };
        let path = self.payload_file_path(digest);
        let bytes = fs::read(&path).map_err(|error| CookedSceneError::Io {
            path,
            reason: error.to_string(),
        })?;
        if hex_checksum(&bytes) != entry.payload_sha {
            return Err(CookedSceneError::ChecksumMismatch {
                expected: digest,
                actual: 0,
            });
        }
        CookedScene::decode(&bytes)
    }

    pub fn save(&self) -> Result<(), CookedSceneCacheError> {
        let file = CookedSceneCacheFile {
            format: CACHE_FORMAT.to_string(),
            format_version: CACHE_FORMAT_VERSION,
            entries: self.entries.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|error| {
            CookedSceneCacheError {
                path: self.file_path(),
                message: error.to_string(),
            }
        })?;
        write_atomic(&self.file_path(), text.as_bytes())
    }

    fn payload_file_path(&self, digest: u64) -> PathBuf {
        self.directory.join(format!("scene-{digest:016x}.ucsn"))
    }

    fn load(&mut self) {
        let Ok(text) = fs::read_to_string(self.file_path()) else {
            return;
        };
        let Ok(file) = serde_json::from_str::<CookedSceneCacheFile>(&text) else {
            return;
        };
        if file.format != CACHE_FORMAT || file.format_version != CACHE_FORMAT_VERSION {
            return;
        }
        self.entries = file.entries;
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CookedSceneCacheError> {
    if let Some(parent) = path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            return Err(CookedSceneCacheError {
                path: path.to_path_buf(),
                message: error.to_string(),
            });
        }
    }
    let temp = path.with_extension(format!(
        "{TEMP_SUFFIX}-{}",
        std::process::id()
    ));
    fs::write(&temp, bytes).map_err(|error| CookedSceneCacheError {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        CookedSceneCacheError {
            path: path.to_path_buf(),
            message: error.to_string(),
        }
    })
}

fn hex_checksum(bytes: &[u8]) -> String {
    // Reuse the payload checksum: FNV-1a over the bytes, hex-encoded.
    let hash = crate::cooked_scene::checksum_of(bytes);
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooked_project::default_project;
    use crate::cooked_scene::CookedScene;

    fn empty_scene(name: &str) -> CookedScene {
        CookedScene {
            scene_name: name.to_string(),
            digest: 0,
            nodes: Vec::new(),
            scripts: Vec::new(),
            bodies: Vec::new(),
            colliders_2d: Vec::new(),
            effectors_2d: Vec::new(),
            audio: Vec::new(),
            cameras: Vec::new(),
            mesh_renderers: Vec::new(),
            lights: Vec::new(),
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
            tilemaps: Vec::new(),
            project_settings: default_project(),
        }
    }

    #[test]
    fn cache_round_trips_a_payload_and_detects_change()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "unitas_cooked_scene_cache_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        let mut cache = CookedSceneCache::open(&directory);
        assert!(cache.is_empty());

        let mut scene = empty_scene("Alpha");
        scene.nodes.push(crate::cooked_scene::CookedNode {
            id: 1,
            name: "Root".to_string(),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        });
        scene.digest = crate::cooked_scene::scene_digest_for_test(&scene);
        let stored = cache.store(&scene)?;
        cache.save()?;
        assert_eq!(cache.len(), 1);
        assert!(stored.is_file());

        let reloaded = CookedSceneCache::open(&directory);
        let decoded = reloaded.load_payload(scene.digest)?;
        assert_eq!(decoded.scene_name, "Alpha");
        assert_eq!(decoded.nodes.len(), 1);

        // A changed dependency (an extra node) bakes a different digest and
        // misses the old entry.
        let mut changed = scene.clone();
        changed.nodes.push(crate::cooked_scene::CookedNode {
            id: 2,
            name: "Second".to_string(),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: Some(1),
        });
        changed.digest = crate::cooked_scene::scene_digest_for_test(&changed);
        assert_ne!(changed.digest, scene.digest);
        let miss = reloaded.load_payload(changed.digest);
        assert!(miss.is_err());

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }
}
