use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use super::{
    codec::*,
    document::{EntityDocument, SceneDocument, TransformDocument},
    identity::{AssetId, StableId},
    manifest::{AssetDocument, AssetKind, AssetManifest},
    validation::compile_scene,
};

fn fixture() -> (SceneDocument, AssetManifest) {
    let id = |n| StableId::from_bits(n).unwrap();
    let asset = AssetId::from_bits(5).unwrap();
    let object = |n, parent| EntityDocument {
        id: id(n),
        name: format!("Object {n}"),
        parent,
        transform: TransformDocument::IDENTITY,
        model: Some(asset),
        spawn: None,
    };
    (
        SceneDocument {
            schema_version: 1,
            scene_id: id(1),
            name: "Room".into(),
            entities: vec![object(3, Some(id(2))), object(2, None)],
        },
        AssetManifest {
            schema_version: 1,
            assets: vec![
                AssetDocument {
                    id: asset,
                    kind: AssetKind::Model,
                    path: "assets/room.glb".into(),
                },
                AssetDocument {
                    id: AssetId::from_bits(4).unwrap(),
                    kind: AssetKind::Model,
                    path: "assets/other.glb".into(),
                },
            ],
        },
    )
}

static SEQUENCE: AtomicU64 = AtomicU64::new(0);
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "resonance-codec-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary directory: {e}"),
            }
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn deterministic_encoding_and_semantic_round_trip() {
    let (mut scene, mut manifest) = fixture();
    let plan = compile_scene(&scene, &manifest).unwrap();
    let bytes = encode_scene(&scene, &manifest).unwrap();
    let assets = encode_manifest(&manifest).unwrap();
    scene.entities.reverse();
    manifest.assets.reverse();
    assert_eq!(encode_scene(&scene, &manifest).unwrap(), bytes);
    assert_eq!(encode_manifest(&manifest).unwrap(), assets);
    let decoded = decode_scene(&bytes).unwrap();
    let decoded_assets = decode_manifest(&assets).unwrap();
    assert_eq!(compile_scene(&decoded, &decoded_assets).unwrap(), plan);
    assert_eq!(encode_scene(&decoded, &decoded_assets).unwrap(), bytes);
    assert_eq!(encode_manifest(&decoded_assets).unwrap(), assets);
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert!(!bytes.contains(&b'\r'));
}

#[test]
fn affine_and_signed_zero_canonicalization() {
    let (mut scene, manifest) = fixture();
    let mut matrix = glam::Mat4::IDENTITY.to_cols_array();
    matrix[4] = 0.375;
    matrix[12] = -0.0;
    scene.entities[0].transform = TransformDocument::Affine { columns: matrix };
    let bytes = encode_scene(&scene, &manifest).unwrap();
    assert!(!std::str::from_utf8(&bytes).unwrap().contains("-0.0"));
    let result = decode_scene(&bytes).unwrap();
    assert_eq!(
        compile_scene(&result, &manifest).unwrap(),
        compile_scene(&scene, &manifest).unwrap()
    );
    assert!(matches!(
        result.entities[1].transform,
        TransformDocument::Affine { .. }
    ));
}

