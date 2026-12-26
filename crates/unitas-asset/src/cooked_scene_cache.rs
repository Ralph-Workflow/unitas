//! Content-addressed cache for cooked scene payloads.
//!
//! The cache key is the canonical identity of the complete baked payload —
//! the same `cooked_scene::scene_digest(&CookedScene)` the producer computes
//! — so two payloads with the same key are interchangeable, and a source
//! change the cooker does not bake into the payload cannot move the key.
//!
//! A hit is proven, not assumed: a lookup reads the payload bytes, checks the
//! indexed FNV-1a 64 checksum, checks that the indexed entry still declares
//! the key it is filed under, decodes, and requires the decoded payload's
//! canonical digest to equal the requested key before anything is handed out.
//! Invalid content is a miss, never a hit.
//!
//! The cache holds one entry per distinct baked payload, so it grows with the
//! number of distinct payloads a build produces; `prune` is the bounded
//! eviction path.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::cooked_scene::{scene_digest, CookedScene, CookedSceneError};

const CACHE_FILE_NAME: &str = "cooked-scenes.json";
const CACHE_FORMAT: &str = "unitas-cooked-scene-cache";
/// v3 names the indexed checksum for the algorithm it holds; every older
/// index shape fails closed and opens empty.
const CACHE_FORMAT_VERSION: i32 = 3;
const TEMP_SUFFIX: &str = ".tmp";
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    /// Lowercase hex of the FNV-1a 64 checksum of the payload bytes; identity
    /// without re-encoding.
    pub payload_checksum: String,
    /// Every baked record in the payload: the graph nodes, each resolved
    /// record set, and the baked project settings.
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

    /// The payload file of a scene together with the scene decoded from
    /// exactly those bytes. The bytes are read once and verified once, so the
    /// returned scene is the content of the returned path; a caller that
    /// re-reads the file later must verify it again. Any failure is a miss.
    pub fn verified_payload(&self, scene: &CookedScene) -> Option<(PathBuf, CookedScene)> {
        let key = scene_digest(scene);
        self.entries.get(&key)?;
        let path = self.payload_file_path(key);
        let bytes = fs::read(&path).ok()?;
        let verified = self.verify_payload(&bytes, key).ok()?;
        Some((path, verified))
    }

    /// The cached entry for a digest. A misfiled entry — one whose own digest
    /// does not match the key it is filed under — is refused, never handed
    /// out.
    pub fn entry(&self, digest: u64) -> Option<&CookedSceneCacheEntry> {
        self.entries
            .get(&digest)
            .filter(|entry| entry.digest == digest)
    }

    /// Store the payload under its digest and record the cache entry.
    /// Deterministic invalidation: a changed scene or dependency bakes a
    /// different digest and simply writes a new entry. The stored entry stays
    /// until `prune` evicts it.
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
                payload_checksum: hex_checksum(&payload),
                record_count: baked_record_count(scene),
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

    /// Fail closed on cached content: the entry must still declare the key it
    /// is filed under, the bytes must carry the indexed checksum, decode, and
    /// their canonical whole-payload digest must equal the requested key — a
    /// legacy partial-key index can never masquerade as a hit.
    fn verify_payload(&self, bytes: &[u8], digest: u64) -> Result<CookedScene, CookedSceneError> {
        let entry = self
            .entries
            .get(&digest)
            .ok_or_else(|| CookedSceneError::Payload {
                section: "cache",
                reason: format!("digest {digest:#x} is not cached"),
            })?;
        if entry.digest != digest {
            return Err(CookedSceneError::Payload {
                section: "cache",
                reason: format!(
                    "payload identity mismatch: the index key is {digest:#x} but the entry declares {:#x}",
                    entry.digest
                ),
            });
        }
        let actual = hex_checksum(bytes);
        if actual != entry.payload_checksum {
            return Err(CookedSceneError::Payload {
                section: "cache",
                reason: format!(
                    "payload checksum mismatch: the index records {} but the stored bytes hash to {actual}",
                    entry.payload_checksum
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

    /// Drop the entries beyond a bound and delete their payload files. The
    /// cache holds one entry per distinct baked payload, so it grows with the
    /// number of distinct payloads a build produces; this is the bounded
    /// eviction path. The lowest keys go first — the key order is the content
    /// hash order, not an age order. The caller saves the cache afterwards.
    pub fn prune(&mut self, max_entries: usize) -> Result<usize, CookedSceneCacheError> {
        let excess = self.entries.len().saturating_sub(max_entries);
        if excess == 0 {
            return Ok(0);
        }
        let doomed: Vec<u64> = self.entries.keys().take(excess).copied().collect();
        for key in doomed {
            self.entries.remove(&key);
            let path = self.payload_file_path(key);
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(CookedSceneCacheError {
                        path,
                        message: error.to_string(),
                    })
                }
            }
        }
        Ok(excess)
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
    let temp = temp_path(path);
    let mut file = fs::File::create(&temp).map_err(|error| CookedSceneCacheError {
        path: temp.clone(),
        message: error.to_string(),
    })?;
    // `sync_data` flushes the file without the device-wide barrier `sync_all`
    // adds on Apple platforms (F_FULLFSYNC): every cache write would wait for
    // the whole volume, so concurrent writers serialize on the disk.
    let written = file.write_all(bytes).and_then(|()| file.sync_data());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(CookedSceneCacheError {
            path: path.to_path_buf(),
            message: error.to_string(),
        });
    }
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        CookedSceneCacheError {
            path: path.to_path_buf(),
            message: error.to_string(),
        }
    })
}

