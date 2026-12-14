use super::{
    document::{
        EntityDocument, SCENE_SCHEMA_VERSION, SceneDocument, SpawnDocument, TransformDocument,
    },
    identity::{AssetId, IdentityError, ObjectKey, StableId},
    manifest::{AssetDocument, AssetKind, AssetManifest, MANIFEST_SCHEMA_VERSION},
};
use crate::spatial::TransformError;

const SCENE: &str = "9ed1209c-9bb4-4a63-a614-3f692e450000";
const OBJECT: &str = "9ed1209c-9bb4-4a63-a614-3f692e450001";
const ASSET: &str = "9ed1209c-9bb4-4a63-a614-3f692e450100";
const ROOM: &str = r#"{
    "schema_version": 1,
    "scene_id": "9ed1209c-9bb4-4a63-a614-3f692e450000",
    "name": "Room",
    "entities": [{
        "id": "9ed1209c-9bb4-4a63-a614-3f692e450001",
        "name": "Spawn",
        "parent": null,
        "transform": {"kind":"trs", "translation":[2,0,3],
                      "rotation":[0,0,0,1], "scale":[1,1,1]},
        "model": "9ed1209c-9bb4-4a63-a614-3f692e450100",
        "spawn": {"kind":"player"}
    }]
}"#;

#[test]
fn identity_round_trip_preserves_all_bits() {
    for bits in [1, 0x9ed1209c9bb44a63a6143f692e450001, u128::MAX] {
        let stable = StableId::from_bits(bits).unwrap();
        let asset = AssetId::from_bits(bits).unwrap();
        assert_eq!(stable.to_string().parse::<StableId>().unwrap(), stable);
        assert_eq!(asset.to_string().parse::<AssetId>().unwrap(), asset);
        assert_eq!(stable.bits(), bits);
        assert_eq!(asset.bits(), bits);
    }
    assert_eq!(OBJECT.parse::<StableId>().unwrap().to_string(), OBJECT);
}

#[test]
fn identities_reject_nil() {
    let nil = "00000000-0000-0000-0000-000000000000";
    assert_eq!(nil.parse::<StableId>(), Err(IdentityError::Nil));
    assert_eq!(nil.parse::<AssetId>(), Err(IdentityError::Nil));
    assert_eq!(StableId::from_bits(0), Err(IdentityError::Nil));
    assert_eq!(AssetId::from_bits(0), Err(IdentityError::Nil));
}

#[test]
fn identities_reject_noncanonical_text() {
    for text in [
        "9ED1209C-9BB4-4A63-A614-3F692E450001",
        "9ed1209c9bb44a63a6143f692e450001",
        "9ed1209c_9bb4-4a63-a614-3f692e450001",
        "9ed1209c-9bb4-4a63-a614-3f692e45000g",
        "9ed1209c-9bb4-4a63-a614-3f692e45000é",
        " 9ed1209c-9bb4-4a63-a614-3f692e450001",
    ] {
        assert_eq!(text.parse::<StableId>(), Err(IdentityError::InvalidFormat));
        assert_eq!(text.parse::<AssetId>(), Err(IdentityError::InvalidFormat));
    }
}

#[test]
fn json_identity_is_a_string_not_a_number() {
    let id: StableId = OBJECT.parse().unwrap();
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, format!("\"{OBJECT}\""));
    assert_eq!(serde_json::from_str::<StableId>(&json).unwrap(), id);
    assert!(serde_json::from_str::<StableId>("1").is_err());
    assert!(serde_json::from_str::<AssetId>("null").is_err());
}

#[test]
fn durable_object_key_includes_scene_identity() {
    let object_id = OBJECT.parse().unwrap();
    let first = ObjectKey {
        scene_id: SCENE.parse().unwrap(),
        object_id,
    };
    let second = ObjectKey {
        scene_id: StableId::from_bits(7).unwrap(),
        object_id,
    };
    assert_ne!(first, second);
}