#[test]
fn invalid_data_cannot_be_encoded() {
    let (mut scene, mut manifest) = fixture();
    scene.entities[0].transform = TransformDocument::Trs {
        translation: [f32::NAN, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
    };
    assert!(matches!(
        encode_scene(&scene, &manifest),
        Err(CodecError::Validation(_))
    ));
    manifest.assets[0].path = "../room.glb".into();
    assert!(matches!(
        encode_manifest(&manifest),
        Err(CodecError::Validation(_))
    ));
}

#[test]
fn version_probe_rejects_future_and_duplicate_version() {
    assert!(matches!(
        decode_scene(br#"{"schema_version":99,"future":true}"#),
        Err(CodecError::UnsupportedVersion(99))
    ));
    assert!(matches!(
        decode_scene(br#"{"schema_version":99,"schema_version":1}"#),
        Err(CodecError::Json(_))
    ));
    assert!(matches!(
        decode_manifest(br#"{"schema_version":99}"#),
        Err(CodecError::UnsupportedVersion(99))
    ));
    assert!(decode_scene(br#"{}"#).is_err());
    assert!(matches!(
        decode_scene(b"[1]"),
        Err(CodecError::ExpectedObject)
    ));
}

#[test]
fn strict_schema_survives_version_probe() {
    let (scene, manifest) = fixture();
    let json = String::from_utf8(encode_scene(&scene, &manifest).unwrap()).unwrap();
    for malformed in [
        json.replace("\"kind\": \"trs\"", "\"kind\": \"trs\", \"kind\": \"trs\""),
        json.replace("\"name\": \"Room\"", "\"name\": \"Room\", \"unknown\": 1"),
        format!("{json} true"),
    ] {
        assert!(matches!(
            decode_scene(malformed.as_bytes()),
            Err(CodecError::Json(_))
        ));
    }
}

#[test]
fn synthetic_v0_migrates_without_changing_identity() {
    let (scene, manifest) = fixture();
    let old_scene = serde_json::to_string(&scene)
        .unwrap()
        .replace("\"schema_version\":1", "\"schema_version\":0")
        .replacen("\"name\":", "\"title\":", 1);
    let old_manifest = serde_json::to_string(&manifest)
        .unwrap()
        .replace("\"schema_version\":1", "\"schema_version\":0")
        .replace("\"assets\":", "\"entries\":");
    let migrated = decode_scene(old_scene.as_bytes()).unwrap();
    let migrated_assets = decode_manifest(old_manifest.as_bytes()).unwrap();
    assert_eq!(migrated, scene);
    assert_eq!(migrated_assets, manifest);
    assert_eq!(
        compile_scene(&migrated, &migrated_assets).unwrap(),
        compile_scene(&scene, &manifest).unwrap()
    );
    assert!(decode_scene(old_scene.replace("\"title\":", "\"unknown\":").as_bytes()).is_err());
}

#[test]
fn input_size_is_bounded_in_memory_and_on_disk() {
    let bytes = vec![b' '; MAX_DOCUMENT_BYTES + 1];
    assert!(matches!(decode_scene(&bytes), Err(CodecError::TooLarge)));
    let dir = TestDir::new();
    let path = dir.0.join("large.json");
    fs::File::create(&path)
        .unwrap()
        .set_len(bytes.len() as u64)
        .unwrap();
    assert!(
        matches!(read_scene(&path), Err(CodecError::File { cause, .. }) if matches!(*cause, CodecError::TooLarge))
    );
}

#[test]
fn create_replace_and_backup_previous_bytes() {
    let dir = TestDir::new();
    let path = dir.0.join("room.json");
    let (mut scene, manifest) = fixture();
    save_scene(&path, &scene, &manifest, SaveMode::CreateNew).unwrap();
    let old = fs::read(&path).unwrap();
    scene.name = "Updated room".into();
    assert!(save_scene(&path, &scene, &manifest, SaveMode::CreateNew).is_err());
    assert_eq!(fs::read(&path).unwrap(), old);
    save_scene(&path, &scene, &manifest, SaveMode::ReplaceExisting).unwrap();
    assert_eq!(read_scene(&path).unwrap().name, scene.name);
    assert_eq!(fs::read(dir.0.join("room.json.bak")).unwrap(), old);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn rejected_save_preserves_existing_file_and_cleans_temp() {
    let dir = TestDir::new();
    let path = dir.0.join("room.json");
    let (mut scene, manifest) = fixture();
    save_scene(&path, &scene, &manifest, SaveMode::CreateNew).unwrap();
    let old = fs::read(&path).unwrap();
    scene.entities.push(scene.entities[0].clone());
    assert!(save_scene(&path, &scene, &manifest, SaveMode::ReplaceExisting).is_err());
    scene.entities.pop();
    fs::create_dir(dir.0.join("room.json.bak")).unwrap();
    assert!(save_scene(&path, &scene, &manifest, SaveMode::ReplaceExisting).is_err());
    assert_eq!(fs::read(&path).unwrap(), old);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    assert!(
        save_scene(
            &dir.0.join("missing.json"),
            &scene,
            &manifest,
            SaveMode::ReplaceExisting
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn paired_load_validates_without_rewriting_sources() {
    let dir = TestDir::new();
    let scene_path = dir.0.join("room.json");
    let manifest_path = dir.0.join("assets.json");
    let (scene, mut manifest) = fixture();
    let old_scene = serde_json::to_string(&scene)
        .unwrap()
        .replace("\"schema_version\":1", "\"schema_version\":0")
        .replacen("\"name\":", "\"title\":", 1);
    fs::write(&scene_path, &old_scene).unwrap();
    save_manifest(&manifest_path, &manifest, SaveMode::CreateNew).unwrap();
    let (_, _, plan) = load_scene(&scene_path, &manifest_path).unwrap();
    assert_eq!(plan, compile_scene(&scene, &manifest).unwrap());
    manifest.assets.clear();
    save_manifest(&manifest_path, &manifest, SaveMode::ReplaceExisting).unwrap();
    assert!(
        matches!(load_scene(&scene_path, &manifest_path), Err(CodecError::File { cause, .. }) if matches!(*cause, CodecError::Validation(_)))
    );
    assert_eq!(fs::read_to_string(&scene_path).unwrap(), old_scene);
}

#[cfg(windows)]
#[test]
fn windows_sharing_violation_keeps_target() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TestDir::new();
    let path = dir.0.join("room.json");
    let (mut scene, manifest) = fixture();
    save_scene(&path, &scene, &manifest, SaveMode::CreateNew).unwrap();
    let old = fs::read(&path).unwrap();
    // Deny read and delete sharing so the backup cannot be prepared.
    let guard = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    scene.name = "Updated room".into();
    assert!(save_scene(&path, &scene, &manifest, SaveMode::ReplaceExisting).is_err());
    drop(guard);
    assert_eq!(fs::read(&path).unwrap(), old);
    assert!(!fs::read_dir(&dir.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
}

#[test]
fn validation_diagnostic_points_to_the_owning_document() {
    let dir = TestDir::new();
    let scene_path = dir.0.join("room.json");
    let manifest_path = dir.0.join("assets.json");
    let (mut scene, mut manifest) = fixture();
    fs::write(&scene_path, serde_json::to_vec(&scene).unwrap()).unwrap();
    manifest.assets[0].path = "../outside.glb".into();
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(
        matches!(load_scene(&scene_path, &manifest_path), Err(CodecError::File { path, cause }) if path == manifest_path && matches!(cause.as_ref(), CodecError::Validation(super::validation::ValidationError::InvalidAssetPath(_))))
    );
    manifest.assets[0].path = "assets/room.glb".into();
    fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    scene.entities[0].parent = Some(StableId::from_bits(999).unwrap());
    fs::write(&scene_path, serde_json::to_vec(&scene).unwrap()).unwrap();
    assert!(
        matches!(load_scene(&scene_path, &manifest_path), Err(CodecError::File { path, cause }) if path == scene_path && matches!(cause.as_ref(), CodecError::Validation(super::validation::ValidationError::MissingParent { .. })))
    );
}

#[test]
fn directory_is_not_a_document_file() {
    let dir = TestDir::new();
    assert!(
        matches!(read_scene(&dir.0), Err(CodecError::File { cause, .. }) if matches!(cause.as_ref(), CodecError::Io(error) if error.kind() == std::io::ErrorKind::InvalidInput))
    );
}
