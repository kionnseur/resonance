use std::{sync::Arc, time::Duration};

use glam::{Quat, Vec3};

use super::{
    AnimationClip, AnimationController, AnimationError, AnimationSource, AnimationState,
    AnimationTrack, BlendTree1D, BlendTreeNode, Condition, FloatComparison, Interpolation,
    LocalPose, ParameterDefinition, ParameterId, ParameterValue, PhasePolicy, PlaybackMode,
    Skeleton, SkeletonNode, StateId, StateMachine, StateTransition, TrackValues, TransitionConfig,
    TransitionCurve,
};

const IDLE: StateId = StateId(0);
const WALK: StateId = StateId(1);
const ACTION: StateId = StateId(2);
const MOVING: ParameterId = ParameterId(0);
const REQUEST: ParameterId = ParameterId(1);
const SPEED: ParameterId = ParameterId(2);
const OTHER: ParameterId = ParameterId(3);

fn skeleton() -> Arc<Skeleton> {
    Arc::new(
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
    )
}

fn clip(skeleton: &Arc<Skeleton>, values: TrackValues) -> Arc<AnimationClip> {
    let track = AnimationTrack::new(0, vec![0.0, 1.0], values, Interpolation::Linear).unwrap();
    Arc::new(AnimationClip::new(Arc::clone(skeleton), None, vec![track]).unwrap())
}

fn states() -> Vec<AnimationState> {
    let skeleton = skeleton();
    ["Idle", "Walk", "Action"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let x = index as f32 * 10.0;
            AnimationState {
                name: name.into(),
                source: AnimationSource::Clip(clip(
                    &skeleton,
                    TrackValues::Translation(vec![Vec3::X * x, Vec3::X * (x + 1.0)]),
                )),
                mode: if index == 2 {
                    PlaybackMode::Once
                } else {
                    PlaybackMode::Loop
                },
                speed: 1.0,
            }
        })
        .collect()
}

fn parameters() -> Vec<ParameterDefinition> {
    [
        ("moving", ParameterValue::Bool(false)),
        ("action", ParameterValue::Trigger(false)),
        ("speed", ParameterValue::Float(0.0)),
        ("other", ParameterValue::Trigger(false)),
    ]
    .into_iter()
    .map(|(name, default)| ParameterDefinition {
        name: name.into(),
        default,
    })
    .collect()
}

fn edge(
    from: StateId,
    to: StateId,
    priority: i32,
    ms: u64,
    conditions: Vec<Condition>,
) -> StateTransition {
    StateTransition {
        from,
        to,
        priority,
        conditions,
        config: TransitionConfig {
            duration: Duration::from_millis(ms),
            curve: TransitionCurve::Linear,
            ..TransitionConfig::default()
        },
    }
}

fn moving(value: bool) -> Condition {
    Condition::BoolEquals {
        parameter: MOVING,
        value,
    }
}

fn graph(edges: Vec<StateTransition>) -> Arc<StateMachine> {
    Arc::new(StateMachine::new(states(), parameters(), edges, IDLE).unwrap())
}

fn locomotion() -> Arc<StateMachine> {
    graph(vec![
        edge(IDLE, WALK, 5, 400, vec![moving(true)]),
        edge(WALK, IDLE, 5, 400, vec![moving(false)]),
        edge(IDLE, ACTION, 100, 200, vec![Condition::Trigger(REQUEST)]),
        edge(WALK, ACTION, 100, 200, vec![Condition::Trigger(REQUEST)]),
        edge(
            ACTION,
            WALK,
            20,
            200,
            vec![Condition::ClipFinished, moving(true)],
        ),
        edge(
            ACTION,
            IDLE,
            10,
            200,
            vec![Condition::ClipFinished, moving(false)],
        ),
    ])
}