#[test]
fn room_document_parses_and_round_trips() {
    let room: SceneDocument = serde_json::from_str(ROOM).unwrap();
    assert_eq!(room.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(room.scene_id, SCENE.parse::<StableId>().unwrap());
    let entity = &room.entities[0];
    assert_eq!(entity.model, Some(ASSET.parse().unwrap()));
    assert_eq!(entity.spawn, Some(SpawnDocument::Player {}));
    assert_eq!(
        entity
            .transform
            .to_local()
            .unwrap()
            .translation()
            .to_array(),
        [2.0, 0.0, 3.0]
    );
    let encoded = serde_json::to_string(&room).unwrap();
    assert_eq!(
        serde_json::from_str::<SceneDocument>(&encoded).unwrap(),
        room
    );
}

#[test]
fn optional_fields_can_be_omitted() {
    let json = format!(
        r#"{{"id":"{OBJECT}","name":"Root","transform":{{"kind":"trs","translation":[0,0,0],"rotation":[0,0,0,1],"scale":[1,1,1]}}}}"#
    );
    let entity: EntityDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(entity.parent, None);
    assert_eq!(entity.model, None);
    assert_eq!(entity.spawn, None);
    assert_eq!(entity.transform, TransformDocument::IDENTITY);
}

#[test]
fn unknown_fields_and_duplicate_fields_are_rejected() {
    for json in [
        ROOM.replace("\"name\": \"Room\"", "\"name\": \"Room\", \"extra\": 1"),
        ROOM.replace(
            "\"name\": \"Room\"",
            "\"name\": \"Room\", \"name\": \"Other\"",
        ),
        ROOM.replace("\"parent\": null", "\"parent\": null, \"parent\": null"),
        ROOM.replace("\"kind\":\"trs\"", "\"kind\":\"trs\", \"kind\":\"trs\""),
        ROOM.replace("\"scale\":[1,1,1]", "\"scale\":[1,1,1], \"extra\": 1"),
        ROOM.replace("\"kind\":\"player\"", "\"kind\":\"player\", \"extra\": 1"),
    ] {
        assert!(
            serde_json::from_str::<SceneDocument>(&json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn required_fields_and_transform_shapes_are_checked() {
    for json in [
        ROOM.replace("\"schema_version\": 1,", ""),
        ROOM.replace("\"translation\":[2,0,3]", "\"translation\":[2,0]"),
        ROOM.replace("\"translation\":[2,0,3]", "\"translation\":[2,null,3]"),
        ROOM.replace("\"translation\":[2,0,3]", "\"translation\":[2,0,3,4]"),
        ROOM.replace("\"kind\":\"trs\"", "\"kind\":\"unknown\""),
        ROOM.replace("\"kind\":\"player\"", "\"kind\":\"enemy\""),
    ] {
        assert!(
            serde_json::from_str::<SceneDocument>(&json).is_err(),
            "{json}"
        );
    }
}

#[test]
fn raw_schema_retains_version_and_duplicate_objects_for_validation() {
    let mut room: SceneDocument = serde_json::from_str(ROOM).unwrap();
    room.schema_version = 99;
    room.entities.push(room.entities[0].clone());
    let decoded: SceneDocument =
        serde_json::from_str(&serde_json::to_string(&room).unwrap()).unwrap();
    assert_eq!(decoded.schema_version, 99);
    assert_eq!(decoded.entities.len(), 2);
    assert_eq!(decoded.entities[0].id, decoded.entities[1].id);
}

#[test]
fn affine_round_trip_preserves_shear() {
    let columns = [
        1.0, 0.0, 0.0, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 3.0, 4.0, 5.0, 1.0,
    ];
    let transform = TransformDocument::Affine { columns };
    let local = transform.to_local().unwrap();
    assert_eq!(local.matrix().to_cols_array(), columns);
    assert_eq!(TransformDocument::from_local(local), transform);
    let json = serde_json::to_string(&transform).unwrap();
    assert_eq!(
        serde_json::from_str::<TransformDocument>(&json).unwrap(),
        transform
    );
}

#[test]
fn transform_conversion_rejects_nonfinite_and_invalid_rotation() {
    let nonfinite = TransformDocument::Trs {
        translation: [f32::INFINITY, 0.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
    };
    assert_eq!(nonfinite.to_local(), Err(TransformError::NonFinite));
    let rotation = TransformDocument::Trs {
        translation: [0.0; 3],
        rotation: [0.0; 4],
        scale: [1.0; 3],
    };
    assert_eq!(rotation.to_local(), Err(TransformError::InvalidRotation));
}

#[test]
fn transform_conversion_rejects_singular_and_projective_matrices() {
    let singular = TransformDocument::Trs {
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 0.0, 1.0],
    };
    assert_eq!(singular.to_local(), Err(TransformError::NonInvertible));
    let mut columns = glam::Mat4::IDENTITY.to_cols_array();
    columns[3] = 0.5;
    assert_eq!(
        TransformDocument::Affine { columns }.to_local(),
        Err(TransformError::NonAffine)
    );
}

#[test]
fn mirrored_transform_is_valid_on_cpu() {
    let transform = TransformDocument::Trs {
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [-1.0, 2.0, 1.0],
    };
    assert!(transform.to_local().unwrap().matrix().determinant() < 0.0);
}

#[test]
fn manifest_round_trip_and_path_rename_preserve_asset_identity() {
    let id = ASSET.parse().unwrap();
    let mut manifest = AssetManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        assets: vec![AssetDocument {
            id,
            kind: AssetKind::Model,
            path: "assets/models/room.glb".into(),
        }],
    };
    let json = serde_json::to_string(&manifest).unwrap();
    assert_eq!(
        serde_json::from_str::<AssetManifest>(&json).unwrap(),
        manifest
    );
    manifest.assets[0].path = "assets/models/renamed.glb".into();
    assert_eq!(manifest.assets[0].id, id);
}

#[test]
fn manifest_rejects_unknown_kinds_and_fields() {
    let json = format!(
        r#"{{"schema_version":1,"assets":[{{"id":"{ASSET}","kind":"model","path":"assets/room.glb"}}]}}"#
    );
    assert!(serde_json::from_str::<AssetManifest>(&json).is_ok());
    assert!(
        serde_json::from_str::<AssetManifest>(&json.replace("\"model\"", "\"texture\"")).is_err()
    );
    assert!(
        serde_json::from_str::<AssetManifest>(&json.replace("\"path\":", "\"extra\":1,\"path\":"))
            .is_err()
    );
    assert!(
        serde_json::from_str::<AssetManifest>(&json.replace(
            "\"schema_version\":1",
            "\"schema_version\":1,\"schema_version\":1"
        ))
        .is_err()
    );
}
