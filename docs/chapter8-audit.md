# Chapter 8.A — Frustum culling architecture audit

## Baseline

Inspected `resonance(8).zip`: six workspace crates, Rust edition 2024,
resolver 3. Locked versions: hecs 0.11.2, winit 0.30.13, wgpu 31.0.1,
naga 31.0.1, glam 0.34.3, pollster 1.0.3, image 0.25.10, gltf 1.4.1,
bytemuck 1.25.2 (derive enabled). No dependency changes are needed.
The server lockfile dependency closure contains game_server, game_simulation,
engine_core, glam, hecs, hashbrown, foldhash and spin; no graphics crates.

## Existing data flow

- `engine_core/src/representation.rs`: extract all entities with ModelAppearance
  and GlobalTransform. This is a complete renderable snapshot, not visibility.
- `game_client/src/render_extraction.rs`: reconcile persistent renderer instances;
  skip unchanged roots; remove instances absent from the complete snapshot.
- `engine_renderer/src/model.rs`: parent-first affine node matrices, independent
  instance poses, shared Arc meshes and materials. Invalid, singular or mirrored
  transforms are rejected by checked_normal_matrix.
- `engine_renderer/src/render_object.rs`: world_bounds uses the same model matrix
  as update_uniform, including the affine override. Bounds are computed on demand.
- `engine_renderer/src/bounds.rs`: f64 AABB and sphere, local mesh bounds;
  world AABB uses absolute linear matrix times half-extents; sphere uses a
  conservative spectral bound from the maximum absolute row sum of A^T A.
- `engine_renderer/src/renderer.rs`: render_objects chains legacy objects and
  all model instance primitives. render_internal currently uploads every object's
  uniforms and then iterates again to draw all objects.
- `engine_renderer/src/stats.rs`: attempt/presentation/error/time counters only.

## Matrix contract

Right-handed view, forward -Z by default; vertical FOV 60 degrees, near 0.1,
far 100. Camera uses glam camera::rh::proj::directx::perspective. Column-vector
multiplication: clip = P * V * M * local. Uniform matrices use column arrays.
World frustum comes from VP = P * V. Clip inequalities: -w <= x <= w,
-w <= y <= w, 0 <= z <= w. With VP rows r0 through r3, inward plane
coefficients are r3+r0, r3-r0, r3+r1, r3-r1, r2, r3-r2.
Normalize plane normals and offsets together; do not treat columns as rows.

## Implementation plan

8.B: introduce CPU plane/frustum geometry in engine_renderer, with explicit
invalid input handling. Avoid unused private production APIs under strict Clippy;
choose public CPU geometry or integrate only when used.
8.C: conservative point/sphere/AABB classification with numerical tolerances.
Invalid frusta or unavailable bounds must retain candidates at integration.
8.D: cache world bounds by actual affine matrix; aggregate model AABBs. Do not
assume root changes are the only invalidation source: internal poses also change.
8.E: select candidates after computing VP and before object uniform uploads;
reuse the same selection for uniforms and draws. Keep persistent instances,
shared resources, full extraction and simulation unchanged. Camera changes alone
can require new MVP uploads even when model matrices are unchanged.
8.F: reject whole model instances by conservative aggregate bounds, then test
individual primitives when necessary. Do not assume ECS parent links form a BVH.
8.G: separate candidate/submitted/culled/draw counters and culling CPU cost from
existing presentation counters; compare enabled/disabled paths.
8.H: shared-resource demo using existing camera controls and a culling toggle.
8.I: CPU/GPU tests, strict workspace validation and server dependency check.
8.J: standalone offline interactive book.

## Validation and limitations

ZIP integrity checked; manifests and lockfile parsed/inspected; source paths and
call sites inspected. Cargo, rustc and rustfmt are unavailable in this environment.
No compilation, Clippy, Rust tests, GPU execution or runtime measurements performed.
Existing chapter 7 validation notes also report unconfirmed compilation.
No HTML book was present in the input archive. Preserve existing source behavior
in 8.A; only this audit and a misleading representation module comment change.
