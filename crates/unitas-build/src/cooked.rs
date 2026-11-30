use std::fs;
use std::path::{Path, PathBuf};

pub use unitas_asset::audio_import::{
    cook_audio_candidates, cook_project_audio, default_audio_cache_dir, is_audio_source_path,
    load_or_cook_audio, load_or_cook_audio_with_cache, CookedAudio, CookedAudioEntry,
    CookedAudioManifest, AUDIO_IMPORTER_VERSION, COOKED_AUDIO_FORMAT_VERSION, COOKED_AUDIO_MAGIC,
};
pub use unitas_asset::cooked_scene::{
    cook_scene_file, scene_digest, CookedScene, CookedSceneError, COOKED_SCENE_MAGIC,
    COOKED_SCENE_VERSION,
};
pub use unitas_asset::cooked_scene_cache::{CookedSceneCache, CookedSceneCacheError};
use unitas_asset::dependencies::ImportSessionReport;
use unitas_asset::import_cache::ImportCacheError;
pub use unitas_asset::meta::{GuidIndex, MetaError};
pub use unitas_asset::model::{
    cook_mesh_candidates, cook_project_meshes, default_mesh_cache_dir, is_mesh_source_path,
    is_model_source_path, load_or_cook_mesh, load_or_cook_mesh_with_cache, CookedMesh,
    CookedMeshEntry, CookedMeshManifest, COOKED_MESH_DIR_NAME, COOKED_MESH_EXTENSION,
    COOKED_MESH_FORMAT_VERSION, COOKED_MESH_IMPORTER, COOKED_MESH_MAGIC,
    COOKED_MESH_MANIFEST_FILENAME, COOKED_MESH_MANIFEST_FORMAT,
    COOKED_MESH_MANIFEST_FORMAT_VERSION, MESH_IMPORTER_VERSION,
};
pub use unitas_asset::texture::{
    cook_project_textures, cook_texture_candidates, default_texture_cache_dir,
    is_texture_source_path, load_or_cook_texture, load_or_cook_texture_with_cache, CookedTexture,
    CookedTextureEntry, CookedTextureManifest, COOKED_DIR_NAME, COOKED_MANIFEST_FILENAME,
    COOKED_MANIFEST_FORMAT, COOKED_MANIFEST_FORMAT_VERSION, COOKED_TEXTURE_FORMAT_VERSION,
    COOKED_TEXTURE_MAGIC,
};

pub use unitas_asset::video_import::{
    cook_project_videos, default_video_cache_dir, is_video_source_path, load_or_cook_video,
    load_or_cook_video_with_cache, CookedVideo, CookedVideoEntry, CookedVideoManifest,
    COOKED_VIDEO_DIR_NAME, COOKED_VIDEO_EXTENSION, COOKED_VIDEO_FORMAT_VERSION, COOKED_VIDEO_MAGIC,
    COOKED_VIDEO_MANIFEST_FILENAME, COOKED_VIDEO_MANIFEST_FORMAT,
    COOKED_VIDEO_MANIFEST_FORMAT_VERSION, VIDEO_IMPORTER_VERSION,
};

use crate::bundle::BundleError;

/// The staged cooked scene payload's file extension; the content-addressed
/// cache files the same artifact as `scene-{digest:016x}.ucsn`.
pub const COOKED_SCENE_EXTENSION: &str = "ucsn";
pub const COOKED_SCENE_MANIFEST_FILENAME: &str = "scene-manifest.json";
pub const COOKED_SCENE_MANIFEST_FORMAT: &str = "unitas-cooked-scene-manifest";
pub const COOKED_SCENE_MANIFEST_FORMAT_VERSION: u32 = 1;

pub fn stage_project_assets_without_raw_textures(
    project_root: &Path,
    output_dir: &Path,
) -> Result<(), BundleError> {
    let source = project_root.join("Assets");
    if !source.is_dir() {
        return Ok(());
    }
    let destination = output_dir.join("Assets");
    if destination.starts_with(&source) {
        return Ok(());
    }
    copy_non_texture_directory(&source, &destination)
}

