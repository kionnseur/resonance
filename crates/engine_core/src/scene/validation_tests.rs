use super::{
    document::{EntityDocument, SceneDocument, TransformDocument},
    identity::{AssetId, StableId},
    manifest::{AssetDocument, AssetKind, AssetManifest},
    validation::{ValidationError as E, *},
};

fn id(n: u128) -> StableId {
    StableId::from_bits(n).unwrap()
}
fn asset(n: u128) -> AssetId {
    AssetId::from_bits(n).unwrap()
}
fn node(n: u128, parent: Option<u128>) -> EntityDocument {
    EntityDocument {
        id: id(n),
        name: format!("Node {n}"),
        parent: parent.map(id),
        transform: TransformDocument::IDENTITY,
        model: None,
        spawn: None,
    }
}
fn scene(entities: Vec<EntityDocument>) -> SceneDocument {
    SceneDocument {
        schema_version: 1,
        scene_id: id(100_000),
        name: "Room".into(),
        entities,
    }
}
fn manifest() -> AssetManifest {
    AssetManifest {
        schema_version: 1,
        assets: vec![AssetDocument {
            id: asset(1),
            kind: AssetKind::Model,
            path: "assets/models/demo_composite.glb".into(),
        }],
    }
}

#[test]
fn parent_first_and_order_independent() {
    let mut source = scene(vec![node(1, Some(3)), node(3, None), node(2, None)]);
    let plan = compile_scene(&source, &manifest()).unwrap();
    assert_eq!(
        plan.entities().iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![id(2), id(3), id(1)]
    );
    source.entities.reverse();
    assert_eq!(compile_scene(&source, &manifest()).unwrap(), plan);
}

#[test]
fn empty_scene_is_valid() {
    assert!(
        compile_scene(&scene(vec![]), &manifest())
            .unwrap()
            .entities()
            .is_empty()
    );
}

#[test]
fn versions_are_checked() {
    let mut s = scene(vec![]);
    s.schema_version = 2;
    assert_eq!(compile_scene(&s, &manifest()), Err(E::SceneVersion(2)));
    let mut m = manifest();
    m.schema_version = 0;
    assert_eq!(
        compile_scene(&scene(vec![]), &m),
        Err(E::ManifestVersion(0))
    );
}

#[test]
fn duplicate_objects_and_assets() {
    assert_eq!(
        compile_scene(&scene(vec![node(1, None), node(1, None)]), &manifest()),
        Err(E::DuplicateEntity(id(1)))
    );
    let mut m = manifest();
    m.assets.push(m.assets[0].clone());
    assert_eq!(
        compile_scene(&scene(vec![]), &m),
        Err(E::DuplicateAsset(asset(1)))
    );
}

#[test]
fn missing_references() {
    assert_eq!(
        compile_scene(&scene(vec![node(1, Some(2))]), &manifest()),
        Err(E::MissingParent {
            child: id(1),
            parent: id(2)
        })
    );
    let mut n = node(1, None);
    n.model = Some(asset(2));
    assert_eq!(
        compile_scene(&scene(vec![n]), &manifest()),
        Err(E::MissingAsset {
            object: id(1),
            asset: asset(2)
        })
    );
}

#[test]
fn cycles_including_self_and_disconnected() {
    for nodes in [
        vec![node(1, Some(1))],
        vec![node(1, Some(2)), node(2, Some(1)), node(3, None)],
    ] {
        assert_eq!(
            compile_scene(&scene(nodes), &manifest()),
            Err(E::HierarchyCycle(id(1)))
        );
    }
}

#[test]
fn deep_hierarchy_is_iterative() {
    let nodes = (1..=MAX_ENTITIES as u128)
        .rev()
        .map(|n| node(n, (n > 1).then_some(n - 1)))
        .collect();
    let plan = compile_scene(&scene(nodes), &manifest()).unwrap();
    assert_eq!(plan.entities().len(), MAX_ENTITIES);
    assert_eq!(plan.entities().last().unwrap().id, id(MAX_ENTITIES as u128));
}

