# Chapter 10 validation — discrete geometry LOD

Run from the workspace with PowerShell:

```powershell
.\scripts\validate-chapter10.ps1
.\scripts\validate-chapter10.ps1 -Gpu
```

The script formats the workspace, checks all targets, runs Clippy with warnings
as errors, runs workspace CPU tests and checks the server's normal dependency
tree. The optional GPU stage runs ignored renderer tests serially. Cargo uses
the locked dependency graph. Formatting modifies source files.

## Regression coverage

`chapter10_tests.rs` covers threshold validation, nominal first selection,
hysteresis, multiple transitions, invalid projection, independent histories,
projection with actual camera orientation, FOV and viewport changes, near-plane
and invalid inputs, affine common bounds, procedural triangle counts, weighted
statistics, and reset behavior. Two ignored GPU tests cover actual shared
composite meshes, resource lifetime, bounds and persistent state, culling before
selection, forced reference geometry, refinement, batch identities, and
comparison of offscreen reference and instanced rendering with mixed LODs.
The existing offscreen tests still use their reference-level wrapper.

## Manual checks

Use `cargo run -p game_client --release`. Load the performance scene with C,
then toggle L while keeping the camera stable. Verify that LOD distribution sums
to selected primitives, reference and submitted indices match when LOD is off,
and the reference count reflects the same visible list. Toggle B and V and
check consistent geometry selection for unchanged visibility and camera state.
Move through the thresholds, return with Tab, and unload/reload the scene.
See `chapter10-performance.md` for the measurement protocol.

## Status and scope

No Cargo, rustfmt, Clippy, GPU tests, or runtime benchmarks were executed in the
archive preparation environment. These are proposed regression tests, not
reported passing results. The runtime uses projected bounding-box size, not
geometric screen-space error. Visual calibration and actual CPU/GPU timings
require a local run. GPU tests compare the submission paths offscreen; they do
not force a real surface or instance-buffer allocation failure.
