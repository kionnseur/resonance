# Chapter 7 — Validation

The historical integration suite (40 tests) was moved unchanged from
`crates/game_simulation/src/tests/simulation.rs` to `crates/game_simulation/tests/simulation.rs`.
Cargo discovers integration tests in the package-level `tests` directory.

New regression tests:
- `engine_core/tests/scene_graph.rs`: affine validation and inverse, reparenting,
  cycle rejection, cache reuse and repair, transactional propagation on invalid
  graphs or transforms, 4096-node hierarchy, destruction and orphan repair,
  scene boundaries, extraction, affine-preserving movement.
- `game_simulation/tests/dynamic_scene.rs`: dynamic scene lifecycle and animation.
- `game_client/src/game.rs`: demo key transitions without creating a GPU device.
- `engine_renderer/src/gpu_resource_tests.rs`: persistent bindings, mesh sharing,
  independent poses, bounds, rejection of invalid poses and model lifetime.

Run from the workspace with a compatible Rust toolchain:

```powershell
cargo fmt --all
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p engine_renderer -- --ignored --test-threads=1
cargo tree -p game_server
```

Alternatively run `./scripts/validate-chapter7.ps1 -Gpu` in PowerShell (omit
`-Gpu` on a headless machine). The script formats sources, checks compilation,
Clippy, tests, and checks the server's normal dependency tree.

Validation status at packaging: archive integrity and TOML parsing verified;
server dependency closure inspected from Cargo.lock. Cargo, rustc and rustfmt
were unavailable in the packaging environment. No Rust tests or GPU tests were
executed. Format the workspace before committing. GPU test requires a compatible
adapter. The GPU test covers ModelInstance rather than a window-backed Renderer;
full visual demonstration and interpolation remain outside automated coverage.