#[test]
fn graph_validates_states_names_skeletons_and_rates() {
    assert_eq!(
        StateMachine::new(vec![], vec![], vec![], IDLE).unwrap_err(),
        AnimationError::EmptyStateMachine
    );
    assert_eq!(
        StateMachine::new(states(), vec![], vec![], StateId(9)).unwrap_err(),
        AnimationError::UnknownAnimationState { state: 9 }
    );
    let mut invalid = states();
    invalid[1].name = invalid[0].name.clone();
    assert_eq!(
        StateMachine::new(invalid, vec![], vec![], IDLE).unwrap_err(),
        AnimationError::InvalidStateName { state: 1 }
    );
    let mut invalid = states();
    invalid[1].source = states()[1].source.clone();
    assert_eq!(
        StateMachine::new(invalid, vec![], vec![], IDLE).unwrap_err(),
        AnimationError::SkeletonMismatch
    );
    let mut invalid = states();
    invalid[1].speed = f64::NAN;
    assert_eq!(
        StateMachine::new(invalid, vec![], vec![], IDLE).unwrap_err(),
        AnimationError::InvalidPlaybackSpeed
    );
    let machine = locomotion();
    assert_eq!(machine.state_id("Walk"), Some(WALK));
    assert_eq!(machine.parameter_id("action"), Some(REQUEST));
    assert_eq!(machine.state_id("unknown"), None);
}

#[test]
fn graph_validates_parameter_schema_and_edges() {
    let mut invalid = parameters();
    invalid[1].name = invalid[0].name.clone();
    assert_eq!(
        StateMachine::new(states(), invalid, vec![], IDLE).unwrap_err(),
        AnimationError::InvalidParameterName { parameter: 1 }
    );
    let mut invalid = parameters();
    invalid[2].default = ParameterValue::Float(f32::INFINITY);
    assert_eq!(
        StateMachine::new(states(), invalid, vec![], IDLE).unwrap_err(),
        AnimationError::InvalidParameterValue { parameter: 2 }
    );
    for (condition, expected) in [
        (
            Condition::Trigger(ParameterId(99)),
            AnimationError::UnknownParameter { parameter: 99 },
        ),
        (
            Condition::Trigger(MOVING),
            AnimationError::ParameterTypeMismatch { parameter: 0 },
        ),
        (
            Condition::FloatCompare {
                parameter: SPEED,
                comparison: FloatComparison::Greater,
                threshold: f32::NAN,
            },
            AnimationError::InvalidParameterValue { parameter: 2 },
        ),
    ] {
        assert_eq!(
            StateMachine::new(
                states(),
                parameters(),
                vec![edge(IDLE, WALK, 0, 0, vec![condition])],
                IDLE
            )
            .unwrap_err(),
            expected
        );
    }
    assert_eq!(
        StateMachine::new(
            states(),
            parameters(),
            vec![edge(IDLE, StateId(9), 0, 0, vec![])],
            IDLE
        )
        .unwrap_err(),
        AnimationError::UnknownAnimationState { state: 9 }
    );
    assert_eq!(
        StateMachine::new(
            states(),
            parameters(),
            vec![edge(IDLE, IDLE, 0, 0, vec![])],
            IDLE
        )
        .unwrap_err(),
        AnimationError::ImplicitSelfTransition { transition: 0 }
    );
}

#[test]
fn setters_are_typed_and_parameters_are_independent() {
    let machine = locomotion();
    let mut a = AnimationController::new(Arc::clone(&machine)).unwrap();
    let b = AnimationController::new(machine).unwrap();
    assert!(Arc::ptr_eq(a.machine(), b.machine()));
    assert_eq!(
        a.set_trigger(MOVING),
        Err(AnimationError::ParameterTypeMismatch { parameter: 0 })
    );
    assert_eq!(
        a.set_parameter(SPEED, ParameterValue::Float(f32::NAN)),
        Err(AnimationError::InvalidParameterValue { parameter: 2 })
    );
    assert_eq!(
        a.parameter(ParameterId(99)),
        Err(AnimationError::UnknownParameter { parameter: 99 })
    );
    a.set_parameter(MOVING, ParameterValue::Bool(true)).unwrap();
    a.set_trigger(REQUEST).unwrap();
    a.reset_trigger(REQUEST).unwrap();
    a.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(a.state(), WALK);
    assert_eq!(b.state(), IDLE);
    assert_eq!(b.parameter(MOVING).unwrap(), ParameterValue::Bool(false));
    assert_eq!(b.animation().target().player().unwrap().time(), 0.0);
    assert_ne!(a.pose().globals(), b.pose().globals());
}

