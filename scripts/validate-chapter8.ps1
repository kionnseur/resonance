param([switch]$Gpu, [switch]$Benchmark)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "Cargo failed: $args" }
}
Invoke-Cargo fmt --all
Invoke-Cargo fmt --all -- --check
Invoke-Cargo check --workspace --all-targets
Invoke-Cargo clippy --workspace --all-targets -- -D warnings
Invoke-Cargo test --workspace
$tree = & cargo tree -p game_server --edges normal --prefix none --format '{p}'
if ($LASTEXITCODE -ne 0) { throw 'Server dependency inspection failed' }
$tree | Write-Output
if ($tree -match '^(engine_renderer|engine_platform|wgpu(?:-[\w-]+)?|winit|naga|image|gltf(?:-[\w-]+)?)\s') {
    throw 'Unexpected graphical dependency in game_server'
}
if ($Gpu) {
    Invoke-Cargo test -p engine_renderer -- --ignored --test-threads=1
}
if ($Benchmark) {
    Invoke-Cargo run -p engine_renderer --release --example culling_benchmark
}
