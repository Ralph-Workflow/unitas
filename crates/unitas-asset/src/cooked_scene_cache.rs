//! Content-addressed cache for cooked scene payloads.
//!
//! The cache key is the scene payload's canonical whole-payload digest:
//! `cooked_scene::scene_digest` checksums the deterministic serialization of
//! every baked record, so two payloads with the same digest are
//! interchangeable and any dependency change flows into a baked record and
//! changes the digest. A hit is proven, not assumed: lookups read the payload
//! bytes, verify the indexed checksum, decode, and require the decoded
//! payload's canonical digest to equal the requested key before returning a
//! path or scene. Invalid content is a miss, never a hit.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cooked_scene::{scene_digest, CookedScene, CookedSceneError};

const CACHE_FILE_NAME: &str = "cooked-scenes.json";
const CACHE_FORMAT: &str = "unitas-cooked-scene-cache";
const CACHE_FORMAT_VERSION: i32 = 2;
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

    /// The cached entry for a scene, if the payload file is still present,
    /// byte-identical to what the cache recorded, decodes cleanly, and its
    /// canonical digest equals the scene's own canonical digest. Any failure
    /// is a miss.
    pub fn payload_path(&self, scene: &CookedScene) -> Option<PathBuf> {
        let key = scene_digest(scene);
        self.entries.get(&key)?;
        let path = self.payload_file_path(key);
        let bytes = fs::read(&path).ok()?;
        self.verify_payload(&bytes, key).ok()?;
        Some(path)
    }

    pub fn entry(&self, digest: u64) -> Option<&CookedSceneCacheEntry> {
        self.entries.get(&digest)
    }

    /// Store the payload under its digest and record the cache entry.
    /// Deterministic invalidation: a changed scene or dependency bakes a
    /// different digest and simply writes a new entry.
    pub fn store(&mut self, scene: &CookedScene) -> Result<PathBuf, CookedSceneCacheError> {
        let canonical = scene_digest(scene);
        if canonical != scene.digest {
            return Err(CookedSceneCacheError {
                path: self.payload_file_path(scene.digest),
                message: format!(
                    "cannot store a payload that declares the digest {:#x} while its content digests to {canonical:#x}",
                    scene.digest
                ),
            });
        }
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
        let path = self.payload_file_path(digest);
        let bytes = fs::read(&path).map_err(|error| CookedSceneError::Io {
            path,
            reason: error.to_string(),
        })?;
        self.verify_payload(&bytes, digest)
    }

    /// Fail closed on cached content: the bytes must carry the indexed
    /// checksum, decode, and their canonical whole-payload digest must equal
    /// the requested key — a legacy partial-key index can never masquerade
    /// as a hit.
    fn verify_payload(&self, bytes: &[u8], digest: u64) -> Result<CookedScene, CookedSceneError> {
        let entry = self
            .entries
            .get(&digest)
            .ok_or_else(|| CookedSceneError::Payload {
                section: "cache",
                reason: format!("digest {digest:#x} is not cached"),
            })?;
        let actual = hex_checksum(bytes);
        if actual != entry.payload_sha {
            return Err(CookedSceneError::Payload {
                section: "cache",
                reason: format!(
                    "payload checksum mismatch: the index records {} but the stored bytes hash to {actual}",
                    entry.payload_sha
                ),
            });
        }
        let scene = CookedScene::decode(bytes)?;
        let canonical = scene_digest(&scene);
        if canonical != digest || scene.digest != digest {
            return Err(CookedSceneError::Payload {
                section: "cache",
                reason: format!(
                    "payload identity mismatch: index key {digest:#x} but the payload digests to {canonical:#x} and declares {:#x}",
                    scene.digest
                ),
            });
        }
        Ok(scene)
    }

    pub fn save(&self) -> Result<(), CookedSceneCacheError> {
        let file = CookedSceneCacheFile {
            format: CACHE_FORMAT.to_string(),
            format_version: CACHE_FORMAT_VERSION,
            entries: self.entries.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|error| CookedSceneCacheError {
            path: self.file_path(),
            message: error.to_string(),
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
    let temp = path.with_extension(format!("{TEMP_SUFFIX}-{}", std::process::id()));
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
    fn cache_round_trips_a_payload_and_detects_change() -> Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("unitas_cooked_scene_cache_{}", std::process::id()));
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
        scene.digest = crate::cooked_scene::scene_digest(&scene);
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
        changed.digest = crate::cooked_scene::scene_digest(&changed);
        assert_ne!(changed.digest, scene.digest);
        let miss = reloaded.load_payload(changed.digest);
        assert!(miss.is_err());

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }

    fn cache_dir(tag: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "unitas_cooked_scene_cache_{tag}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        directory
    }

    fn scene_with_root(name: &str) -> CookedScene {
        let mut scene = empty_scene(name);
        scene.nodes.push(crate::cooked_scene::CookedNode {
            id: 1,
            name: "Root".to_string(),
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            parent: None,
        });
        scene
    }

    #[test]
    fn tampered_and_deleted_payloads_are_misses() -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("tamper");
        let mut cache = CookedSceneCache::open(&directory);
        let mut scene = scene_with_root("Alpha");
        scene.digest = crate::cooked_scene::scene_digest(&scene);
        let path = cache.store(&scene)?;
        cache.save()?;

        // Corrupted bytes behind a live entry: a miss, never a hit.
        let mut bytes = fs::read(&path)?;
        bytes[0] ^= 0xff;
        fs::write(&path, &bytes)?;
        assert_eq!(cache.payload_path(&scene), None);
        assert!(cache.load_payload(scene.digest).is_err());

        // Deleted payload file: also a miss.
        fs::remove_file(&path)?;
        assert_eq!(cache.payload_path(&scene), None);
        assert!(cache.load_payload(scene.digest).is_err());

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }

    #[test]
    fn garbage_payload_bytes_are_a_miss() -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("garbage");
        let mut cache = CookedSceneCache::open(&directory);
        let mut scene = scene_with_root("Alpha");
        scene.digest = crate::cooked_scene::scene_digest(&scene);
        let path = cache.store(&scene)?;
        fs::write(&path, b"not a cooked scene payload at all")?;

        assert_eq!(cache.payload_path(&scene), None);
        assert!(cache.load_payload(scene.digest).is_err());

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }

    #[test]
    fn index_key_must_match_decoded_payload_digest() -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("identity");
        let mut cache = CookedSceneCache::open(&directory);

        let mut alpha = scene_with_root("Alpha");
        alpha.digest = crate::cooked_scene::scene_digest(&alpha);
        let payload = alpha.encode()?;

        // Hand-crafted partial-key index: Alpha's bytes filed under a key
        // no payload content matches, exactly what a stale legacy index does.
        let beta_digest = crate::cooked_scene::scene_digest(&empty_scene("Beta"));
        let planted = cache.payload_file_path(beta_digest);
        write_atomic(&planted, &payload)?;
        cache.entries.insert(
            beta_digest,
            CookedSceneCacheEntry {
                digest: beta_digest,
                scene_name: "Beta".to_string(),
                payload_sha: hex_checksum(&payload),
                record_count: alpha.nodes.len(),
            },
        );

        let mut beta = empty_scene("Beta");
        beta.digest = beta_digest;
        assert_eq!(cache.payload_path(&beta), None);
        let Err(error) = cache.load_payload(beta_digest) else {
            return Err("a foreign key must not load".into());
        };
        let message = error.to_string();
        assert!(
            message.contains("identity mismatch")
                && message.contains(&format!("{beta_digest:#x}"))
                && message.contains(&format!("{:#x}", alpha.digest)),
            "diagnostic must name both digests: {message}"
        );

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }

    #[test]
    fn v1_index_files_open_empty_and_rebuild() -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("legacy");
        fs::create_dir_all(&directory)?;
        let v1 = CookedSceneCacheFile {
            format: CACHE_FORMAT.to_string(),
            format_version: 1,
            entries: BTreeMap::from([(
                42u64,
                CookedSceneCacheEntry {
                    digest: 42,
                    scene_name: "Legacy".to_string(),
                    payload_sha: "0000000000000000".to_string(),
                    record_count: 0,
                },
            )]),
        };
        fs::write(directory.join(CACHE_FILE_NAME), serde_json::to_vec(&v1)?)?;

        let cache = CookedSceneCache::open(&directory);
        assert!(cache.is_empty());

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }
}