#[test]
fn highest_priority_and_first_declared_tie_win() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.set_trigger(OTHER).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert_eq!(controller.active_priority(), Some(100));
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );
    assert_eq!(
        controller.parameter(OTHER).unwrap(),
        ParameterValue::Trigger(true)
    );
    let machine = graph(vec![
        edge(IDLE, WALK, 4, 0, vec![]),
        edge(IDLE, ACTION, 4, 0, vec![]),
    ]);
    let mut controller = AnimationController::new(machine).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(controller.active_priority(), None);
}

#[test]
fn strict_interruption_priority_and_snapshot_continuity() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(controller.state(), WALK);
    controller
        .set_parameter(MOVING, ParameterValue::Bool(false))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK); // Equal priority cannot interrupt.
    let previous = controller.pose().clone();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert!(controller.animation().uses_snapshot());
    assert_eq!(controller.pose().locals(), previous.locals());
    assert_eq!(controller.pose().globals(), previous.globals());
    controller.advance(Duration::from_millis(200)).unwrap();
    assert_eq!(controller.active_priority(), None);
}

#[test]
fn once_completion_is_observed_on_next_update_and_returns_to_locomotion() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::from_secs(1)).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert!(controller.animation().target().is_finished());
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(controller.active_priority(), Some(20));
}

#[test]
fn float_conditions_are_conjunctive_and_support_boundaries() {
    let machine = graph(vec![edge(
        IDLE,
        WALK,
        5,
        0,
        vec![
            moving(true),
            Condition::FloatCompare {
                parameter: SPEED,
                comparison: FloatComparison::GreaterEqual,
                threshold: 0.5,
            },
            Condition::FloatCompare {
                parameter: SPEED,
                comparison: FloatComparison::Less,
                threshold: 1.0,
            },
        ],
    )]);
    let mut controller = AnimationController::new(machine).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(0.5))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), IDLE);
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(1.0))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), IDLE);
    controller
        .set_parameter(SPEED, ParameterValue::Float(0.5))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK);
}

#[test]
fn unconditional_cycles_are_bounded_to_one_edge_per_update() {
    let machine = graph(vec![
        edge(IDLE, WALK, 0, 0, vec![]),
        edge(WALK, IDLE, 0, 0, vec![]),
    ]);
    let mut controller = AnimationController::new(machine).unwrap();
    for state in [WALK, IDLE, WALK, IDLE] {
        controller.advance(Duration::ZERO).unwrap();
        assert_eq!(controller.state(), state);
    }
}

#[test]
fn shared_clip_states_enter_and_explicit_self_restart_works() {
    let mut states = states();
    states[1].source = states[0].source.clone();
    states[1].speed = 2.0;
    let mut restart = edge(WALK, WALK, 2, 0, vec![Condition::Trigger(REQUEST)]);
    restart.config.restart = true;
    let machine = Arc::new(
        StateMachine::new(
            states,
            parameters(),
            vec![edge(IDLE, WALK, 1, 0, vec![moving(true)]), restart],
            IDLE,
        )
        .unwrap(),
    );
    let mut controller = AnimationController::new(machine).unwrap();
    controller.advance(Duration::from_millis(250)).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(125)).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.25
    );
    assert_eq!(controller.animation().target().speed(), 2.0);
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.0
    );
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );
}

