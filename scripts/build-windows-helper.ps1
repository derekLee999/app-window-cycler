$ErrorActionPreference = "Stop"

$repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$manifestPath = Join-Path $repoRoot "native\windows-helper\Cargo.toml"
$builtBinaryPath = Join-Path $repoRoot "native\windows-helper\target\release\app-window-cycler-helper.exe"
$assetPath = Join-Path $repoRoot "assets\app-window-cycler.exe"
$checksumPath = Join-Path $repoRoot "native\windows-helper\app-window-cycler.exe.sha256"

foreach ($path in @($manifestPath, $builtBinaryPath, $assetPath, $checksumPath)) {
  if (-not $path.StartsWith($repoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Resolved path escaped the repository: $path"
  }
}

& cargo build --locked --release --manifest-path $manifestPath
if ($LASTEXITCODE -ne 0) {
  throw "The Windows helper build failed with exit code $LASTEXITCODE."
}

Copy-Item -LiteralPath $builtBinaryPath -Destination $assetPath -Force

$hash = (Get-FileHash -LiteralPath $assetPath -Algorithm SHA256).Hash.ToLowerInvariant()
$checksum = "$hash  assets/app-window-cycler.exe`n"
[System.IO.File]::WriteAllText($checksumPath, $checksum, [System.Text.UTF8Encoding]::new($false))

Write-Host "Built assets/app-window-cycler.exe"
Write-Host "SHA-256: $hash"
