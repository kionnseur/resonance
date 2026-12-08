//! Decode scene animation and geometry before allocating GPU resources.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use glam::{Mat4, Quat, Vec3};
use gltf::{
    Semantic,
    accessor::{DataType, Dimensions},
    animation::{self, util::ReadOutputs},
    scene::Transform,
};

use crate::{
    RendererError,
    animation::{
        AnimationClip, AnimationTrack, ImportedAnimation, ImportedPrimitive, ImportedSkin,
        Interpolation, LocalPose, Pose, PrimitiveSkin, Skeleton, SkeletonNode, Skin, SkinGeometry,
        SkinVertex, TrackValues,
    },
    gltf_import::{geometry, invalid},
    mesh_data::MeshData,
};

type MeshKey = (usize, usize);

pub(crate) struct DecodedScene {
    pub(crate) animation: Arc<ImportedAnimation>,
    pub(crate) meshes: HashMap<MeshKey, MeshData>,
}

/// Inspect the selected glTF scene without creating a GPU device. This checks
/// geometry and animation, not renderer-specific material/texture contracts.
pub fn load_gltf_animation(path: &Path) -> Result<Arc<ImportedAnimation>, RendererError> {
    let (document, buffers, _) = gltf::import(path).map_err(invalid)?;
    Ok(decode_scene(&document, &buffers)?.animation)
}

fn scene_nodes(document: &gltf::Document) -> Result<Arc<Skeleton>, RendererError> {
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or_else(|| invalid("Model has no scene"))?;
    let mut stack: Vec<_> = scene.nodes().map(|node| (node, None)).collect();
    stack.reverse();
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    while let Some((node, parent)) = stack.pop() {
        if !seen.insert(node.index()) {
            return Err(invalid("Repeated or cyclic scene node"));
        }
        let local = match node.transform() {
            Transform::Matrix { matrix } => LocalPose::Matrix(Mat4::from_cols_array_2d(&matrix)),
            Transform::Decomposed {
                translation,
                rotation,
                scale,
            } => LocalPose::Trs {
                translation: Vec3::from_array(translation),
                rotation: Quat::from_array(rotation),
                scale: Vec3::from_array(scale),
            },
        };
        let index = nodes.len();
        nodes.push(SkeletonNode {
            source_index: node.index(),
            parent,
            local,
        });
        let children: Vec<_> = node.children().collect();
        stack.extend(children.into_iter().rev().map(|child| (child, Some(index))));
    }
    Ok(Arc::new(Skeleton::new(nodes)?))
}

fn ancestor(skeleton: &Skeleton, ancestor: usize, mut node: usize) -> bool {
    loop {
        if node == ancestor {
            return true;
        }
        let Some(parent) = skeleton.nodes()[node].parent else {
            return false;
        };
        node = parent;
    }
}