#[test]
fn pause_allows_state_entry_but_freezes_clocks_and_rates_are_separate() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller.set_paused(true);
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_secs(1)).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(controller.animation().elapsed(), Some(0.0));
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.0
    );
    controller.set_paused(false);
    controller.set_speed(2.0).unwrap();
    controller.set_target_speed(0.5).unwrap();
    controller.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(controller.animation().elapsed(), Some(0.2));
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.1
    );
    assert_eq!(controller.animation().source_player().unwrap().time(), 0.2);
    controller.set_speed(0.0).unwrap();
    controller.advance(Duration::from_secs(1)).unwrap();
    assert_eq!(controller.animation().elapsed(), Some(0.2));
}

#[test]
fn failed_winning_edge_does_not_consume_trigger_or_fall_back() {
    let mut states = states();
    states[2].source = AnimationSource::Clip(clip(
        states[0].source.skeleton(),
        TrackValues::Scale(vec![Vec3::new(-1.0, -1.0, 1.0); 2]),
    ));
    let machine = Arc::new(
        StateMachine::new(
            states,
            parameters(),
            vec![
                edge(IDLE, ACTION, 100, 200, vec![Condition::Trigger(REQUEST)]),
                edge(IDLE, WALK, 5, 0, vec![moving(true)]),
            ],
            IDLE,
        )
        .unwrap(),
    );
    let mut controller = AnimationController::new(machine).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    let before = controller.pose().clone();
    assert_eq!(
        controller.advance(Duration::from_millis(50)).unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    assert_eq!(controller.state(), IDLE);
    assert_eq!(controller.active_priority(), None);
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.0
    );
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(true)
    );
    assert_eq!(controller.pose().globals(), before.globals());
    controller.reset_trigger(REQUEST).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), WALK);
}

#[test]
fn failed_sampling_after_interruption_rolls_back_everything() {
    let mut states = states();
    states[2].source = AnimationSource::Clip(clip(
        states[0].source.skeleton(),
        TrackValues::Scale(vec![Vec3::ONE, Vec3::new(-1.0, -1.0, 1.0)]),
    ));
    let machine = Arc::new(
        StateMachine::new(
            states,
            parameters(),
            vec![
                edge(IDLE, WALK, 5, 1000, vec![moving(true)]),
                edge(
                    WALK,
                    ACTION,
                    100,
                    1000,
                    vec![Condition::Trigger(REQUEST), Condition::Trigger(OTHER)],
                ),
            ],
            IDLE,
        )
        .unwrap(),
    );
    let mut controller = AnimationController::new(machine).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(250)).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.set_trigger(OTHER).unwrap();
    let before = controller.clone();
    assert_eq!(
        controller.advance(Duration::from_millis(500)).unwrap_err(),
        AnimationError::InvalidLocal { node: 0 }
    );
    assert_eq!(controller.state(), before.state());
    assert_eq!(controller.active_priority(), before.active_priority());
    assert_eq!(
        controller.animation().elapsed(),
        before.animation().elapsed()
    );
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        before.animation().target().player().unwrap().time()
    );
    assert_eq!(
        controller.animation().source_player().unwrap().time(),
        before.animation().source_player().unwrap().time()
    );
    assert!(!controller.animation().uses_snapshot());
    assert_eq!(controller.pose().locals(), before.pose().locals());
    assert_eq!(controller.pose().globals(), before.pose().globals());
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(true)
    );
    assert_eq!(
        controller.parameter(OTHER).unwrap(),
        ParameterValue::Trigger(true)
    );
    controller.advance(Duration::from_millis(100)).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert!(controller.animation().uses_snapshot());
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );
    assert_eq!(
        controller.parameter(OTHER).unwrap(),
        ParameterValue::Trigger(false)
    );
}

#[test]
fn blocked_trigger_survives_until_fade_finishes() {
    let machine = graph(vec![
        edge(IDLE, WALK, 10, 500, vec![moving(true)]),
        edge(WALK, ACTION, 9, 0, vec![Condition::Trigger(REQUEST)]),
    ]);
    let mut controller = AnimationController::new(machine).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(100)).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::from_millis(400)).unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(controller.active_priority(), None);
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(true)
    );
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );
}

