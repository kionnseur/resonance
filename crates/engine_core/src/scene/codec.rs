//! Bounded JSON I/O and single-file publication for a trusted authoring directory.
use std::{
    error::Error,
    fmt, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use super::{
    document::{EntityDocument, SCENE_SCHEMA_VERSION, SceneDocument, TransformDocument},
    identity::StableId,
    manifest::{AssetDocument, AssetManifest, MANIFEST_SCHEMA_VERSION},
    validation::{ValidatedScenePlan, ValidationError, compile_scene},
};

pub const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub enum CodecError {
    TooLarge,
    ExpectedObject,
    UnsupportedVersion(u32),
    Json(serde_json::Error),
    Validation(ValidationError),
    Io(io::Error),
    File {
        path: PathBuf,
        cause: Box<CodecError>,
    },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, "Document exceeds {MAX_DOCUMENT_BYTES} bytes"),
            Self::ExpectedObject => f.write_str("Expected a JSON object at the document root"),
            Self::UnsupportedVersion(v) => write!(f, "Unsupported schema version {v}"),
            Self::Json(e) => write!(f, "JSON: {e}"),
            Self::Validation(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::File { path, cause } => write!(f, "{}: {cause}", path.display()),
        }
    }
}
impl Error for CodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(e) => Some(e),
            Self::Validation(e) => Some(e),
            Self::Io(e) => Some(e),
            Self::File { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}
impl From<serde_json::Error> for CodecError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
impl From<ValidationError> for CodecError {
    fn from(e: ValidationError) -> Self {
        Self::Validation(e)
    }
}
impl From<io::Error> for CodecError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Deserialize)]
struct Version {
    schema_version: u32,
}

// Synthetic predecessor for testing explicit migrations, not a released format.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneV0 {
    schema_version: u32,
    scene_id: StableId,
    title: String,
    entities: Vec<EntityDocument>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestV0 {
    schema_version: u32,
    entries: Vec<AssetDocument>,
}

fn bounded(bytes: &[u8]) -> Result<(), CodecError> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(CodecError::TooLarge);
    }
    Ok(())
}

fn version(bytes: &[u8]) -> Result<u32, CodecError> {
    bounded(bytes)?;
    if bytes
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        != Some(b'{')
    {
        return Err(CodecError::ExpectedObject);
    }
    // Probe only; decode the original bytes again, never a lossy Value map.
    Ok(serde_json::from_slice::<Version>(bytes)?.schema_version)
}

/// Decode or migrate source data. Semantic validation requires the paired manifest.
pub fn decode_scene(bytes: &[u8]) -> Result<SceneDocument, CodecError> {
    match version(bytes)? {
        SCENE_SCHEMA_VERSION => Ok(serde_json::from_slice(bytes)?),
        0 => {
            let old: SceneV0 = serde_json::from_slice(bytes)?;
            debug_assert_eq!(old.schema_version, 0);
            Ok(SceneDocument {
                schema_version: SCENE_SCHEMA_VERSION,
                scene_id: old.scene_id,
                name: old.title,
                entities: old.entities,
            })
        }
        v => Err(CodecError::UnsupportedVersion(v)),
    }
}

pub fn decode_manifest(bytes: &[u8]) -> Result<AssetManifest, CodecError> {
    match version(bytes)? {
        MANIFEST_SCHEMA_VERSION => Ok(serde_json::from_slice(bytes)?),
        0 => {
            let old: ManifestV0 = serde_json::from_slice(bytes)?;
            debug_assert_eq!(old.schema_version, 0);
            Ok(AssetManifest {
                schema_version: MANIFEST_SCHEMA_VERSION,
                assets: old.entries,
            })
        }
        v => Err(CodecError::UnsupportedVersion(v)),
    }
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, CodecError> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected regular document file",
        )
        .into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_DOCUMENT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    bounded(&bytes)?;
    Ok(bytes)
}

fn at_path<T>(path: &Path, result: Result<T, CodecError>) -> Result<T, CodecError> {
    result.map_err(|cause| CodecError::File {
        path: path.to_owned(),
        cause: Box::new(cause),
    })
}

pub fn read_scene(path: &Path) -> Result<SceneDocument, CodecError> {
    at_path(
        path,
        read_bounded(path).and_then(|bytes| decode_scene(&bytes)),
    )
}
pub fn read_manifest(path: &Path) -> Result<AssetManifest, CodecError> {
    at_path(
        path,
        read_bounded(path).and_then(|bytes| decode_manifest(&bytes)),
    )
}

