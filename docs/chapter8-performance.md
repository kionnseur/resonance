# Chapter 8.G — Visibility statistics and performance

`RenderStats` retains the historical attempt counters. `VisibilityStats` records
work for presented frames only. `last_visibility()` is the last presented frame
since reset; skipped and failed attempts do not replace it. `visibility_totals()`
accumulates counts and selection duration; `visibility_frames()` is its denominator.
The existing five-second client report resets both families of statistics.

Candidates are counted using instance slice lengths, not a walk through every leaf.
Primitive and aggregate tests count actual classifier calls, not individual plane
checks. Missing bounds are not counted as classifier calls. Aggregate accepted and
rejected counts refer to primitives, not models. Draw and upload counts refer to
main-pass indexed draws and object transform writes, excluding shared lighting.
Selection duration includes frustum extraction, candidate counting, instrumentation
and list construction, even when culling is disabled. It excludes view-projection
construction, uniform writes, draw recording, submission and presentation.
Total CPU render time includes surface handling and may include waiting; it is not
GPU execution time. No timestamp queries are introduced.

Run from the workspace root:

```powershell
cargo run -p engine_renderer --release --example culling_benchmark
```

The synthetic benchmark uses the real production sphere/AABB classifiers and a
separate CPU-only selection loop modeled on the renderer. It creates 1,000 groups
of 32 cubes with precomputed bounds, varies spacing, and compares disabled, sphere,
AABB and hierarchical modes. Ten warmups and 100 measured iterations per mode;
median and nearest-rank p95 include list construction and destruction, but not
scene generation or frustum extraction. No GPU device or window is created.
The sphere encloses each cube and may select a different number of candidates.
The benchmark is not an end-to-end render benchmark; compare actual renderer
reports using the same camera and scene in 8.H. The list allocation is included,
not isolated; a reusable list is deferred pending measurements. No results have
been measured in the authoring environment. Tests are deferred to 8.I.
