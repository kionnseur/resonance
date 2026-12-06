# Chapter 8.B — Frustum geometry

The existing camera uses right-handed view coordinates and a finite DirectX-style
perspective projection (zero-to-one depth). For a world point `p = (x,y,z,1)`,
`clip = (projection * view) * p`.

With mathematical rows `r0..r3` of the view-projection matrix, inward-facing
world-space plane coefficients follow from the homogeneous clipping inequalities:

| Plane | Clip inequality | Coefficients |
| --- | --- | --- |
| Left | x + w >= 0 | r3 + r0 |
| Right | w - x >= 0 | r3 - r0 |
| Bottom | y + w >= 0 | r3 + r1 |
| Top | w - y >= 0 | r3 - r1 |
| Near | z >= 0 | r2 |
| Far | w - z >= 0 | r3 - r2 |

`frustum.rs` reconstructs rows from glam's column storage, promotes matrix
coefficients to f64 before arithmetic, and normalizes all four plane coefficients.
A positive signed distance means the point is on the inward side of a plane.
Normal scaling avoids overflow and underflow while computing its length.

`Frustum::from_view_projection` expects a valid finite camera matrix. It rejects
non-finite coefficients and degenerate/unrepresentable planes; it is not a general
matrix or convex-volume validator. An infinite-far projection may have a degenerate
far plane and is not supported. Future visibility integration must fall back to
submitting candidates when extraction fails. Classification tolerances and invalid
bounds handling belong to chapter 8.C.

`Plane` and `Frustum` are exported CPU geometry utilities in engine_renderer so
that the intermediate chapter has no unused private API. No render loop or ECS
behavior, dependency manifests, lockfile, or existing tests are changed.

Rust compilation and formatting are not verified in the authoring environment.
New Rust tests are intentionally deferred to chapter 8.I.
