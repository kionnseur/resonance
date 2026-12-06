param([switch]$Gpu)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "Cargo failed: $args" }
}
try {
    Invoke-Cargo fmt --all
    Invoke-Cargo fmt --all -- --check
    Invoke-Cargo check --locked --workspace --all-targets
    Invoke-Cargo clippy --locked --workspace --all-targets -- -D warnings
    Invoke-Cargo test --locked --workspace
    $tree = & cargo tree --locked -p game_server --edges normal --prefix none --format '{p}'
    if ($LASTEXITCODE -ne 0) { throw 'Server dependency inspection failed' }
    $tree | Write-Output
    if ($tree -match '^(engine_renderer|engine_platform|wgpu(?:-[\w-]+)?|winit|naga|image|gltf(?:-[\w-]+)?)\s') {
        throw 'Unexpected graphical dependency in game_server'
    }
    if ($Gpu) {
        Invoke-Cargo test --locked -p engine_renderer -- --ignored --test-threads=1
    }
    Write-Output 'Chapter 10 validation passed for the requested checks.'
} finally {
    Pop-Location
}
