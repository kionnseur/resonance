# Chapter 8.E — Frustum culling integration

The renderer builds a transient `Vec<&RenderObject>` after acquiring a surface
texture and computing the same camera view-projection matrix used for uniforms.
The existing iterator covers legacy objects and all model-instance primitives.
The selection preserves their iteration order.

Culling is enabled by default in both constructors. The public methods
`set_frustum_culling_enabled(bool)` and `frustum_culling_enabled()` allow A/B
comparison without changing scene ownership. When disabled or when extraction
returns None, every candidate is selected. Missing bounds are retained; only
`Visibility::Outside` from the cached world AABB is rejected. The classifier's
numeric tolerance is heuristic rather than a universal GPU error bound.

The same list supplies transformation uploads and indexed draw calls. Shared
lighting, clears, submission, presentation and surface recovery remain intact,
even for an empty list. References are released before surface reconfiguration.
No ECS entities, model registrations, instances, materials or meshes are removed.
No dependencies change. Hierarchical selection and counters are deferred to 8.F
and 8.G respectively. The transient vector may allocate per frame; measure before
introducing a persistent index buffer or a more elaborate abstraction.

The current WGSL shader computes clip coordinates using the precomputed f32 MVP;
CPU world bounds and frustum extraction use f64 arithmetic on f32 matrices.
Extreme cancellation can differ from GPU results; the existing tolerance is not
a formal bound for arbitrary transforms. Disable culling for diagnosis if needed.

Validation: static inspection only; new Rust tests are deferred to 8.I.