fn build_import_cache_dir(project_root: &Path, kind: &str) -> PathBuf {
    let key = crate::sha256::content_hash_hex(project_root.to_string_lossy().as_bytes());
    let base = crate::licensing::workspace_root()
        .map(|root| root.join("target").join("unitas-cooked-import-cache"))
        .unwrap_or_else(|| std::env::temp_dir().join("unitas-cooked-import-cache"));
    base.join(key).join(kind)
}

pub fn stage_project_cooked_textures(
    project_root: &Path,
    output_dir: &Path,
) -> Result<(CookedTextureManifest, ImportSessionReport), BundleError> {
    let cache_dir = build_import_cache_dir(project_root, "texture");
    stage_project_cooked_textures_with_cache(project_root, &cache_dir, output_dir)
}

pub fn stage_project_cooked_textures_with_cache(
    project_root: &Path,
    cache_dir: &Path,
    output_dir: &Path,
) -> Result<(CookedTextureManifest, ImportSessionReport), BundleError> {
    let cooked_dir = output_dir.join(COOKED_DIR_NAME);
    clean_cooked_files(&cooked_dir, "utex", COOKED_MANIFEST_FILENAME)?;
    cook_project_textures(project_root, cache_dir, &cooked_dir).map_err(map_cache_error)
}

pub fn stage_project_cooked_meshes(
    project_root: &Path,
    output_dir: &Path,
) -> Result<(CookedMeshManifest, ImportSessionReport), BundleError> {
    let cache_dir = build_import_cache_dir(project_root, "mesh");
    stage_project_cooked_meshes_with_cache(project_root, &cache_dir, output_dir)
}

pub fn stage_project_cooked_meshes_with_cache(
    project_root: &Path,
    cache_dir: &Path,
    output_dir: &Path,
) -> Result<(CookedMeshManifest, ImportSessionReport), BundleError> {
    let cooked_dir = output_dir.join(COOKED_MESH_DIR_NAME);
    clean_cooked_files(
        &cooked_dir,
        COOKED_MESH_EXTENSION,
        COOKED_MESH_MANIFEST_FILENAME,
    )?;
    cook_project_meshes(project_root, cache_dir, &cooked_dir).map_err(map_cache_error)
}

fn clean_cooked_files(
    cooked_dir: &Path,
    extension: &str,
    manifest_filename: &str,
) -> Result<(), BundleError> {
    if !cooked_dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(cooked_dir).map_err(|error| BundleError::Io {
        path: cooked_dir.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| BundleError::Io {
            path: cooked_dir.to_path_buf(),
            message: error.to_string(),
        })?;
        let path = entry.path();
        let matches_manifest = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == manifest_filename);
        let matches_extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension));
        if matches_manifest || matches_extension {
            fs::remove_file(&path).map_err(|error| BundleError::Io {
                path,
                message: error.to_string(),
            })?;
        }
    }
    Ok(())
}

pub fn stage_project_cooked_audio(
    project_root: &Path,
    output_dir: &Path,
) -> Result<(CookedAudioManifest, ImportSessionReport), BundleError> {
    let cache_dir = build_import_cache_dir(project_root, "audio");
    stage_project_cooked_audio_with_cache(project_root, &cache_dir, output_dir)
}

pub fn stage_project_cooked_audio_with_cache(
    project_root: &Path,
    cache_dir: &Path,
    output_dir: &Path,
) -> Result<(CookedAudioManifest, ImportSessionReport), BundleError> {
    let cooked_dir = output_dir.join(COOKED_DIR_NAME);
    cook_project_audio(project_root, cache_dir, &cooked_dir).map_err(map_cache_error)
}

pub fn stage_project_cooked_videos(
    project_root: &Path,
    output_dir: &Path,
) -> Result<(CookedVideoManifest, ImportSessionReport), BundleError> {
    let cache_dir = build_import_cache_dir(project_root, "video");
    stage_project_cooked_videos_with_cache(project_root, &cache_dir, output_dir)
}

pub fn stage_project_cooked_videos_with_cache(
    project_root: &Path,
    cache_dir: &Path,
    output_dir: &Path,
) -> Result<(CookedVideoManifest, ImportSessionReport), BundleError> {
    let cooked_dir = output_dir.join(COOKED_VIDEO_DIR_NAME);
    cook_project_videos(project_root, cache_dir, &cooked_dir).map_err(map_cache_error)
}