/// Read both documents and validate their relationship before returning any plan.
pub fn load_scene(
    scene_path: &Path,
    manifest_path: &Path,
) -> Result<(SceneDocument, AssetManifest, ValidatedScenePlan), CodecError> {
    let scene = read_scene(scene_path)?;
    let manifest = read_manifest(manifest_path)?;
    let plan = compile_scene(&scene, &manifest).map_err(|error| {
        let path = match &error {
            ValidationError::ManifestVersion(_)
            | ValidationError::TooManyAssets(_)
            | ValidationError::DuplicateAsset(_)
            | ValidationError::InvalidAssetPath(_) => manifest_path,
            _ => scene_path,
        };
        CodecError::File {
            path: path.to_owned(),
            cause: Box::new(error.into()),
        }
    })?;
    Ok((scene, manifest, plan))
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, CodecError> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    bounded(&bytes)?;
    Ok(bytes)
}

fn normalize_zero(transform: &mut TransformDocument) {
    fn normalize(values: &mut [f32]) {
        for value in values {
            if *value == 0.0 {
                *value = 0.0;
            }
        }
    }
    match transform {
        TransformDocument::Trs {
            translation,
            rotation,
            scale,
        } => {
            normalize(translation);
            normalize(rotation);
            normalize(scale);
        }
        TransformDocument::Affine { columns } => normalize(columns),
    }
}

/// Validate the pair before writing; retain authored TRS/affine representation.
pub fn encode_scene(
    scene: &SceneDocument,
    manifest: &AssetManifest,
) -> Result<Vec<u8>, CodecError> {
    compile_scene(scene, manifest)?;
    let mut canonical = scene.clone();
    canonical.entities.sort_by_key(|object| object.id);
    for object in &mut canonical.entities {
        normalize_zero(&mut object.transform);
    }
    encode(&canonical)
}

pub fn encode_manifest(manifest: &AssetManifest) -> Result<Vec<u8>, CodecError> {
    // Reuse the same manifest checks as scene compilation without requiring objects.
    let empty = SceneDocument {
        schema_version: SCENE_SCHEMA_VERSION,
        scene_id: StableId::from_bits(1).expect("nonzero constant"),
        name: "Manifest validation".into(),
        entities: Vec::new(),
    };
    compile_scene(&empty, manifest)?;
    let mut canonical = manifest.clone();
    canonical.assets.sort_by_key(|asset| asset.id);
    encode(&canonical)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveMode {
    CreateNew,
    ReplaceExisting,
}

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn temporary(parent: &Path, bytes: &[u8]) -> io::Result<Temporary> {
    for _ in 0..128 {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".resonance-{}-{sequence}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let guard = Temporary(path);
                let result = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file); // Windows must be able to rename or remove the file.
                result?;
                return Ok(guard);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "temporary name exhaustion",
    ))
}

fn require_regular(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected regular file",
        ));
    }
    Ok(())
}

/// Publish one file in a trusted, single-writer directory. `.bak` holds the
/// previous bytes on successful replacement. No multi-file or power-loss guarantee.
fn publish(path: &Path, bytes: &[u8], mode: SaveMode) -> Result<(), CodecError> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let candidate = temporary(parent, bytes)?;
    match mode {
        SaveMode::CreateNew => {
            // A hard link publishes a complete file without replacing an existing target.
            fs::hard_link(&candidate.0, path)?;
        }
        SaveMode::ReplaceExisting => {
            require_regular(path)?;
            let mut backup_name = name.to_os_string();
            backup_name.push(".bak");
            let backup = parent.join(backup_name);
            match fs::symlink_metadata(&backup) {
                Ok(metadata) if !metadata.file_type().is_file() => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "backup is not a regular file",
                    )
                    .into());
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let previous = read_bounded(path)?;
            let backup_candidate = temporary(parent, &previous)?;
            fs::rename(&backup_candidate.0, &backup)?;
            // The old target is never removed before publishing the replacement.
            fs::rename(&candidate.0, path)?;
        }
    }
    Ok(())
}

pub fn save_scene(
    path: &Path,
    scene: &SceneDocument,
    manifest: &AssetManifest,
    mode: SaveMode,
) -> Result<(), CodecError> {
    at_path(
        path,
        encode_scene(scene, manifest).and_then(|bytes| publish(path, &bytes, mode)),
    )
}
pub fn save_manifest(
    path: &Path,
    manifest: &AssetManifest,
    mode: SaveMode,
) -> Result<(), CodecError> {
    at_path(
        path,
        encode_manifest(manifest).and_then(|bytes| publish(path, &bytes, mode)),
    )
}
