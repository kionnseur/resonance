# Chapter 11 — Directional shadows: validation

This chapter adds one orthographic directional shadow map. Shadows start disabled.
Run from the workspace root on Windows:

```powershell
.\scripts\validate-chapter11.ps1
.\scripts\validate-chapter11.ps1 -Gpu
cargo run -p game_client
```

The script formats the workspace, checks the locked dependency graph, runs Clippy
with warnings denied and the CPU tests, and rejects graphical dependencies in
`game_server`. With `-Gpu`, it also runs the opt-in renderer tests serially.
A compatible graphics adapter is required for the GPU tests. These commands have
not been executed in the archive creation environment.

## Interactive checks

- G: spawn/despawn a client-only composite demo (floor, cube, sphere, cylinder,
  tall caster). Spawning resets the development camera to an elevated overview
  and requests shadows. The simulation scenes and player are preserved.
- H: enable/disable shadows independently of the demo.
- M: show/hide the actual depth texture when shadows are enabled. Near is dark,
  far is light. The map is stretched to the window; the debug pass still runs
  after the main pass and is not suitable for normal-render timing comparisons.
- J: cycle hard and PCF 3x3 filtering.
- K: cycle independent light culling (disabled, individual, hierarchical).
- N: toggle independent shadow LOD.
- B: compare classic and instanced submission (both passes use this request).
- C: toggle the 900-beacon stress scene; V and L control the main pass only.
- Mouse and arrows: orient and move the development camera. Space / left Ctrl:
  move vertically. Tab resets the camera. Enter toggles the original simulation demo.

Look for consistent shadows as the camera moves, including shadows cast by the
right-hand tall object when it leaves the camera view. Window aspect ratio and
camera pose affect whether the object is actually outside the camera frustum.
Toggle K to compare the light culling modes. Toggle N on the stress scene to
compare submitted geometry. The simple shadow demo uses single-level meshes.
Toggle J at a shadow edge. Disable H and ensure the main lighting remains intact.
Resize/minimize/restore the window and toggle M; the shadow map should not be
reallocated merely because the window size changes. Removing the demo does not
disable shadows automatically.

The five-second console reports separate shadow visibility, LOD and submission
statistics. Times are CPU wall-clock intervals, not GPU timings. Bytes are
scheduled buffer writes, not physical GPU traffic. Map viewing adds its own draw
and recording time. Active-frame averages exclude disabled frames, and skipped
frames preserve the last presented measurement.

## Coverage and limitations

`chapter11_tests.rs` includes CPU camera, validation, frustum, projection, bias,
statistics and shader validation cases; two opt-in GPU cases cover LOD history,
mesh-only batching, depth map resize, a sheared offscreen caster, hard/PCF,
classic/instanced pixels, empty-map clearing, and debug pipeline recording.
Existing shader layout and offscreen tests remain part of the validation suite.
The debug shader is exercised but its output pixels are not independently
asserted. Hardware timing, driver compatibility, and visual tuning of default
bias are not established by this archive. There are no cascades, transparent
casters, dynamic light-volume fitting, or GPU timestamp measurements.
