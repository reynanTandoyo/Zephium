# Fork-owned (phase build_cmd). Builds the Zephium Custom installer, never the
# official identity (CLAUDE.md section 5). Checks free disk first (LES-019) and
# removes only regenerable caches when it is low. Lines that name a secret are
# dropped from the output, because the desktop build script prints one.
$ErrorActionPreference = "Stop"
$root = (git rev-parse --show-toplevel).Trim()
Set-Location $root

$freeGb = [math]::Round((Get-PSDrive C).Free / 1GB)
Write-Output "phase-build: C: has $freeGb GB free."
if ($freeGb -lt 50) {
  Write-Output "phase-build: under 50 GB; removing target\debug and worktree target folders (caches only)."
  if (Test-Path target\debug) { Remove-Item -Recurse -Force target\debug }
  Get-ChildItem .claude\worktrees -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName "target" } |
    Where-Object { Test-Path $_ } |
    ForEach-Object { Remove-Item -Recurse -Force $_ }
  $freeGb = [math]::Round((Get-PSDrive C).Free / 1GB)
  Write-Output "phase-build: now $freeGb GB free."
}

# T-1191: upstream's release profile compiles each crate as one unit, which keeps
# one core busy for minutes on the largest crates. Those five are split here, for
# this build only; Cargo.toml and every other crate stay as upstream has them.
# ZEPHIUM_BUILD_UNITS sets another number for a measurement.
$units = 8
if ($env:ZEPHIUM_BUILD_UNITS) { $units = [int]$env:ZEPHIUM_BUILD_UNITS }
$crates = "zephium-desktop", "zephium-app", "zephium-engine", "zephium-agentic", "zephium-work-composition"
New-Item -ItemType Directory -Force "target\phase-build" | Out-Null
$config = (Join-Path $root "target/phase-build/cargo.toml").Replace("\", "/")
Set-Content -Path $config -Value ($crates | ForEach-Object { "[profile.release.package.$_]`ncodegen-units = $units`n" })
Write-Output "phase-build: $($crates.Count) largest crates in $units units each."

$started = Get-Date
cmd /c "pnpm build:custom -- --config `"$config`" 2>&1" | ForEach-Object { if ($_ -notmatch 'SECRET') { $_ } }
$code = $LASTEXITCODE
if ($code -ne 0) {
  Write-Output "phase-build: FAILED exit $code"
  exit $code
}
$installer = Get-ChildItem "target\release\bundle\nsis" -Filter "Zephium Custom_*_x64-setup.exe" -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $installer -or $installer.LastWriteTime -lt $started) {
  Write-Output "phase-build: FAILED - no new Zephium Custom installer was written."
  exit 1
}
Write-Output ("phase-build: ok - {0} ({1:N2} MiB)" -f $installer.Name, ($installer.Length / 1MB))
exit 0
