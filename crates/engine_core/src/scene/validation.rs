//! CPU-only compilation of source documents into an immutable scene plan.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
};

use super::{
    document::{SCENE_SCHEMA_VERSION, SceneDocument, SpawnDocument},
    identity::{AssetId, StableId},
    manifest::{AssetManifest, MANIFEST_SCHEMA_VERSION},
};
use crate::spatial::{GlobalTransform, LocalTransform, TransformError};

pub const MAX_ENTITIES: usize = 10_000;
pub const MAX_ASSETS: usize = 4_096;
pub const MAX_NAME_BYTES: usize = 256;
pub const MAX_PATH_BYTES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    SceneVersion(u32),
    ManifestVersion(u32),
    TooManyEntities(usize),
    TooManyAssets(usize),
    InvalidName(Option<StableId>),
    DuplicateEntity(StableId),
    DuplicateAsset(AssetId),
    MissingParent {
        child: StableId,
        parent: StableId,
    },
    MissingAsset {
        object: StableId,
        asset: AssetId,
    },
    HierarchyCycle(StableId),
    LocalTransform {
        object: StableId,
        cause: TransformError,
    },
    GlobalTransform {
        object: StableId,
        cause: TransformError,
    },
    InvalidAssetPath(AssetId),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Scene validation failed: {self:?}")
    }
}
impl Error for ValidationError {}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedEntity {
    pub id: StableId,
    pub name: String,
    pub parent: Option<StableId>,
    pub local: LocalTransform,
    pub global: GlobalTransform,
    pub model: Option<AssetId>,
    pub spawn: Option<SpawnDocument>,
}

/// The private storage prevents callers from invalidating the compiled graph.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedScenePlan {
    scene_id: StableId,
    name: String,
    entities: Vec<PlannedEntity>,
    assets: BTreeMap<AssetId, String>,
}

impl ValidatedScenePlan {
    pub fn scene_id(&self) -> StableId {
        self.scene_id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Parents always precede children; ready nodes are selected by stable ID.
    pub fn entities(&self) -> &[PlannedEntity] {
        &self.entities
    }
    pub fn assets(&self) -> &BTreeMap<AssetId, String> {
        &self.assets
    }
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= MAX_NAME_BYTES && !name.chars().any(char::is_control)
}

/// Conservative lexical subset shared by Windows and Unix. No filesystem access.
pub fn is_portable_model_path(path: &str) -> bool {
    if path.len() > MAX_PATH_BYTES || !path.ends_with(".glb") {
        return false;
    }
    path.split('/').all(|segment| {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.ends_with(' ')
            || segment.ends_with('.')
            || segment.chars().any(|c| {
                c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
        {
            return false;
        }
        let stem = segment
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(*prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    })
}

/// Resolve an existing regular file under an explicit project root.
/// This checks containment, not GLB contents or concurrent filesystem changes.
pub fn resolve_model_path(root: &Path, path: &str) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    if !is_portable_model_path(path) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "invalid portable model path",
        ));
    }
    let root = fs::canonicalize(root)?;
    if !root.is_dir() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "project root is not a directory",
        ));
    }
    let file = fs::canonicalize(root.join(path))?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "model is not a regular file inside project root",
        ));
    }
    Ok(file)
}

/// Compile without mutating ECS or touching the filesystem. First error wins.
pub fn compile_scene(
    scene: &SceneDocument,
    manifest: &AssetManifest,
) -> Result<ValidatedScenePlan, ValidationError> {
    use ValidationError as E;
    if scene.schema_version != SCENE_SCHEMA_VERSION {
        return Err(E::SceneVersion(scene.schema_version));
    }
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(E::ManifestVersion(manifest.schema_version));
    }
    if scene.entities.len() > MAX_ENTITIES {
        return Err(E::TooManyEntities(scene.entities.len()));
    }
    if manifest.assets.len() > MAX_ASSETS {
        return Err(E::TooManyAssets(manifest.assets.len()));
    }
    if !valid_name(&scene.name) {
        return Err(E::InvalidName(None));
    }

    let mut assets = BTreeMap::new();
    for asset in &manifest.assets {
        if assets.insert(asset.id, asset.path.as_str()).is_some() {
            return Err(E::DuplicateAsset(asset.id));
        }
    }
    for (&id, &path) in &assets {
        if !is_portable_model_path(path) {
            return Err(E::InvalidAssetPath(id));
        }
    }
    let mut objects = BTreeMap::new();
    for object in &scene.entities {
        if objects.insert(object.id, object).is_some() {
            return Err(E::DuplicateEntity(object.id));
        }
    }
    let mut children = BTreeMap::<StableId, Vec<StableId>>::new();
    let mut ready = BTreeSet::new();
    let mut locals = BTreeMap::new();
    for (&id, object) in &objects {
        if !valid_name(&object.name) {
            return Err(E::InvalidName(Some(id)));
        }
        if let Some(parent) = object.parent {
            if !objects.contains_key(&parent) {
                return Err(E::MissingParent { child: id, parent });
            }
            children.entry(parent).or_default().push(id);
        } else {
            ready.insert(id);
        }
        if let Some(asset) = object.model
            && !assets.contains_key(&asset)
        {
            return Err(E::MissingAsset { object: id, asset });
        }
        locals.insert(
            id,
            object
                .transform
                .to_local()
                .map_err(|cause| E::LocalTransform { object: id, cause })?,
        );
    }
    let mut globals = BTreeMap::<StableId, GlobalTransform>::new();
    let mut entities = Vec::with_capacity(objects.len());
    while let Some(id) = ready.pop_first() {
        let object = objects[&id];
        let local = locals[&id];
        let global = match object.parent {
            Some(parent) => globals[&parent]
                .compose(local)
                .map_err(|cause| E::GlobalTransform { object: id, cause })?,
            None => GlobalTransform::from_root(local),
        };
        globals.insert(id, global);
        entities.push(PlannedEntity {
            id,
            name: object.name.clone(),
            parent: object.parent,
            local,
            global,
            model: object.model,
            spawn: object.spawn,
        });
        if let Some(nodes) = children.get(&id) {
            ready.extend(nodes.iter().copied());
        }
    }
    if let Some(id) = objects.keys().find(|id| !globals.contains_key(*id)) {
        // Follow the blocked parent chain until a real cycle member repeats.
        let mut visited = BTreeSet::new();
        let mut current = *id;
        while visited.insert(current) {
            // Every blocked node has a blocked parent: roots were processed.
            if let Some(parent) = objects[&current].parent {
                current = parent;
            } else {
                break;
            }
        }
        return Err(E::HierarchyCycle(current));
    }
    Ok(ValidatedScenePlan {
        scene_id: scene.scene_id,
        name: scene.name.clone(),
        entities,
        assets: assets
            .into_iter()
            .map(|(id, path)| (id, path.to_owned()))
            .collect(),
    })
}