/// Cook every staged scene, file its payload in the content-addressed cache
/// under the canonical digest of the whole payload, and stage the payload
/// bytes plus a manifest in the bundle's cooked directory.
pub fn stage_project_cooked_scenes(
    project_root: &Path,
    scenes: &[PathBuf],
    output_dir: &Path,
) -> Result<CookedSceneManifest, BundleError> {
    let cache_dir = build_import_cache_dir(project_root, "scene");
    stage_project_cooked_scenes_with_cache(project_root, &cache_dir, scenes, output_dir)
}

/// Cooks the bundle's scenes into the staged bundle's `Cooked/` directory.
/// Scenes inside a Unity project resolve GUIDs through that project's meta
/// index; standalone fixture scenes cook without one. The web player boots
/// from these payloads only, so every bundle stages them.
pub fn stage_bundle_cooked_scenes(
    scenes: &[PathBuf],
    output_dir: &Path,
) -> Result<CookedSceneManifest, BundleError> {
    let cooked_dir = output_dir.join(COOKED_DIR_NAME);
    clean_cooked_files(
        &cooked_dir,
        COOKED_SCENE_EXTENSION,
        COOKED_SCENE_MANIFEST_FILENAME,
    )?;
    if scenes.is_empty() {
        return Ok(CookedSceneManifest::default());
    }
    let project_root = scenes
        .first()
        .and_then(|scene_path| {
            scene_path
                .ancestors()
                .find(|dir| dir.join("Assets").is_dir())
        })
        .map(Path::to_path_buf);
    let cache_dir = project_root
        .as_ref()
        .map(|root| build_import_cache_dir(root, "scene"))
        .unwrap_or_else(|| std::env::temp_dir().join("unitas-build-cooked-scene-cache"));
    let index = match &project_root {
        Some(root) => GuidIndex::build(root).map_err(map_meta_error)?,
        None => GuidIndex::default(),
    };
    let mut cache = CookedSceneCache::open(&cache_dir);
    let mut manifest = CookedSceneManifest::default();
    for scene_path in scenes {
        // Without a project root the scene's own directory is the relative
        // base, so the manifest key is the bare file name - the same shape
        // the bundle manifest's source_path fallback produces.
        let base = project_root
            .as_deref()
            .unwrap_or_else(|| scene_path.parent().unwrap_or(scene_path));
        let entry = stage_cooked_scene(&index, &mut cache, &cooked_dir, base, scene_path)?;
        manifest.entries.push(entry);
    }
    cache.save().map_err(map_scene_cache_error)?;
    manifest.save_to_dir(&cooked_dir)?;
    Ok(manifest)
}

pub fn stage_project_cooked_scenes_with_cache(
    project_root: &Path,
    cache_dir: &Path,
    scenes: &[PathBuf],
    output_dir: &Path,
) -> Result<CookedSceneManifest, BundleError> {
    let cooked_dir = output_dir.join(COOKED_DIR_NAME);
    clean_cooked_files(
        &cooked_dir,
        COOKED_SCENE_EXTENSION,
        COOKED_SCENE_MANIFEST_FILENAME,
    )?;
    if scenes.is_empty() {
        return Ok(CookedSceneManifest::default());
    }
    let index = GuidIndex::build(project_root).map_err(map_meta_error)?;
    let mut cache = CookedSceneCache::open(cache_dir);
    let mut manifest = CookedSceneManifest::default();
    for scene_path in scenes {
        let entry = stage_cooked_scene(&index, &mut cache, &cooked_dir, project_root, scene_path)?;
        manifest.entries.push(entry);
    }
    cache.save().map_err(map_scene_cache_error)?;
    manifest.save_to_dir(&cooked_dir)?;
    Ok(manifest)
}

