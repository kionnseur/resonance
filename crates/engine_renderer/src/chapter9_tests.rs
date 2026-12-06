//! CPU regression tests for instancing contracts.
use std::{
    mem::{align_of, offset_of, size_of},
    time::Duration,
};

use crate::{
    RenderOutcome, RenderStats, SubmissionPath, SubmissionStats,
    instance_data::InstanceData,
    model::checked_normal_matrix,
    shader::MESH_SHADER_SOURCE,
    uniform::{CameraUniform, TransformUniform},
};
use glam::{Mat4, Vec3};

#[test]
fn instance_layout_matches_vertex_attributes() {
    assert_eq!(size_of::<InstanceData>(), 128);
    assert_eq!(align_of::<InstanceData>(), 16);
    assert_eq!(offset_of!(InstanceData, model), 0);
    assert_eq!(offset_of!(InstanceData, normal_matrix), 64);
    let layout = InstanceData::LAYOUT;
    assert_eq!(layout.array_stride, 128);
    assert_eq!(layout.step_mode, wgpu::VertexStepMode::Instance);
    assert_eq!(layout.attributes.len(), 8);
    for (index, attr) in layout.attributes.iter().enumerate() {
        assert_eq!(attr.shader_location, index as u32 + 4);
        assert_eq!(attr.offset, index as u64 * 16);
        assert_eq!(attr.format, wgpu::VertexFormat::Float32x4);
    }
    assert_eq!(size_of::<CameraUniform>(), 64);
    assert_eq!(align_of::<CameraUniform>(), 16);
    assert_eq!(offset_of!(CameraUniform, view_projection), 0);
}

#[test]
fn instance_layout_checks_each_device_limit() {
    let limits = wgpu::Limits {
        max_vertex_attributes: 12,
        max_vertex_buffers: 2,
        max_vertex_buffer_array_stride: 128,
        max_buffer_size: 128,
        ..Default::default()
    };
    assert!(InstanceData::is_supported(&limits));
    for invalid in [
        wgpu::Limits {
            max_vertex_attributes: 11,
            ..limits.clone()
        },
        wgpu::Limits {
            max_vertex_buffers: 1,
            ..limits.clone()
        },
        wgpu::Limits {
            max_vertex_buffer_array_stride: 127,
            ..limits.clone()
        },
        wgpu::Limits {
            max_buffer_size: 127,
            ..limits
        },
    ] {
        assert!(!InstanceData::is_supported(&invalid));
    }
}

#[test]
fn affine_instance_preserves_shear_and_normal_perpendicularity() {
    let model = Mat4::from_cols_array_2d(&[
        [2.0, 0.0, 0.0, 0.0],
        [0.75, 0.5, 0.0, 0.0],
        [0.25, 0.5, 1.5, 0.0],
        [1.0, 2.0, 3.0, 1.0],
    ]);
    let normal = Mat4::from_mat3(checked_normal_matrix(model).unwrap());
    let instance = InstanceData::new(model, normal);
    let reference = TransformUniform::new(model, normal, model);
    assert_eq!(instance.model, reference.model);
    assert_eq!(instance.normal_matrix, reference.normal_matrix);
    assert_eq!(Mat4::from_cols_array_2d(&instance.model), model);
    let restored = Mat4::from_cols_array_2d(&instance.normal_matrix);
    assert_eq!(restored, normal);
    let n = restored.transform_vector3(Vec3::X);
    for tangent in [Vec3::Y, Vec3::Z] {
        assert!(n.dot(model.transform_vector3(tangent)).abs() < 1e-6);
    }
    assert_eq!(bytemuck::bytes_of(&instance).len(), 128);
}

#[test]
fn instanced_shader_matches_rust_layout_and_reference_output() {
    let module = naga::front::wgsl::parse_str(MESH_SHADER_SOURCE).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .unwrap();
    let reference = module
        .entry_points
        .iter()
        .find(|e| e.name == "vs_main")
        .unwrap();
    let instanced = module
        .entry_points
        .iter()
        .find(|e| e.name == "vs_instanced")
        .unwrap();
    assert_eq!(instanced.stage, naga::ShaderStage::Vertex);
    assert_eq!(instanced.function.arguments.len(), 2);
    assert_eq!(
        instanced.function.arguments[0].ty,
        reference.function.arguments[0].ty
    );
    assert_eq!(
        instanced.function.result.as_ref().unwrap().ty,
        reference.function.result.as_ref().unwrap().ty
    );
    let naga::TypeInner::Struct { members, .. } =
        &module.types[instanced.function.arguments[1].ty].inner
    else {
        panic!("Expected instance input structure");
    };
    assert_eq!(members.len(), 8);
    for (member, attr) in members.iter().zip(InstanceData::LAYOUT.attributes) {
        assert!(
            matches!(member.binding.as_ref(), Some(naga::Binding::Location { location, .. }) if *location == attr.shader_location)
        );
        assert!(
            matches!(&module.types[member.ty].inner, naga::TypeInner::Vector { size: naga::VectorSize::Quad, scalar } if scalar.kind == naga::ScalarKind::Float && scalar.width == 4)
        );
    }
    let camera = module
        .global_variables
        .iter()
        .find_map(|(_, v)| (v.name.as_deref() == Some("camera")).then_some(v))
        .unwrap();
    let binding = camera.binding.as_ref().unwrap();
    assert_eq!((binding.group, binding.binding), (0, 1));
    assert_eq!(camera.space, naga::AddressSpace::Uniform);
    let naga::TypeInner::Struct { members, span } = &module.types[camera.ty].inner else {
        panic!("Expected camera uniform structure");
    };
    assert_eq!(*span as usize, size_of::<CameraUniform>());
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].offset, 0);
}

#[test]
fn submission_totals_accumulate_and_reset_without_counting_skips() {
    let mut stats = RenderStats::default();
    stats.record_submission(SubmissionStats {
        path: SubmissionPath::Instanced,
        batches: 2,
        draw_calls: 2,
        gpu_writes: 3,
        uploaded_bytes: 640,
        instance_upload_bytes: 512,
        buffer_allocations: 1,
        instance_capacity: 4,
        batch_build_time: Duration::from_millis(2),
        upload_time: Duration::from_millis(3),
        recording_time: Duration::from_millis(4),
    });
    stats.record_submission(SubmissionStats {
        path: SubmissionPath::Fallback,
        draw_calls: 4,
        gpu_writes: 5,
        uploaded_bytes: 832,
        instance_capacity: 4,
        ..Default::default()
    });
    stats.record(RenderOutcome::Skipped, Duration::ZERO);
    let totals = stats.submission_totals();
    assert_eq!(
        (
            totals.frames,
            totals.instanced_frames,
            totals.fallback_frames
        ),
        (2, 1, 1)
    );
    assert_eq!(
        (totals.batches, totals.draw_calls, totals.gpu_writes),
        (2, 6, 8)
    );
    assert_eq!(
        (
            totals.uploaded_bytes,
            totals.instance_upload_bytes,
            totals.buffer_allocations
        ),
        (1472, 512, 1)
    );
    assert_eq!(totals.batch_build_time, Duration::from_millis(2));
    assert_eq!(totals.upload_time, Duration::from_millis(3));
    assert_eq!(totals.recording_time, Duration::from_millis(4));
    assert_eq!(
        stats.last_submission().unwrap().path,
        SubmissionPath::Fallback
    );
    assert_eq!(stats.last_submission().unwrap().instance_capacity, 4);
    stats.reset();
    assert!(stats.last_submission().is_none());
    assert_eq!(stats.submission_totals().frames, 0);
}
