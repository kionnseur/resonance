# Chapter 8.H — Integrated culling demonstration

Run `cargo run -p game_client --release` from the workspace root.
The original dynamic demo remains enabled at startup. Press C in exploration
mode to load/unload a separate CPU-only scene containing 900 composite
instances (30 x 30, four world units apart, y = -0.5). Every twentieth root
moves and rotates in simulation time: 45 dynamic and 855 static instances.
All use DEMO_MODEL, already registered by the client; each has three render
objects from demo_composite.glb. No new GPU asset is required.

- C: load/unload the performance scene.
- V: cycle hierarchical -> disabled -> per-primitive -> hierarchical.
- Mouse: look; arrows: camera translation; Space/Ctrl: vertical motion;
  Shift: faster camera; Tab: reset camera.
- Enter/E/F: original demo controls; P: phone/exploration.

Keep the camera stationary for at least one five-second reporting interval per
mode. C and V reset renderer counters and the reporting timer. The first
interval after loading may include creation costs outside the renderer timer;
use later intervals for comparison. The simulation continues to animate roots,
so comparisons are not exact frozen-scene benchmarks. Use the chapter 8.G
synthetic benchmark for repeatable geometric comparisons.

With only the stress scene and persistent player, expect 2701 candidate render
objects; with the original four composite instances also present, expect 2713
before a satellite is added. These are structural counts, not measured FPS.
The disabled mode should select all candidates and perform zero classifications.
Compare the individual and hierarchical modes, including aggregate test counts.
Turn the camera around and compare visually: switching culling should not remove
actually visible geometry. Unloading the stress scene must preserve the player
and original demo. Do not equate selected objects with visible pixels.

No new dependencies. The server remains GPU-independent. New automated tests
are deferred to 8.I. Rust compilation and GPU execution have not been verified
in the archive creation environment.