#[test]
fn identical_input_sequences_produce_identical_runtime_results() {
    let machine = locomotion();
    let mut a = AnimationController::new(Arc::clone(&machine)).unwrap();
    let mut b = AnimationController::new(machine).unwrap();
    for tick in 0..160 {
        let moving = tick % 40 < 20;
        for controller in [&mut a, &mut b] {
            controller
                .set_parameter(MOVING, ParameterValue::Bool(moving))
                .unwrap();
            if tick % 31 == 0 {
                controller.set_trigger(REQUEST).unwrap();
            }
            controller.advance(Duration::from_millis(16)).unwrap();
        }
        assert_eq!(a.state(), b.state());
        assert_eq!(a.active_priority(), b.active_priority());
        assert_eq!(a.parameter(REQUEST), b.parameter(REQUEST));
        assert_eq!(
            a.animation().target().player().unwrap().time(),
            b.animation().target().player().unwrap().time()
        );
        assert_eq!(a.animation().elapsed(), b.animation().elapsed());
        assert_eq!(a.pose().locals(), b.pose().locals());
        assert_eq!(a.pose().globals(), b.pose().globals());
    }
}

#[test]
fn state_speed_applies_on_entry_without_changing_fade_or_source_rate() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller
        .advance_with_state_speed(Duration::from_millis(100), Some((WALK, 2.0)))
        .unwrap();
    assert_eq!(controller.state(), WALK);
    assert_eq!(controller.animation().target().speed(), 2.0);
    assert!((controller.animation().target().player().unwrap().time() - 0.2).abs() < 1e-12);
    assert!((controller.animation().progress() - 0.25).abs() < 1e-12);
    assert_eq!(controller.animation().source_player().unwrap().speed(), 1.0);
    controller
        .advance_with_state_speed(Duration::from_millis(300), Some((WALK, 2.0)))
        .unwrap();
    assert!(!controller.animation().is_transitioning());
    controller
        .set_parameter(MOVING, ParameterValue::Bool(false))
        .unwrap();
    controller
        .advance_with_state_speed(Duration::from_millis(100), Some((WALK, 0.5)))
        .unwrap();
    assert_eq!(controller.state(), IDLE);
    assert_eq!(controller.animation().target().speed(), 1.0);
    // The previous Walk source retains its last active rate on exit.
    assert_eq!(controller.animation().source_player().unwrap().speed(), 2.0);
}

#[test]
fn invalid_state_speed_is_rejected_even_when_state_is_not_selected() {
    let mut controller = AnimationController::new(locomotion()).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    let before = controller.pose().globals().to_vec();
    for (state_speed, expected) in [
        (
            (StateId(99), 1.0),
            AnimationError::UnknownAnimationState { state: 99 },
        ),
        ((WALK, f64::NAN), AnimationError::InvalidPlaybackSpeed),
        ((WALK, -1.0), AnimationError::InvalidPlaybackSpeed),
    ] {
        assert_eq!(
            controller
                .advance_with_state_speed(Duration::from_millis(100), Some(state_speed))
                .unwrap_err(),
            expected
        );
        assert_eq!(controller.state(), IDLE);
        assert_eq!(
            controller.parameter(REQUEST).unwrap(),
            ParameterValue::Trigger(true)
        );
        assert_eq!(controller.pose().globals(), before.as_slice());
        assert_eq!(
            controller.animation().target().player().unwrap().time(),
            0.0
        );
    }
}