#[test]
fn bounds_precede_semantics() {
    assert_eq!(
        compile_scene(&scene(vec![node(1, None); MAX_ENTITIES + 1]), &manifest()),
        Err(E::TooManyEntities(MAX_ENTITIES + 1))
    );
    let mut m = manifest();
    m.assets = vec![m.assets[0].clone(); MAX_ASSETS + 1];
    assert_eq!(
        compile_scene(&scene(vec![]), &m),
        Err(E::TooManyAssets(MAX_ASSETS + 1))
    );
}

#[test]
fn names_are_bounded_in_bytes() {
    let mut n = node(1, None);
    n.name = "é".repeat(129);
    assert_eq!(
        compile_scene(&scene(vec![n]), &manifest()),
        Err(E::InvalidName(Some(id(1))))
    );
    let mut s = scene(vec![]);
    s.name = " ".into();
    assert_eq!(compile_scene(&s, &manifest()), Err(E::InvalidName(None)));
}

#[test]
fn local_invalid_transform_is_rejected() {
    let mut n = node(1, None);
    n.transform = TransformDocument::Trs {
        translation: [f32::NAN, 0., 0.],
        rotation: [0., 0., 0., 1.],
        scale: [1.; 3],
    };
    assert!(matches!(
        compile_scene(&scene(vec![n]), &manifest()),
        Err(E::LocalTransform { .. })
    ));
}

#[test]
fn composition_overflow_is_rejected() {
    let mut a = node(1, None);
    let mut b = node(2, Some(1));
    let t = TransformDocument::Trs {
        translation: [f32::MAX, 0., 0.],
        rotation: [0., 0., 0., 1.],
        scale: [1.; 3],
    };
    a.transform = t;
    b.transform = t;
    assert!(t.to_local().is_ok());
    assert!(
        matches!(compile_scene(&scene(vec![a,b]), &manifest()), Err(E::GlobalTransform { object, .. }) if object == id(2))
    );
}

#[test]
fn global_translation_and_shear_are_preserved() {
    let mut a = node(1, None);
    let mut b = node(2, Some(1));
    a.transform = TransformDocument::Affine {
        columns: [
            1., 0., 0., 0., 0.5, 1., 0., 0., 0., 0., 1., 0., 3., 0., 0., 1.,
        ],
    };
    b.transform = TransformDocument::Trs {
        translation: [0., 2., 0.],
        rotation: [0., 0., 0., 1.],
        scale: [1.; 3],
    };
    b.model = Some(asset(1));
    let plan = compile_scene(&scene(vec![b, a]), &manifest()).unwrap();
    let child = &plan.entities()[1];
    assert_eq!(child.global.translation().to_array(), [4., 2., 0.]);
    assert_eq!(child.global.matrix().y_axis.x, 0.5);
    assert_eq!(child.model, Some(asset(1)));
}

#[test]
fn portable_path_rules() {
    assert!(is_portable_model_path("assets/models/room.glb"));
    for path in [
        "/room.glb",
        "C:/room.glb",
        "../room.glb",
        "a//b.glb",
        "a/./b.glb",
        "a\\b.glb",
        "a./b.glb",
        "a /b.glb",
        "CON.glb",
        "LPT².glb",
        "a:b.glb",
        "room.gltf",
        "a\0.glb",
    ] {
        assert!(!is_portable_model_path(path), "{path:?}");
    }
    assert!(!is_portable_model_path(&format!(
        "{}.glb",
        "a".repeat(MAX_PATH_BYTES)
    )));
}

#[test]
fn unused_assets_are_validated_too() {
    let mut m = manifest();
    m.assets[0].path = "../room.glb".into();
    assert_eq!(
        compile_scene(&scene(vec![]), &m),
        Err(E::InvalidAssetPath(asset(1)))
    );
}

#[test]
fn real_asset_resolves_and_missing_file_fails() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert!(
        resolve_model_path(&root, "assets/models/demo_composite.glb")
            .unwrap()
            .is_file()
    );
    assert!(resolve_model_path(&root, "assets/models/does-not-exist.glb").is_err());
    assert!(resolve_model_path(&root, "../escape.glb").is_err());
}

#[test]
fn cycle_diagnostic_identifies_cycle_not_blocked_descendant() {
    let source = scene(vec![node(1, Some(2)), node(2, Some(3)), node(3, Some(2))]);
    assert_eq!(
        compile_scene(&source, &manifest()),
        Err(E::HierarchyCycle(id(2)))
    );
}