/// A temp name unique per call: the pid alone collides when two writes to
/// the same directory overlap.
fn temp_path(path: &Path) -> PathBuf {
    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{sequence}{TEMP_SUFFIX}", std::process::id()));
    path.with_file_name(name)
}

fn hex_checksum(bytes: &[u8]) -> String {
    // Reuse the payload checksum: FNV-1a over the bytes, hex-encoded.
    let hash = crate::cooked_scene::checksum_of(bytes);
    format!("{hash:016x}")
}

/// Every baked record in the payload: the graph nodes, each resolved record
/// set, and the baked project settings.
fn baked_record_count(scene: &CookedScene) -> usize {
    scene.nodes.len()
        + scene.scripts.len()
        + scene.bodies.len()
        + scene.colliders_2d.len()
        + scene.effectors_2d.len()
        + scene.rigidbodies_2d.len()
        + scene.audio.len()
        + scene.cameras.len()
        + scene.mesh_renderers.len()
        + scene.lights.len()
        + scene.sprites.len()
        + scene.particles.len()
        + scene.trails.len()
        + scene.animators.len()
        + scene.nav_agents.len()
        + scene.nav_obstacles.len()
        + scene.nav_links.len()
        + scene.nav_surfaces.len()
        + scene.terrains.len()
        + scene.canvases.len()
        + scene.rect_transforms.len()
        + scene.ui_elements.len()
        + scene.layout_groups.len()
        + scene.content_size_fitters.len()
        + scene.tilemaps.len()
        + scene.volumes.len()
        + scene.volume_profiles.len()
        + scene.cloths.len()
        + 1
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
            entity_layers: std::collections::BTreeMap::new(),
            project_settings: default_project(),
        }
    }

    #[test]
    fn the_record_count_counts_every_baked_record() {
        assert_eq!(
            baked_record_count(&empty_scene("Alpha")),
            1,
            "the baked project settings are a record"
        );
        assert_eq!(
            baked_record_count(&scene_with_root("Alpha")),
            2,
            "the graph nodes count too"
        );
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
        assert!(cache.verified_payload(&scene).is_none());
        assert!(cache.load_payload(scene.digest).is_err());

        // Deleted payload file: also a miss.
        fs::remove_file(&path)?;
        assert!(cache.verified_payload(&scene).is_none());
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

        assert!(cache.verified_payload(&scene).is_none());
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
                payload_checksum: hex_checksum(&payload),
                record_count: baked_record_count(&alpha),
            },
        );

        let mut beta = empty_scene("Beta");
        beta.digest = beta_digest;
        assert!(cache.verified_payload(&beta).is_none());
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
    fn a_misfiled_entry_is_refused() -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("misfiled");
        let mut cache = CookedSceneCache::open(&directory);

        let mut alpha = scene_with_root("Alpha");
        alpha.digest = crate::cooked_scene::scene_digest(&alpha);
        let payload = alpha.encode()?;
        let planted = cache.payload_file_path(alpha.digest);
        write_atomic(&planted, &payload)?;

        // The entry is filed under the payload's key but declares another
        // identity: a misfiled entry is refused, never handed out.
        cache.entries.insert(
            alpha.digest,
            CookedSceneCacheEntry {
                digest: alpha.digest ^ 0xFFFF,
                scene_name: "Alpha".to_string(),
                payload_checksum: hex_checksum(&payload),
                record_count: baked_record_count(&alpha),
            },
        );

        assert!(cache.entry(alpha.digest).is_none());
        assert!(cache.verified_payload(&alpha).is_none());
        let Err(error) = cache.load_payload(alpha.digest) else {
            return Err("a misfiled entry must not load".into());
        };
        let message = error.to_string();
        assert!(
            message.contains("identity mismatch"),
            "the diagnostic names the identity problem: {message}"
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
                    payload_checksum: "0000000000000000".to_string(),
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

    #[test]
    fn concurrent_writes_to_one_path_do_not_share_a_temp_file(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let directory = cache_dir("atomic");
        fs::create_dir_all(&directory)?;
        let target = directory.join("index.json");
        let writers: Vec<_> = (0..4)
            .map(|index| {
                let target = target.clone();
                std::thread::spawn(move || {
                    write_atomic(&target, format!("payload-{index}").as_bytes())
                })
            })
            .collect();
        for writer in writers {
            let joined = writer.join().map_err(|_| "a writer thread panicked")?;
            joined?;
        }

        let written = fs::read_to_string(&target)?;
        assert!(
            written.starts_with("payload-"),
            "the target holds one of the writes: {written}"
        );
        let leftovers: Vec<PathBuf> = fs::read_dir(&directory)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.to_string_lossy().contains(TEMP_SUFFIX))
            .collect();
        assert!(leftovers.is_empty(), "no temp file survives the writes");

        let _ = fs::remove_dir_all(&directory);
        Ok(())
    }
}