#[test]
fn candidate_work_counts_entry_interruption_and_completion() {
    let mut candidate = AnimationController::new(locomotion()).unwrap();
    candidate
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    let work = candidate
        .advance_candidate(Duration::from_millis(100), None)
        .unwrap();
    assert_eq!(work.samples, 3);
    assert_eq!(work.blends, 1);
    assert_eq!(work.compatibility_checks, 2);
    assert_eq!(work.transitions, 1);
    assert_eq!(work.interruptions, 0);
    assert_eq!(work.completed_fades, 0);

    let before = candidate.clone();
    candidate.set_paused(true);
    candidate.set_trigger(REQUEST).unwrap();
    let work = candidate
        .advance_candidate(Duration::from_millis(100), None)
        .unwrap();
    assert_eq!(work.samples, 1);
    assert_eq!(work.blends, 0);
    assert_eq!(work.compatibility_checks, 1);
    assert_eq!(work.transitions, 1);
    assert_eq!(work.interruptions, 1);
    assert!(candidate.animation().shares_pose(before.animation()));
    assert_eq!(candidate.state(), ACTION);
    assert_eq!(
        candidate.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );

    candidate.set_paused(false);
    let work = candidate
        .advance_candidate(Duration::from_millis(100), None)
        .unwrap();
    assert_eq!(work.samples, 1);
    assert_eq!(work.blends, 1);
    assert_eq!(work.compatibility_checks, 1);
    assert_eq!(work.transitions, 0);
    let work = candidate
        .advance_candidate(Duration::from_millis(100), None)
        .unwrap();
    assert_eq!(work.samples, 1);
    assert_eq!(work.blends, 0);
    assert_eq!(work.completed_fades, 1);
    assert!(!candidate.animation().is_transitioning());
}

fn composite_states() -> Vec<AnimationState> {
    let mut states = states();
    let tree = Arc::new(
        BlendTree1D::new(vec![
            BlendTreeNode {
                position: 0.0,
                clip: Arc::clone(states[0].source.clip().unwrap()),
            },
            BlendTreeNode {
                position: 4.0,
                clip: Arc::clone(states[1].source.clip().unwrap()),
            },
        ])
        .unwrap(),
    );
    states[0].source = AnimationSource::BlendTree1D {
        tree: Arc::clone(&tree),
        parameter: SPEED,
    };
    states[1].source = AnimationSource::BlendTree1D {
        tree,
        parameter: SPEED,
    };
    states
}

fn composite_graph(edges: Vec<StateTransition>, initial: StateId) -> AnimationController {
    AnimationController::new(Arc::new(
        StateMachine::new(composite_states(), parameters(), edges, initial).unwrap(),
    ))
    .unwrap()
}

fn tree_phase(controller: &AnimationController) -> f64 {
    controller
        .animation()
        .target()
        .tree_runtime()
        .unwrap()
        .phase()
}

#[test]
fn composite_tree_to_clip_freezes_outgoing_parameter_and_advances_phase() {
    let mut controller = composite_graph(
        vec![edge(
            IDLE,
            ACTION,
            10,
            500,
            vec![Condition::Trigger(REQUEST)],
        )],
        IDLE,
    );
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    controller.advance(Duration::from_millis(250)).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(4.0))
        .unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::from_millis(125)).unwrap();
    let source = controller
        .animation()
        .source_runtime()
        .unwrap()
        .tree_runtime()
        .unwrap();
    assert_eq!(source.parameter(), 2.0);
    assert_eq!(source.phase(), 0.375);
    assert_eq!(
        controller.animation().target().player().unwrap().time(),
        0.125
    );
    assert_eq!(controller.animation().progress(), 0.25);
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(false)
    );
}

#[test]
fn composite_once_returns_to_tree_with_current_parameter() {
    let mut controller = composite_graph(
        vec![edge(ACTION, IDLE, 10, 250, vec![Condition::ClipFinished])],
        ACTION,
    );
    controller.advance(Duration::from_secs(1)).unwrap();
    assert!(controller.animation().target().is_finished());
    controller
        .set_parameter(SPEED, ParameterValue::Float(3.0))
        .unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), IDLE);
    assert_eq!(tree_phase(&controller), 0.0);
    assert_eq!(
        controller
            .animation()
            .target()
            .tree_runtime()
            .unwrap()
            .parameter(),
        3.0
    );
    controller.advance(Duration::from_millis(250)).unwrap();
    assert_eq!(tree_phase(&controller), 0.25);
    assert!(!controller.animation().is_transitioning());
    assert!(!controller.animation().target().is_finished());
}

