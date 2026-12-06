//! CPU-only synthetic benchmark using the production frustum classifiers.
use engine_renderer::{Frustum, Visibility};
use glam::camera;
use std::{hint::black_box, time::Instant};

#[derive(Clone, Copy)]
struct Bounds {
    center: [f64; 3],
    min: [f64; 3],
    max: [f64; 3],
    radius: f64,
}

impl Bounds {
    fn new(center: [f64; 3], half: f64) -> Self {
        Self {
            center,
            min: center.map(|v| v - half),
            max: center.map(|v| v + half),
            radius: half * 3.0_f64.sqrt(),
        }
    }

    fn classify(&self, frustum: &Frustum) -> Visibility {
        frustum.classify_aabb(self.min, self.max)
    }

    fn sphere(&self, frustum: &Frustum) -> Visibility {
        frustum.classify_sphere(self.center, self.radius)
    }
}

struct Group {
    bounds: Bounds,
    leaves: Vec<Bounds>,
}

#[derive(Clone, Copy, Debug)]
enum Mode {
    Disabled,
    Sphere,
    Aabb,
    Hierarchical,
}

fn select<'a>(groups: &'a [Group], frustum: &Frustum, mode: Mode) -> (Vec<&'a Bounds>, usize) {
    let mut selected = Vec::new();
    let mut tests = 0;
    for group in groups {
        if matches!(mode, Mode::Disabled) {
            selected.extend(&group.leaves);
            continue;
        }
        if matches!(mode, Mode::Hierarchical) {
            tests += 1;
            match group.bounds.classify(frustum) {
                Visibility::Outside => continue,
                Visibility::Inside => {
                    selected.extend(&group.leaves);
                    continue;
                }
                Visibility::Intersecting => {}
            }
        }
        for leaf in &group.leaves {
            tests += 1;
            let visibility = if matches!(mode, Mode::Sphere) {
                leaf.sphere(frustum)
            } else {
                leaf.classify(frustum)
            };
            if visibility != Visibility::Outside {
                selected.push(leaf);
            }
        }
    }
    (selected, tests)
}

fn main() {
    let frustum = Frustum::from_view_projection(camera::rh::proj::directx::perspective(
        60.0_f32.to_radians(),
        16.0 / 9.0,
        0.1,
        100.0,
    ))
    .expect("valid benchmark projection");
    for spacing in [2.0, 8.0, 20.0] {
        let groups: Vec<_> = (0..1000)
            .map(|i| {
                let center = [
                    f64::from(i % 20) * spacing - 10.0 * spacing,
                    f64::from((i / 20) % 5) * spacing - 2.0 * spacing,
                    -(f64::from(i / 100) + 1.0) * spacing,
                ];
                let leaves = (0..32)
                    .map(|j| {
                        Bounds::new(
                            [
                                center[0] + f64::from(j % 4) - 1.5,
                                center[1] + f64::from((j / 4) % 4) - 1.5,
                                center[2] + f64::from(j / 16) - 0.5,
                            ],
                            0.4,
                        )
                    })
                    .collect();
                Group {
                    bounds: Bounds::new(center, 1.9),
                    leaves,
                }
            })
            .collect();
        println!("spacing={spacing} | 32000 candidates");
        for mode in [Mode::Disabled, Mode::Sphere, Mode::Aabb, Mode::Hierarchical] {
            for _ in 0..10 {
                black_box(select(black_box(&groups), black_box(&frustum), mode));
            }
            let mut samples = Vec::with_capacity(100);
            let mut counts = (0, 0);
            for _ in 0..100 {
                let start = Instant::now();
                let (selected, tests) =
                    black_box(select(black_box(&groups), black_box(&frustum), mode));
                counts = (selected.len(), tests);
                drop(selected);
                samples.push(start.elapsed());
            }
            samples.sort_unstable();
            println!(
                "{mode:?}: selected={} tests={} median={:.3} ms p95={:.3} ms",
                counts.0,
                counts.1,
                (samples[49].as_secs_f64() + samples[50].as_secs_f64()) * 500.0,
                samples[94].as_secs_f64() * 1000.0,
            );
        }
    }
}