fn stage_cooked_scene(
    index: &GuidIndex,
    cache: &mut CookedSceneCache,
    cooked_dir: &Path,
    project_root: &Path,
    scene_path: &Path,
) -> Result<CookedSceneEntry, BundleError> {
    let scene =
        cook_scene_file(scene_path, Some(index)).map_err(|error| BundleError::SceneAssembly {
            path: scene_path.to_path_buf(),
            message: error.to_string(),
        })?;
    let digest = scene_digest(&scene);
    // The cache owns the payload: the bundle carries the very bytes the
    // cache files under the canonical digest.
    let cached_path = cache.store(&scene).map_err(map_scene_cache_error)?;
    let payload = fs::read(&cached_path).map_err(|error| BundleError::Io {
        path: cached_path.clone(),
        message: error.to_string(),
    })?;
    let payload_name = format!("scene-{digest:016x}.{COOKED_SCENE_EXTENSION}");
    let staged_path = cooked_dir.join(&payload_name);
    fs::create_dir_all(cooked_dir).map_err(|error| BundleError::Io {
        path: cooked_dir.to_path_buf(),
        message: error.to_string(),
    })?;
    fs::write(&staged_path, &payload).map_err(|error| BundleError::Io {
        path: staged_path,
        message: error.to_string(),
    })?;
    Ok(CookedSceneEntry {
        scene_path: relative_scene_path(project_root, scene_path),
        scene_name: scene.scene_name.clone(),
        digest,
        payload_path: payload_name,
        payload_bytes: payload.len() as u64,
    })
}

/// Cooks raw Unity scene bytes through the production cooker into the
/// payload bytes the runtime loads, filed under the payload's canonical
/// digest. The cooker needs a file to read, so the bytes are written to a
/// scratch scene file first.
pub fn cook_scene_bytes(
    bytes: &[u8],
    index: &GuidIndex,
    scene_name: &str,
) -> Result<(u64, Vec<u8>), BundleError> {
    let scratch_dir = std::env::temp_dir().join(format!(
        "unitas_cook_scene_bytes_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(&scratch_dir).map_err(|error| BundleError::Io {
        path: scratch_dir.clone(),
        message: error.to_string(),
    })?;
    let scratch_path = scratch_dir.join(format!("{scene_name}.unity"));
    fs::write(&scratch_path, bytes).map_err(|error| BundleError::Io {
        path: scratch_path.clone(),
        message: error.to_string(),
    })?;
    let mut scene = cook_scene_file(&scratch_path, Some(index)).map_err(|error| {
        BundleError::SceneAssembly {
            path: scratch_path.clone(),
            message: error.to_string(),
        }
    })?;
    let digest = scene_digest(&scene);
    scene.digest = digest;
    let payload = scene.encode().map_err(|error| BundleError::SceneAssembly {
        path: scratch_path.clone(),
        message: error.to_string(),
    })?;
    let _ = fs::remove_dir_all(&scratch_dir);
    Ok((digest, payload))
}

