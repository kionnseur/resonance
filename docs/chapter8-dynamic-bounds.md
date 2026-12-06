# Chapter 8.D — Dynamic world bounds

Mesh bounds remain immutable and shared. Each RenderObject caches its own world
MeshBounds, computed from the exact model matrix at construction or whenever that
matrix changes. The legacy TRS field is private; all current mutation paths use
set_affine_matrix. A normal-matrix-only change does not invalidate bounds.

The existing affine AABB and conservative sphere algorithms are preserved.
ModelInstance stores an aggregate world AABB, built by union of all primitive
AABBs. Empty instances and instances with any unavailable primitive bounds have
no aggregate; never cull them solely on an incomplete aggregate.

Root and node pose changes validate all candidate matrices before publishing.
Unchanged primitive matrices reuse cached bounds. If any primitive matrix changes,
the aggregate is rebuilt from all cached primitive AABBs (including when it shrinks).
Camera changes do not invalidate world bounds. Aggregate rebuilding is O(P) for P
primitives in a changed instance; no subtree acceleration is introduced yet.

Renderer::model_bounds_counts reports complete aggregates and total instances.
No change to draw selection, resource sharing, dependencies or extraction occurs.
New tests are deferred to chapter 8.I. Rust compilation has not been verified.
