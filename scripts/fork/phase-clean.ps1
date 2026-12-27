# Fork-owned (phase clean_cmd, T-1274). `phase finish` runs it only when the compile
# cache is above max_build_cache_gb of phase.toml. Incremental data is almost half of
# the cache and only helps the crates changed last, so it goes first; the compiled
# crates stay. The rest of the dev cache goes only when that was not enough.
# Everything here is made again by the next compile.
$ErrorActionPreference = "Stop"
$root = (git rev-parse --show-toplevel).Trim()
Set-Location $root

# A little under the 40 GB of phase.toml, because phase measures again itself.
$keepGb = 38

function Get-TargetGb {
  $options = [IO.EnumerationOptions]::new()
  $options.RecurseSubdirectories = $true
  $options.IgnoreInaccessible = $true
  $options.AttributesToSkip = [IO.FileAttributes]::ReparsePoint
  $bytes = 0L
  foreach ($file in [IO.DirectoryInfo]::new((Join-Path $root "target")).EnumerateFiles("*", $options)) {
    $bytes += $file.Length
  }
  [math]::Round($bytes / 1e9, 1)
}

if (-not (Test-Path target)) {
  Write-Output "phase-clean: there is no compile cache."
  exit 0
}
Write-Output "phase-clean: the compile cache has $(Get-TargetGb) GB."
if (Test-Path target\debug\incremental) {
  Remove-Item -Recurse -Force target\debug\incremental
}
$size = Get-TargetGb
Write-Output "phase-clean: $size GB without incremental data."
if ($size -gt $keepGb) {
  Write-Output "phase-clean: still over $keepGb GB; removing the whole dev cache."
  cargo clean --profile dev
  exit $LASTEXITCODE
}
exit 0
