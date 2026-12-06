# Chapter 8.F — Hierarchical visibility

The render list now supports three configurations: no culling, per-primitive
AABB culling, and aggregate model AABB culling (default). The existing master
switch overrides the hierarchical switch. Legacy render objects always use
individual tests when culling is active. Empty and single-primitive instances
skip aggregate tests.

For a complete aggregate, Outside rejects the entire instance, Inside appends
all its objects, and Intersecting falls back to individual tests. A missing
aggregate also falls back to individual tests, retaining leaves with missing
bounds. The order of selected objects is unchanged. The render list still
borrows scene objects and is shared by uniform updates and draw submission.
Neither ECS extraction nor the lifetime of instances or GPU resources changes.

## Numerical consistency

AABB tolerance now uses abs(offset) + sum(max(abs(min[i]), abs(max[i])))
instead of the maximum scale of the two plane-extreme corners. This scale is
monotone under box containment, which is essential for hierarchical rejection
relative to individual tests. In exact arithmetic, a parent rejection implies
leaf rejection and a parent acceptance implies leaf acceptance. Floating-point
rounding and GPU MVP computation still require validation (8.I); this margin
is not a universal numerical proof. The change can retain additional objects
near boundaries. A parent classified Intersecting does not prove intersection.

## Scope

This is a two-level hierarchy (instance and primitive), not a recursive glTF
node tree, ECS scene graph, BVH or octree. No plane masks are introduced yet:
there are only six planes and two levels, so measure before adding complexity.
The model aggregate cache from 8.D is reused without extra allocation or
maintenance. For M multi-primitive instances with K leaves each, all intersecting
costs M*(K+1) tests; all accepted or rejected costs M instead of M*K. Missing
aggregates skip their aggregate test. Single-primitive instances do not pay an
extra classification.

## Validation

CPU/GPU tests remain scheduled for 8.I, including flat-vs-hierarchical selection,
missing bounds, parent containment/tolerance, affine updates, and order. The
archive was checked statically; Rust tooling was unavailable, so compilation,
formatting, clippy and tests have not been run.