fn relative_scene_path(project_root: &Path, scene_path: &Path) -> String {
    scene_path
        .strip_prefix(project_root)
        .unwrap_or(scene_path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// One staged cooked scene payload: the canonical digest it is filed under,
/// the payload file name inside the cooked directory, and the project
/// relative scene it was cooked from.
#[derive(Debug, Clone, PartialEq)]
pub struct CookedSceneEntry {
    pub scene_path: String,
    pub scene_name: String,
    pub digest: u64,
    pub payload_path: String,
    pub payload_bytes: u64,
}

/// The staged cooked scene payloads of one build, each filed under the
/// canonical digest of its whole payload.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CookedSceneManifest {
    pub entries: Vec<CookedSceneEntry>,
}

impl CookedSceneManifest {
    pub fn get_by_scene_path(&self, scene_path: &str) -> Option<&CookedSceneEntry> {
        self.entries
            .iter()
            .find(|entry| entry.scene_path == scene_path)
    }

    pub fn get_by_digest(&self, digest: u64) -> Option<&CookedSceneEntry> {
        self.entries.iter().find(|entry| entry.digest == digest)
    }

    pub fn load_from_dir(cooked_dir: &Path) -> Option<Self> {
        let text = fs::read_to_string(cooked_dir.join(COOKED_SCENE_MANIFEST_FILENAME)).ok()?;
        Self::decode(&text)
    }

    pub fn save_to_dir(&self, cooked_dir: &Path) -> Result<PathBuf, BundleError> {
        fs::create_dir_all(cooked_dir).map_err(|error| BundleError::Io {
            path: cooked_dir.to_path_buf(),
            message: error.to_string(),
        })?;
        let path = cooked_dir.join(COOKED_SCENE_MANIFEST_FILENAME);
        fs::write(&path, self.encode()?).map_err(|error| BundleError::Io {
            path: path.clone(),
            message: error.to_string(),
        })?;
        Ok(path)
    }

    pub fn encode(&self) -> Result<String, BundleError> {
        let entries: Vec<serde_json::Value> = self.entries.iter().map(encode_scene_entry).collect();
        let manifest = serde_json::json!({
            "format": COOKED_SCENE_MANIFEST_FORMAT,
            "formatVersion": COOKED_SCENE_MANIFEST_FORMAT_VERSION,
            "entries": entries,
        });
        serde_json::to_string_pretty(&manifest).map_err(|error| BundleError::Io {
            path: PathBuf::from(COOKED_SCENE_MANIFEST_FILENAME),
            message: error.to_string(),
        })
    }

    pub fn decode(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        if value.get("format").and_then(serde_json::Value::as_str)
            != Some(COOKED_SCENE_MANIFEST_FORMAT)
        {
            return None;
        }
        if value
            .get("formatVersion")
            .and_then(serde_json::Value::as_u64)
            != Some(u64::from(COOKED_SCENE_MANIFEST_FORMAT_VERSION))
        {
            return None;
        }
        let entries = value
            .get("entries")
            .and_then(serde_json::Value::as_array)?
            .iter()
            .map(decode_scene_entry)
            .collect::<Option<Vec<_>>>()?;
        Some(CookedSceneManifest { entries })
    }
}

fn encode_scene_entry(entry: &CookedSceneEntry) -> serde_json::Value {
    serde_json::json!({
        "scenePath": entry.scene_path,
        "sceneName": entry.scene_name,
        "digest": format!("{:016x}", entry.digest),
        "payloadPath": entry.payload_path,
        "payloadBytes": entry.payload_bytes,
    })
}

fn decode_scene_entry(value: &serde_json::Value) -> Option<CookedSceneEntry> {
    let digest = u64::from_str_radix(value.get("digest")?.as_str()?, 16).ok()?;
    Some(CookedSceneEntry {
        scene_path: value.get("scenePath")?.as_str()?.to_string(),
        scene_name: value.get("sceneName")?.as_str()?.to_string(),
        digest,
        payload_path: value.get("payloadPath")?.as_str()?.to_string(),
        payload_bytes: value.get("payloadBytes")?.as_u64()?,
    })
}

fn map_meta_error(error: MetaError) -> BundleError {
    let path = match &error {
        MetaError::Read { path, .. }
        | MetaError::MissingGuid { path }
        | MetaError::InvalidGuid { path, .. }
        | MetaError::DuplicateGuid { path, .. } => path.clone(),
    };
    BundleError::Io {
        path,
        message: error.to_string(),
    }
}

fn map_scene_cache_error(error: CookedSceneCacheError) -> BundleError {
    BundleError::Io {
        path: error.path,
        message: error.message,
    }
}

fn map_cache_error(error: ImportCacheError) -> BundleError {
    BundleError::Io {
        path: error.path,
        message: error.message,
    }
}

/// A Unity source scene: the desktop and web packages load the cooked
/// payload, so the raw `.unity` file never ships.
fn is_unity_scene_source_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("unity"))
}

fn copy_non_texture_directory(source: &Path, destination: &Path) -> Result<(), BundleError> {
    let entries = fs::read_dir(source).map_err(|error| BundleError::Io {
        path: source.to_path_buf(),
        message: error.to_string(),
    })?;
    fs::create_dir_all(destination).map_err(|error| BundleError::Io {
        path: destination.to_path_buf(),
        message: error.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| BundleError::Io {
            path: source.to_path_buf(),
            message: error.to_string(),
        })?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_non_texture_directory(&path, &target)?;
        } else if is_texture_source_path(&path)
            || is_audio_source_path(&path)
            || is_mesh_source_path(&path)
            || is_video_source_path(&path)
            || is_unity_scene_source_path(&path)
        {
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        } else {
            fs::copy(&path, &target).map_err(|error| BundleError::Io {
                path: path.clone(),
                message: error.to_string(),
            })?;
        }
    }
    Ok(())
}