fn decode_skin(
    source: gltf::Skin<'_>,
    skeleton: &Arc<Skeleton>,
    buffers: &[gltf::buffer::Data],
) -> Result<ImportedSkin, RendererError> {
    let nodes = source
        .joints()
        .map(|joint| {
            skeleton
                .node_for_source(joint.index())
                .ok_or_else(|| invalid("Skin joint is outside the selected scene"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(first) = nodes.first().copied() {
        let mut root = first;
        while let Some(parent) = skeleton.nodes()[root].parent {
            root = parent;
        }
        if let Some(explicit) = source.skeleton() {
            root = skeleton
                .node_for_source(explicit.index())
                .ok_or_else(|| invalid("Skin skeleton root is outside the selected scene"))?;
        }
        if nodes.iter().any(|&node| !ancestor(skeleton, root, node)) {
            return Err(invalid("Skin joints do not share the declared/common root"));
        }
    }
    let inverse_binds = if let Some(accessor) = source.inverse_bind_matrices() {
        if accessor.data_type() != DataType::F32
            || accessor.dimensions() != Dimensions::Mat4
            || accessor.normalized()
            || accessor.count() < nodes.len()
        {
            return Err(invalid("Invalid inverse bind matrix accessor"));
        }
        let reader =
            source.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
        let mut matrices: Vec<_> = reader
            .read_inverse_bind_matrices()
            .ok_or_else(|| invalid("Unable to read inverse bind matrices"))?
            .map(|matrix| Mat4::from_cols_array_2d(&matrix))
            .collect();
        if matrices.len() != accessor.count() {
            return Err(invalid("Incomplete inverse bind matrix array"));
        }
        // glTF permits more matrices than joint slots. Only the prefix is used.
        matrices.truncate(nodes.len());
        Some(matrices)
    } else {
        None
    };
    let skin = Arc::new(Skin::new(Arc::clone(skeleton), nodes, inverse_binds)?);
    skin.compute_palette(&Pose::new(Arc::clone(skeleton)))?;
    Ok(ImportedSkin {
        source_index: source.index(),
        skin,
    })
}

fn normalized_influence(
    joints: [u16; 4],
    weights: [f32; 4],
    integer: bool,
) -> Result<SkinVertex, RendererError> {
    if weights
        .iter()
        .any(|&weight| !weight.is_finite() || !(0.0..=1.0).contains(&weight))
    {
        return Err(invalid("Invalid skin weights"));
    }
    for i in 0..4 {
        if weights[i] > 0.0 && (0..i).any(|j| weights[j] > 0.0 && joints[j] == joints[i]) {
            return Err(invalid("Repeated nonzero joint influence"));
        }
    }
    let sum: f64 = weights.iter().map(|&weight| f64::from(weight)).sum();
    if sum == 0.0 || (integer && (sum - 1.0).abs() > 1e-6) {
        return Err(invalid("Zero or incorrectly quantized skin weights"));
    }
    Ok(SkinVertex {
        joints,
        weights: weights.map(|weight| (f64::from(weight) / sum) as f32),
    })
}

fn validate_joint_slots(geometry: &SkinGeometry, joint_count: usize) -> Result<(), RendererError> {
    if usize::from(geometry.max_joint_slot) >= joint_count {
        return Err(invalid("Vertex joint slot exceeds skin joint count"));
    }
    Ok(())
}

fn skin_geometry(
    primitive: &gltf::Primitive<'_>,
    buffers: &[gltf::buffer::Data],
    data: &MeshData,
) -> Result<SkinGeometry, RendererError> {
    if primitive.attributes().any(|(semantic, _)| matches!(semantic, Semantic::Joints(set) | Semantic::Weights(set) if set != 0)) {
        return Err(invalid("Only JOINTS_0 and WEIGHTS_0 are supported"));
    }
    let joints = primitive
        .get(&Semantic::Joints(0))
        .ok_or_else(|| invalid("Missing JOINTS_0"))?;
    let weights = primitive
        .get(&Semantic::Weights(0))
        .ok_or_else(|| invalid("Missing WEIGHTS_0"))?;
    let count = primitive
        .get(&Semantic::Positions)
        .ok_or_else(|| invalid("Missing POSITION"))?
        .count();
    let integer = matches!(weights.data_type(), DataType::U8 | DataType::U16);
    let valid_weight_format = match weights.data_type() {
        DataType::U8 | DataType::U16 => weights.normalized(),
        DataType::F32 => !weights.normalized(),
        _ => false,
    };
    if joints.dimensions() != Dimensions::Vec4
        || joints.normalized()
        || !matches!(joints.data_type(), DataType::U8 | DataType::U16)
        || weights.dimensions() != Dimensions::Vec4
        || !valid_weight_format
        || joints.count() != count
        || weights.count() != count
    {
        return Err(invalid(
            "Invalid JOINTS_0/WEIGHTS_0 accessor format or count",
        ));
    }
    let reader =
        primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
    let joints: Vec<_> = reader
        .read_joints(0)
        .ok_or_else(|| invalid("Unable to read JOINTS_0"))?
        .into_u16()
        .collect();
    let weights: Vec<_> = reader
        .read_weights(0)
        .ok_or_else(|| invalid("Unable to read WEIGHTS_0"))?
        .into_f32()
        .collect();
    if joints.len() != count || weights.len() != count {
        return Err(invalid("Incomplete skin vertex attribute array"));
    }
    let source = joints
        .into_iter()
        .zip(weights)
        .map(|(j, w)| normalized_influence(j, w, integer))
        .collect::<Result<Vec<_>, _>>()?;
    // Validate even unused source vertices and zero-weight slots before expansion.
    let max_joint_slot = source
        .iter()
        .flat_map(|vertex| vertex.joints)
        .max()
        .ok_or_else(|| invalid("Empty skin vertex stream"))?;
    let vertices = if primitive.get(&Semantic::Normals).is_none() {
        // Exactly the same expansion as geometry(): one vertex per triangle index.
        if let Some(indices) = reader.read_indices() {
            indices
                .into_u32()
                .map(|index| {
                    source
                        .get(index as usize)
                        .copied()
                        .ok_or_else(|| invalid("Invalid skin expansion index"))
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            source
        }
    } else {
        source
    };
    if vertices.len() != data.vertices().len() {
        return Err(invalid("Skin stream does not match final vertex order"));
    }
    Ok(SkinGeometry {
        vertices,
        positions: data
            .vertices()
            .iter()
            .map(|vertex| vertex.position)
            .collect(),
        max_joint_slot,
    })
}

fn decode_clips(
    document: &gltf::Document,
    skeleton: &Arc<Skeleton>,
    buffers: &[gltf::buffer::Data],
) -> Result<Vec<Arc<AnimationClip>>, RendererError> {
    let mut clips = Vec::new();
    for clip in document.animations() {
        let mut tracks = Vec::new();
        for channel in clip.channels() {
            let target = channel.target();
            let Some(node) = skeleton.node_for_source(target.node().index()) else {
                continue;
            };
            let sampler = channel.sampler();
            let interpolation = match sampler.interpolation() {
                animation::Interpolation::Step => Interpolation::Step,
                animation::Interpolation::Linear => Interpolation::Linear,
                animation::Interpolation::CubicSpline => {
                    return Err(invalid("CUBICSPLINE animation is not supported"));
                }
            };
            let input = sampler.input();
            let output = sampler.output();
            if input.data_type() != DataType::F32
                || input.dimensions() != Dimensions::Scalar
                || input.normalized()
                || input.count() != output.count()
            {
                return Err(invalid("Invalid animation sampler input or output count"));
            }
            // Float rotations are the initial supported encoding. Quantized
            // rotations require a separate quantization-aware tolerance policy.
            let dimensions = match target.property() {
                animation::Property::Translation | animation::Property::Scale => Dimensions::Vec3,
                animation::Property::Rotation => Dimensions::Vec4,
                animation::Property::MorphTargetWeights => {
                    return Err(invalid("Morph weight animation is not supported"));
                }
            };
            if output.data_type() != DataType::F32
                || output.normalized()
                || output.dimensions() != dimensions
            {
                return Err(invalid(
                    "Only floating-point TRS animation outputs are supported",
                ));
            }
            let reader =
                channel.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
            let times: Vec<_> = reader
                .read_inputs()
                .ok_or_else(|| invalid("Unable to read animation times"))?
                .collect();
            if times.len() != input.count() {
                return Err(invalid("Incomplete animation time array"));
            }
            let values = match reader
                .read_outputs()
                .ok_or_else(|| invalid("Unable to read animation outputs"))?
            {
                ReadOutputs::Translations(values) => {
                    TrackValues::Translation(values.map(Vec3::from_array).collect())
                }
                ReadOutputs::Rotations(values) => {
                    TrackValues::Rotation(values.into_f32().map(Quat::from_array).collect())
                }
                ReadOutputs::Scales(values) => {
                    TrackValues::Scale(values.map(Vec3::from_array).collect())
                }
                ReadOutputs::MorphTargetWeights(_) => {
                    return Err(invalid("Morph weight animation is not supported"));
                }
            };
            tracks.push(AnimationTrack::new(node, times, values, interpolation)?);
        }
        // Channels outside the selected scene are irrelevant to this model.
        if !tracks.is_empty() {
            clips.push(Arc::new(AnimationClip::new(
                Arc::clone(skeleton),
                clip.name().map(str::to_owned),
                tracks,
            )?));
        }
    }
    Ok(clips)
}

pub(crate) fn decode_scene(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
) -> Result<DecodedScene, RendererError> {
    if document.extensions_required().next().is_some() {
        return Err(invalid("Required glTF extensions are not supported"));
    }
    let skeleton = scene_nodes(document)?;
    let source_nodes: Vec<_> = document.nodes().collect();
    let mut skins = Vec::new();
    let mut skin_indices = HashMap::new();
    let mut meshes = HashMap::new();
    let mut primitives = Vec::new();
    // A mesh can be referenced by nodes using different skins. Validate the
    // original stream for each skin (including unused source vertices).
    let mut influences: HashMap<MeshKey, Arc<SkinGeometry>> = HashMap::new();
    for (node, meta) in skeleton.nodes().iter().enumerate() {
        let source = &source_nodes[meta.source_index];
        let Some(mesh) = source.mesh() else {
            if source.skin().is_some() {
                return Err(invalid("Skin node has no mesh"));
            }
            continue;
        };
        let skin = if let Some(source_skin) = source.skin() {
            let index = source_skin.index();
            let slot = match skin_indices.entry(index) {
                std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let slot = skins.len();
                    skins.push(decode_skin(source_skin, &skeleton, buffers)?);
                    *entry.insert(slot)
                }
            };
            Some(slot)
        } else {
            None
        };
        for primitive in mesh.primitives() {
            if primitive.morph_targets().next().is_some() {
                return Err(invalid("Morph targets are not supported"));
            }
            let key = (mesh.index(), primitive.index());
            let data = match meshes.entry(key) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(geometry(&primitive, buffers)?)
                }
            };
            let skinning = if let Some(slot) = skin {
                let geometry = match influences.entry(key) {
                    std::collections::hash_map::Entry::Occupied(entry) => Arc::clone(entry.get()),
                    std::collections::hash_map::Entry::Vacant(entry) => Arc::clone(
                        entry.insert(Arc::new(skin_geometry(&primitive, buffers, data)?)),
                    ),
                };
                validate_joint_slots(&geometry, skins[slot].skin.joints().len())?;
                Some(PrimitiveSkin {
                    skin: slot,
                    geometry,
                })
            } else {
                None
            };
            primitives.push(ImportedPrimitive {
                node,
                source_mesh: key.0,
                source_primitive: key.1,
                skinning,
            });
        }
    }
    if primitives.is_empty() {
        return Err(invalid("Model contains no primitives"));
    }
    let clips = decode_clips(document, &skeleton, buffers)?;
    Ok(DecodedScene {
        animation: Arc::new(ImportedAnimation {
            skeleton,
            skins,
            clips,
            primitives,
        }),
        meshes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &[u8] = include_bytes!("../../../assets/models/chapter12_skin_fixture.glb");

    fn fixture() -> (gltf::Document, Vec<gltf::buffer::Data>) {
        let (document, buffers, _) = gltf::import_slice(FIXTURE).unwrap();
        (document, buffers)
    }

    fn decode_fixture() -> DecodedScene {
        let (document, buffers) = fixture();
        decode_scene(&document, &buffers).unwrap()
    }

    fn close(a: Vec3, b: Vec3) {
        assert!((a - b).length() < 1e-5, "{a:?} != {b:?}");
    }

    #[test]
    fn imports_joint_order_trs_helpers_and_inverse_bind_defaults() {
        let decoded = decode_fixture();
        let data = &decoded.animation;
        let skeleton = data.skeleton();
        assert_eq!(skeleton.nodes().len(), 8);
        assert_eq!(skeleton.node_for_source(3), Some(1));
        assert_eq!(skeleton.node_for_source(2), Some(2));
        assert_eq!(skeleton.node_for_source(1), Some(3));
        assert!(matches!(skeleton.nodes()[0].local, LocalPose::Matrix(_)));
        assert!(matches!(skeleton.nodes()[3].local, LocalPose::Trs { .. }));
        assert_eq!(data.skins().len(), 2);
        assert_eq!(data.skins()[0].source_index, 0);
        assert_eq!(data.skins()[0].skin.joints()[0].node, 3);
        assert_eq!(data.skins()[0].skin.joints()[1].node, 1);
        assert_eq!(data.skins()[1].skin.joints()[0].node, 1);
        assert_eq!(data.skins()[1].skin.joints()[1].node, 3);
        assert_eq!(
            data.skins()[1].skin.joints()[1].inverse_bind,
            Mat4::IDENTITY
        );
        let pose = Pose::new(Arc::clone(skeleton));
        let palette = data.skins()[0].skin.compute_palette(&pose).unwrap();
        assert_eq!(palette, vec![Mat4::IDENTITY; 2]);
        let palette = data.skins()[1].skin.compute_palette(&pose).unwrap();
        close(palette[1].transform_point3(Vec3::ZERO), Vec3::X);
    }

    #[test]
    fn flat_normals_duplicate_influences_and_shared_meshes_keep_skin_mapping() {
        let decoded = decode_fixture();
        let primitives = decoded.animation.primitives();
        assert_eq!(primitives.len(), 7);
        assert_eq!(decoded.meshes.len(), 3);
        let first = primitives[0].skinning.as_ref().unwrap();
        let indexed = primitives[1].skinning.as_ref().unwrap();
        let other_skin = primitives[2].skinning.as_ref().unwrap();
        let repeated = primitives[4].skinning.as_ref().unwrap();
        assert_eq!(first.skin, 0);
        assert_eq!(other_skin.skin, 1);
        assert_eq!(repeated.skin, 0);
        assert!(Arc::ptr_eq(&first.geometry, &other_skin.geometry));
        assert!(Arc::ptr_eq(&first.geometry, &repeated.geometry));
        assert!(primitives[6].skinning.is_none());
        assert_eq!(first.geometry.vertices().len(), 12);
        assert_eq!(indexed.geometry.vertices().len(), 6);
        let expansion = [0, 1, 4, 0, 4, 3, 1, 2, 5, 1, 5, 4];
        for (i, source) in expansion.into_iter().enumerate() {
            assert_eq!(
                first.geometry.positions()[i],
                indexed.geometry.positions()[source]
            );
            let a = first.geometry.vertices()[i];
            let b = indexed.geometry.vertices()[source];
            assert_eq!(a.joints, b.joints);
            for (x, y) in a.weights.into_iter().zip(b.weights) {
                assert!((x - y).abs() < 1e-6);
            }
            assert!((a.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        }
        assert_eq!(std::mem::size_of::<SkinVertex>(), 24);
        assert_eq!(std::mem::offset_of!(SkinVertex, weights), 8);
    }

    #[test]
    fn imported_clip_samples_helper_and_joint_in_model_space() {
        let data = decode_fixture().animation;
        let clip = &data.clips()[0];
        assert_eq!(clip.name(), Some("Bend"));
        assert_eq!(clip.duration(), 2.0);
        assert_eq!(clip.tracks().len(), 3);
        assert!(Arc::ptr_eq(clip.skeleton(), data.skeleton()));
        let pose = clip.sample(0.5).unwrap();
        let palette = data.skins()[0].skin.compute_palette(&pose).unwrap();
        close(
            palette[0].transform_point3(Vec3::X * 2.0),
            Vec3::new(1.0 + 0.5_f32.sqrt(), 0.5_f32.sqrt(), 0.0),
        );
        let pose = clip.sample(1.0).unwrap();
        let palette = data.skins()[0].skin.compute_palette(&pose).unwrap();
        close(
            palette[0].transform_point3(Vec3::X * 2.0),
            Vec3::new(1.0, 1.25, 0.0),
        );
        close(palette[1].transform_point3(Vec3::ZERO), Vec3::ZERO);
    }

    #[test]
    fn invalid_weights_and_joint_slots_are_rejected() {
        let joints = [0, 1, 0, 0];
        assert!(normalized_influence(joints, [0.0; 4], false).is_err());
        assert!(normalized_influence(joints, [-0.1, 1.0, 0.0, 0.0], false).is_err());
        assert!(normalized_influence(joints, [f32::NAN, 1.0, 0.0, 0.0], false).is_err());
        assert!(normalized_influence(joints, [0.1, 0.2, 0.0, 0.0], true).is_err());
        assert!(normalized_influence([0; 4], [0.5, 0.5, 0.0, 0.0], false).is_err());
        let normalized = normalized_influence(joints, [0.2, 0.4, 0.0, 0.0], false).unwrap();
        assert!((normalized.weights[0] - 1.0 / 3.0).abs() < 1e-6);
        let (document, mut buffers) = fixture();
        let accessor = document
            .meshes()
            .next()
            .unwrap()
            .primitives()
            .next()
            .unwrap()
            .get(&Semantic::Joints(0))
            .unwrap();
        let view = accessor.view().unwrap();
        // A zero-weight slot must also be in range: shaders may index it.
        buffers[view.buffer().index()].0[view.offset() + accessor.offset() + 3] = 2;
        assert!(decode_scene(&document, &buffers).is_err());
    }

    #[test]
    fn invalid_inverse_bind_and_animation_times_are_rejected() {
        let (document, mut buffers) = fixture();
        let accessor = document
            .skins()
            .next()
            .unwrap()
            .inverse_bind_matrices()
            .unwrap();
        let view = accessor.view().unwrap();
        let offset = view.offset() + accessor.offset();
        buffers[view.buffer().index()].0[offset..offset + 4]
            .copy_from_slice(&0.0_f32.to_le_bytes());
        assert!(decode_scene(&document, &buffers).is_err());
        let (document, mut buffers) = fixture();
        let accessor = document
            .animations()
            .next()
            .unwrap()
            .channels()
            .next()
            .unwrap()
            .sampler()
            .input();
        let view = accessor.view().unwrap();
        let offset = view.offset() + accessor.offset() + 4;
        buffers[view.buffer().index()].0[offset..offset + 4]
            .copy_from_slice(&0.0_f32.to_le_bytes());
        assert!(decode_scene(&document, &buffers).is_err());
    }

    // Rewrite the JSON chunk while keeping the original BIN chunk and offsets.
    fn rewrite_fixture(from: &str, to: &str) -> Vec<u8> {
        let json_len = u32::from_le_bytes(FIXTURE[12..16].try_into().unwrap()) as usize;
        let end = 20 + json_len;
        let json = std::str::from_utf8(&FIXTURE[20..end]).unwrap();
        assert!(json.contains(from));
        let mut json = json.replacen(from, to, 1).into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 20 + json.len() + FIXTURE.len() - end;
        let mut output = FIXTURE[..8].to_vec();
        output.extend((total as u32).to_le_bytes());
        output.extend((json.len() as u32).to_le_bytes());
        output.extend(b"JSON");
        output.extend(json);
        output.extend(&FIXTURE[end..]);
        output
    }

    fn decode_bytes(bytes: &[u8]) -> Result<DecodedScene, RendererError> {
        let (document, buffers, _) = gltf::import_slice(bytes).map_err(invalid)?;
        decode_scene(&document, &buffers)
    }

    #[test]
    fn unsupported_channels_and_extra_influence_sets_fail_explicitly() {
        for (from, to) in [
            (
                "\"interpolation\":\"LINEAR\"",
                "\"interpolation\":\"CUBICSPLINE\"",
            ),
            (
                "\"node\":1,\"path\":\"rotation\"",
                "\"node\":0,\"path\":\"rotation\"",
            ),
            (
                "\"JOINTS_0\":2,\"WEIGHTS_0\":3",
                "\"JOINTS_0\":2,\"WEIGHTS_0\":3,\"JOINTS_1\":2,\"WEIGHTS_1\":3",
            ),
            ("\"JOINTS_0\":2,\"WEIGHTS_0\":3", "\"JOINTS_0\":2"),
            ("\"nodes\":[0,4,5,6,7]", "\"nodes\":[4,5,6,7]"),
        ] {
            assert!(
                decode_bytes(&rewrite_fixture(from, to)).is_err(),
                "Accepted {to}"
            );
        }
    }

    #[test]
    fn static_assets_still_decode_without_skinning() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        for (file, primitives) in [("demo_pyramid.glb", 1), ("demo_composite.glb", 3)] {
            let data = load_gltf_animation(&directory.join(file)).unwrap();
            assert!(!data.has_skinning());
            assert!(data.skins().is_empty());
            assert!(data.clips().is_empty());
            assert_eq!(data.primitives().len(), primitives);
        }
    }
}
