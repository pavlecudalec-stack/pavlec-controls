param(
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

# Strictly keep Rust build artifacts on D:
$env:CARGO_TARGET_DIR = Join-Path $root 'target'

Write-Host '=== 1. Verifying payload/ SHA-256 ===' -ForegroundColor Cyan
$sumsFile = Join-Path $root 'payload\SHA256SUMS.txt'
foreach ($line in Get-Content $sumsFile) {
    if ([string]::IsNullOrWhiteSpace($line)) { continue }
    $parts = $line -split '\s+', 2
    $expected = $parts[0].Trim().ToLowerInvariant()
    $rel = $parts[1].Trim()
    $full = Join-Path (Join-Path $root 'payload') $rel
    $actual = (Get-FileHash -Algorithm SHA256 -Path $full).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "Payload SHA-256 mismatch for ${rel}: got $actual, expected $expected"
    }
    Write-Host "  OK  $rel"
}

Write-Host '=== 2. Building frontend (tsc + vite) ===' -ForegroundColor Cyan
pnpm run build
if ($LASTEXITCODE -ne 0) { throw "Frontend build failed with exit code $LASTEXITCODE" }

Push-Location (Join-Path $root 'src-tauri')
try {
    if (-not $SkipTests) {
        Write-Host '=== 3. Running Rust unit tests ===' -ForegroundColor Cyan
        cargo test
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }
    }

    Write-Host '=== 4. Building portable release binary ===' -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$exeSrc = Join-Path $env:CARGO_TARGET_DIR 'release\pavlec-controls.exe'
if (-not (Test-Path $exeSrc)) {
    throw "Release binary not found at $exeSrc"
}

$outDir = Join-Path $root 'release'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$exeDst = Join-Path $outDir 'PAVLEC_Controls.exe'
Copy-Item $exeSrc $exeDst -Force
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $outDir 'LICENSE') -Force
Copy-Item (Join-Path $root 'THIRD-PARTY.md') (Join-Path $outDir 'THIRD-PARTY.md') -Force
Copy-Item (Join-Path $root 'README.txt') (Join-Path $outDir 'README.txt') -Force

$hash = (Get-FileHash -Algorithm SHA256 -Path $exeDst).Hash.ToLowerInvariant()
$sizeMb = [Math]::Round((Get-Item $exeDst).Length / 1MB, 2)
$sumLine = "$hash  PAVLEC_Controls.exe"
[System.IO.File]::WriteAllLines((Join-Path $outDir 'SHA256SUMS.txt'), @($sumLine), [System.Text.UTF8Encoding]::new($false))

Write-Host ''
Write-Host '=== Build Complete ===' -ForegroundColor Green
Write-Host "  Binary : $exeDst ($sizeMb MB)"
Write-Host "  SHA256 : $hash"
Write-Host "  Sums   : $(Join-Path $outDir 'SHA256SUMS.txt')"