#[test]
fn composite_tree_to_tree_matches_phase_and_keeps_source_independent() {
    let mut transition = edge(IDLE, WALK, 10, 500, vec![moving(true)]);
    transition.config.phase = PhasePolicy::MatchNormalizedPhase;
    let mut controller = composite_graph(vec![transition], IDLE);
    controller
        .set_parameter(SPEED, ParameterValue::Float(1.0))
        .unwrap();
    controller.advance(Duration::from_millis(375)).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(3.0))
        .unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    let before = controller.pose().globals().to_vec();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(tree_phase(&controller), 0.375);
    assert_eq!(controller.pose().globals(), before.as_slice());
    controller.advance(Duration::from_millis(125)).unwrap();
    let source = controller
        .animation()
        .source_runtime()
        .unwrap()
        .tree_runtime()
        .unwrap();
    assert_eq!(source.parameter(), 1.0);
    assert_eq!(source.phase(), 0.5);
    assert_eq!(tree_phase(&controller), 0.5);
    assert_eq!(
        controller
            .animation()
            .target()
            .tree_runtime()
            .unwrap()
            .parameter(),
        3.0
    );
}

#[test]
fn composite_interruption_starts_from_exact_committed_snapshot() {
    let mut controller = composite_graph(
        vec![
            edge(IDLE, WALK, 10, 500, vec![moving(true)]),
            edge(WALK, ACTION, 20, 500, vec![Condition::Trigger(REQUEST)]),
        ],
        IDLE,
    );
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    controller.advance(Duration::from_millis(125)).unwrap();
    let before = controller.clone();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    assert_eq!(controller.state(), ACTION);
    assert!(controller.animation().uses_snapshot());
    assert!(controller.animation().source_runtime().is_none());
    assert!(controller.animation().shares_pose(before.animation()));
    controller.advance(Duration::from_millis(500)).unwrap();
    assert!(!controller.animation().is_transitioning());
}

#[test]
fn composite_zero_source_rate_updates_weights_but_global_zero_freezes() {
    let mut controller = composite_graph(vec![], IDLE);
    controller.set_target_speed(0.0).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    let work = controller
        .advance_candidate(Duration::from_millis(250), None)
        .unwrap();
    assert_eq!(tree_phase(&controller), 0.0);
    assert_eq!(work.samples, 2);
    assert_eq!(work.blends, 1);
    assert_eq!(work.compatibility_checks, 1);
    let before = controller.clone();
    controller.set_speed(0.0).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(4.0))
        .unwrap();
    controller.advance(Duration::from_secs(1)).unwrap();
    assert!(controller.animation().shares_pose(before.animation()));
    assert_eq!(
        controller
            .animation()
            .target()
            .tree_runtime()
            .unwrap()
            .parameter(),
        2.0
    );
}

#[test]
fn composite_failed_entry_preserves_trigger_state_and_pose() {
    let mut states = composite_states();
    let skeleton = Arc::clone(states[0].source.skeleton());
    let negative = clip(
        &skeleton,
        TrackValues::Scale(vec![Vec3::new(-1.0, -1.0, 1.0); 2]),
    );
    let positive = clip(&skeleton, TrackValues::Scale(vec![Vec3::ONE; 2]));
    states[1].source = AnimationSource::BlendTree1D {
        tree: Arc::new(
            BlendTree1D::new(vec![
                BlendTreeNode {
                    position: 0.0,
                    clip: positive,
                },
                BlendTreeNode {
                    position: 4.0,
                    clip: negative,
                },
            ])
            .unwrap(),
        ),
        parameter: SPEED,
    };
    let mut controller = AnimationController::new(Arc::new(
        StateMachine::new(
            states,
            parameters(),
            vec![edge(IDLE, WALK, 10, 500, vec![Condition::Trigger(REQUEST)])],
            IDLE,
        )
        .unwrap(),
    ))
    .unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    controller.set_trigger(REQUEST).unwrap();
    let before = controller.clone();
    assert_eq!(
        controller.advance(Duration::from_millis(125)).unwrap_err(),
        AnimationError::IncompatibleBlendScale { node: 0 }
    );
    assert_eq!(controller.state(), IDLE);
    assert_eq!(
        controller.parameter(REQUEST).unwrap(),
        ParameterValue::Trigger(true)
    );
    assert_eq!(tree_phase(&controller), 0.0);
    assert!(controller.animation().shares_pose(before.animation()));
}

