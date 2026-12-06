# Chapter 8.C — Conservative visibility

The existing normalized inward-facing planes classify world-space points, spheres and AABBs. `Outside` is the only result that permits rejection. `Intersecting` includes boundary and uncertain cases, not necessarily a geometric intersection. Invalid inputs return `Intersecting`.

For spheres, the signed distance interval is `[s-r, s+r]`. For AABBs, select minimum and maximum support corners independently on each axis using the plane normal sign. This is equivalent to the center/projected-radius method in exact arithmetic, without computing a center or extents. A single separating frustum plane allows early rejection; otherwise all planes must classify Inside to return Inside.

Tolerance: 1e-5 world units plus 32 * f32::EPSILON times a coordinate magnitude estimate. This is a conservative heuristic for ordinary finite scene coordinates, not a proven bound for every GPU operation, arbitrary ill-conditioned matrices or extreme affine cancellation. Bounds must conservatively contain the geometry. Later integration should retain candidates on unavailable bounds.

Public methods accept the existing bound components without exposing private Aabb or BoundingSphere types. No render loop, dependencies or existing tests changed. New Rust tests are deferred to 8.I.
