use std::{sync::Arc, time::Duration};

use glam::{Quat, Vec3};

use super::{
    AnimationClip, AnimationController, AnimationError, AnimationSource, AnimationSourceRuntime,
    AnimationState, AnimationTrack, BlendTree1D, BlendTreeNode, Interpolation, LocalPose,
    ParameterDefinition, ParameterId, ParameterValue, PlaybackMode, Skeleton, SkeletonNode,
    StateId, StateMachine, TrackValues,
};

fn state() -> AnimationState {
    let skeleton = Arc::new(
        Skeleton::new(vec![SkeletonNode {
            source_index: 0,
            parent: None,
            local: LocalPose::Trs {
                translation: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        }])
        .unwrap(),
    );
    let node = |position: f32, x: f32| BlendTreeNode {
        position,
        clip: Arc::new(
            AnimationClip::new(
                Arc::clone(&skeleton),
                None,
                vec![
                    AnimationTrack::new(
                        0,
                        vec![0.0, 1.0],
                        TrackValues::Translation(vec![Vec3::X * x; 2]),
                        Interpolation::Linear,
                    )
                    .unwrap(),
                ],
            )
            .unwrap(),
        ),
    };
    AnimationState {
        name: "Locomotion".into(),
        source: AnimationSource::BlendTree1D {
            tree: Arc::new(BlendTree1D::new(vec![node(0.0, 0.0), node(4.0, 4.0)]).unwrap()),
            parameter: ParameterId(0),
        },
        mode: PlaybackMode::Loop,
        speed: 1.0,
    }
}

fn graph(state: AnimationState, default: ParameterValue) -> Result<StateMachine, AnimationError> {
    StateMachine::new(
        vec![state],
        vec![ParameterDefinition {
            name: "speed".into(),
            default,
        }],
        vec![],
        StateId(0),
    )
}

#[test]
fn graph_accepts_float_bound_tree_and_instantiates_current_value() {
    let machine = graph(state(), ParameterValue::Float(0.0)).unwrap();
    let runtime = machine.states()[0]
        .instantiate(&[ParameterValue::Float(2.0)])
        .unwrap();
    assert_eq!(
        runtime.sample().unwrap().globals()[0]
            .transform_point3(Vec3::ZERO)
            .x,
        2.0
    );
    assert!(!runtime.is_finished());
}

#[test]
fn graph_rejects_missing_or_nonfloat_parameter() {
    assert_eq!(
        StateMachine::new(vec![state()], vec![], vec![], StateId(0)).unwrap_err(),
        AnimationError::UnknownParameter { parameter: 0 }
    );
    for value in [ParameterValue::Bool(false), ParameterValue::Trigger(false)] {
        assert_eq!(
            graph(state(), value).unwrap_err(),
            AnimationError::ParameterTypeMismatch { parameter: 0 }
        );
    }
}

#[test]
fn graph_rejects_once_tree() {
    let mut state = state();
    state.mode = PlaybackMode::Once;
    assert_eq!(
        graph(state, ParameterValue::Float(0.0)).unwrap_err(),
        AnimationError::BlendTreeRequiresLoop
    );
}

#[test]
fn graph_rejects_mixed_skeleton_allocations() {
    let mut other = state();
    other.name = "Other".into();
    assert_eq!(
        StateMachine::new(
            vec![state(), other],
            vec![ParameterDefinition {
                name: "speed".into(),
                default: ParameterValue::Float(0.0),
            }],
            vec![],
            StateId(0)
        )
        .unwrap_err(),
        AnimationError::SkeletonMismatch
    );
}

#[test]
fn runtime_updates_parameter_and_keeps_instances_independent() {
    let state = state();
    let mut a = state.instantiate(&[ParameterValue::Float(0.0)]).unwrap();
    let b = a.clone();
    let pose = a
        .advance(Duration::from_millis(250), &[ParameterValue::Float(3.0)])
        .unwrap();
    assert_eq!(pose.globals()[0].transform_point3(Vec3::ZERO).x, 3.0);
    assert_eq!(
        b.sample().unwrap().globals()[0]
            .transform_point3(Vec3::ZERO)
            .x,
        0.0
    );
    let AnimationSourceRuntime::BlendTree1D { runtime, .. } = a else {
        panic!("Expected tree")
    };
    assert_eq!(runtime.phase(), 0.25);
}

#[test]
fn invalid_runtime_parameter_preserves_previous_pose() {
    let mut runtime = state().instantiate(&[ParameterValue::Float(2.0)]).unwrap();
    let before = runtime.sample().unwrap();
    for values in [
        vec![],
        vec![ParameterValue::Bool(true)],
        vec![ParameterValue::Float(f32::NAN)],
    ] {
        assert!(runtime.advance(Duration::from_secs(1), &values).is_err());
        assert_eq!(runtime.sample().unwrap().globals(), before.globals());
    }
    let AnimationSourceRuntime::BlendTree1D { runtime, .. } = runtime else {
        panic!("Expected tree")
    };
    assert_eq!(runtime.phase(), 0.0);
    assert_eq!(runtime.parameter(), 2.0);
}

#[test]
fn clip_source_preserves_once_completion() {
    let state = state();
    let AnimationSource::BlendTree1D { tree, .. } = state.source else {
        panic!("Expected tree")
    };
    let source = AnimationSource::Clip(Arc::clone(&tree.nodes()[0].clip));
    let mut runtime = source.instantiate(PlaybackMode::Once, 2.0, &[]).unwrap();
    assert!(!runtime.is_finished());
    runtime.advance(Duration::from_millis(500), &[]).unwrap();
    assert!(runtime.is_finished());
}

#[test]
fn controller_accepts_composite_graph_and_updates_weights() {
    let machine = Arc::new(graph(state(), ParameterValue::Float(0.0)).unwrap());
    let mut controller = AnimationController::new(machine).unwrap();
    controller
        .set_parameter(ParameterId(0), ParameterValue::Float(3.0))
        .unwrap();
    controller.advance(Duration::from_millis(250)).unwrap();
    assert_eq!(
        controller.pose().globals()[0]
            .transform_point3(Vec3::ZERO)
            .x,
        3.0
    );
}

#[test]
fn mixed_graph_accepts_shared_skeleton_and_once_clip() {
    let locomotion = state();
    let AnimationSource::BlendTree1D { tree, .. } = &locomotion.source else {
        panic!("Expected tree")
    };
    let action = AnimationState {
        name: "Action".into(),
        source: AnimationSource::Clip(Arc::clone(&tree.nodes()[0].clip)),
        mode: PlaybackMode::Once,
        speed: 1.0,
    };
    let machine = StateMachine::new(
        vec![locomotion, action],
        vec![ParameterDefinition {
            name: "speed".into(),
            default: ParameterValue::Float(0.0),
        }],
        vec![],
        StateId(0),
    )
    .unwrap();
    assert_eq!(machine.states().len(), 2);
    assert!(machine.states()[1].source.clip().is_some());
}