#[test]
fn composite_clamped_parameter_commits_without_resampling_frozen_pose() {
    let mut controller = composite_graph(vec![], IDLE);
    controller.set_target_speed(0.0).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(5.0))
        .unwrap();
    controller.advance(Duration::from_millis(250)).unwrap();
    let before = controller.clone();
    controller
        .set_parameter(SPEED, ParameterValue::Float(6.0))
        .unwrap();
    let work = controller
        .advance_candidate(Duration::from_millis(250), None)
        .unwrap();
    assert_eq!(work.samples, 0);
    assert!(controller.animation().shares_pose(before.animation()));
    assert_eq!(
        controller
            .animation()
            .target()
            .tree_runtime()
            .unwrap()
            .parameter(),
        6.0
    );
}

#[test]
fn composite_transition_shares_tree_pose_without_copying() {
    let mut controller = composite_graph(vec![], IDLE);
    for value in [0.0, 2.0, 4.0] {
        controller
            .set_parameter(SPEED, ParameterValue::Float(value))
            .unwrap();
        controller.advance(Duration::from_millis(125)).unwrap();
        let runtime = controller.animation().target().tree_runtime().unwrap();
        assert!(std::ptr::eq(controller.pose(), runtime.pose()));
    }
}

#[test]
fn composite_fade_counts_cached_tree_and_crossfade_separately() {
    let mut controller = composite_graph(
        vec![edge(
            IDLE,
            ACTION,
            10,
            500,
            vec![Condition::Trigger(REQUEST)],
        )],
        IDLE,
    );
    controller.set_target_speed(0.0).unwrap();
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    controller.advance(Duration::from_millis(125)).unwrap();
    controller.set_trigger(REQUEST).unwrap();
    controller.advance(Duration::ZERO).unwrap();
    let work = controller
        .advance_candidate(Duration::from_millis(125), None)
        .unwrap();
    assert_eq!(work.samples, 1);
    assert_eq!(work.tree_cache_hits, 1);
    assert_eq!(work.tree_blends, 0);
    assert_eq!(work.blends, 1);
}

#[test]
fn composite_entry_counts_tree_creation_once() {
    let mut controller = composite_graph(vec![edge(IDLE, WALK, 10, 500, vec![moving(true)])], IDLE);
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    controller
        .set_parameter(MOVING, ParameterValue::Bool(true))
        .unwrap();
    let work = controller.advance_candidate(Duration::ZERO, None).unwrap();
    assert_eq!(work.samples, 2);
    assert_eq!(work.tree_blends, 1);
    assert_eq!(work.blends, 1);
    assert_eq!(work.tree_cache_hits, 0);
}

#[test]
fn composite_overflow_during_tick_preserves_committed_pose_and_clock() {
    let mut controller = composite_graph(vec![], IDLE);
    controller
        .set_parameter(SPEED, ParameterValue::Float(2.0))
        .unwrap();
    controller.advance(Duration::from_millis(125)).unwrap();
    controller.set_speed(f64::MAX).unwrap();
    let before = controller.clone();
    assert_eq!(
        controller.advance(Duration::from_secs(2)).unwrap_err(),
        AnimationError::InvalidAnimationTime,
    );
    assert_eq!(tree_phase(&controller), tree_phase(&before));
    assert!(controller.animation().shares_pose(before.animation()));
    assert_eq!(controller.state(), before.state());
}
