# Chapter 8.I — Validation

Run from the repository root in PowerShell:

```powershell
.\scripts\validate-chapter8.ps1
.\scripts\validate-chapter8.ps1 -Gpu -Benchmark
```

The script formats the workspace, checks all targets, runs Clippy with warnings denied, runs CPU tests and inspects the server dependency tree. Optional GPU tests require a compatible adapter; the benchmark uses release mode.

New CPU tests cover plane normalization, invalid coefficients/matrices, canonical wgpu depth and six boundaries, sphere and AABB tangency, camera clipping consistency, aggregate containment, affine shear and visibility statistics. The simulation test covers 900 roots, 45 animated roots and independent unloading. The GPU test uses the production selection helper, mesh pipeline, and a 64x64 offscreen color target; it compares complete pixel buffers between all three modes before and after moving a composite model. It also checks aggregate cache publication and preservation after a rejected pose. This does not exercise the window surface or prove correctness for all extreme f32 transforms.

Manual smoke check: run game_client in release mode, press C to load the performance scene, cycle modes with V, compare the rendered scene and console counts, turn the camera, unload with C. Keep camera stationary for comparisons; animations continue independently. No performance threshold is asserted.

Validation status at packaging: archive integrity and static server dependency closure checked. Rust tools and a verified GPU execution environment were unavailable; Rust formatting, compilation, Clippy, tests and benchmark remain unexecuted. The added source may require formatting or compilation fixes on the target machine.
