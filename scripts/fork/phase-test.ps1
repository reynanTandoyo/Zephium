# Fork-owned (phase test_cmd). Runs only the checks for what the branch changed
# against the target branch (DEC-068): changed crates get fmt, clippy and
# cargo test; changed frame modules get `frame check` plus the unit and component tests
# of those modules and of the modules that import them. Every step runs, every
# failure is listed at the end, and the exit code is 1 if any step failed.
# A step that already passed on the same inputs is skipped (DEC-068 rule 3):
# Rust steps are keyed on the committed Rust sources and lockfile, frame steps
# on the committed frame tree, so after a fix only what it touched runs again.
#
#   pwsh -NoProfile -File scripts/fork/phase-test.ps1 [-Base origin/main] [-Only step,step] [-List]
#
# -Only reruns just the named steps (names as printed in the summary).
# -List prints the steps it would run and runs nothing.
param(
  [string]$Base = "origin/main",
  [string[]]$Only = @(),
  [switch]$List
)
$ErrorActionPreference = "Stop"
$root = (git rev-parse --show-toplevel).Trim()
Set-Location $root

$mergeBase = (git merge-base $Base HEAD).Trim()
$changed = @(git diff --name-only $mergeBase HEAD) + @(git diff --name-only HEAD) |
  Where-Object { $_ } | Sort-Object -Unique
if ($changed.Count -eq 0) {
  Write-Output "phase-test: no change against $Base; nothing to test."
  exit 0
}
Write-Output "phase-test: $($changed.Count) changed files against $Base ($($mergeBase.Substring(0, 9)))."

# --- Rust packages ---------------------------------------------------------
$crates = New-Object System.Collections.Generic.SortedSet[string]
foreach ($file in $changed) {
  $dir = $null
  if ($file -match '^crates/([^/]+)/') { $dir = "crates/$($Matches[1])" }
  elseif ($file -match '^desktop/') { $dir = "desktop" }
  elseif ($file -match '^xtask/') { $dir = "xtask" }
  if ($dir -and (Test-Path "$dir/Cargo.toml")) {
    $name = (Select-String -Path "$dir/Cargo.toml" -Pattern '^name\s*=\s*"([^"]+)"' |
        Select-Object -First 1).Matches[0].Groups[1].Value
    if ($name) { [void]$crates.Add($name) }
  }
}
$rustChanged = @($changed | Where-Object { $_ -match '\.rs$' -or $_ -match 'Cargo\.(toml|lock)$' }).Count -gt 0

# --- Frame modules ---------------------------------------------------------
# A module is the first two levels under frame/src (features/mail, domain/tabs,
# session/tools.svelte). Generated contracts (shared/ipc, shared/i18n) are not
# expanded to their importers: svelte-check in `frame check` covers them.
function Get-ModuleKey([string]$path) {
  if ($path -notmatch '^frame/src/([^/]+)/([^/]+)') { return $null }
  $top = $Matches[1]; $name = $Matches[2]
  if ($name -eq "tests") { return $null }
  $name = $name -replace '\.(ts|svelte)$', ''
  return "$top/$name"
}
$frameChanged = @($changed | Where-Object { $_ -match '^frame/' }).Count -gt 0
$modules = New-Object System.Collections.Generic.SortedSet[string]
foreach ($file in $changed) {
  $key = Get-ModuleKey $file
  if ($key) { [void]$modules.Add($key) }
  # A test file inside a module's tests folder belongs to that module.
  if ($file -match '^frame/src/([^/]+)/([^/]+)/.*tests/') { [void]$modules.Add("$($Matches[1])/$($Matches[2])") }
}
$importers = New-Object System.Collections.Generic.SortedSet[string]
$sources = $null
foreach ($module in @($modules)) {
  if ($module -match '^shared/(ipc|i18n)$') { continue }
  if ($null -eq $sources) {
    $sources = Get-ChildItem frame/src -Recurse -File -Include *.ts, *.svelte |
      Where-Object { $_.FullName -notmatch '\\shared\\i18n\\' }
  }
  $pattern = [regex]::Escape("`$$module") + '(["''/.]|$)'
  foreach ($hit in ($sources | Select-String -Pattern $pattern -List)) {
    $rel = ($hit.Path.Substring($root.Length + 1)) -replace '\\', '/'
    $key = Get-ModuleKey $rel
    if ($key -and $key -ne $module) { [void]$importers.Add($key) }
    if ($rel -match '^frame/src/([^/]+)/([^/]+)/.*tests/') { [void]$importers.Add("$($Matches[1])/$($Matches[2])") }
  }
}
$componentDirs = New-Object System.Collections.Generic.SortedSet[string]
$unitDirs = New-Object System.Collections.Generic.SortedSet[string]
foreach ($module in (@($modules) + @($importers))) {
  $dir = "frame/src/$module"
  if (-not (Test-Path $dir -PathType Container)) { continue }
  $tests = @(Get-ChildItem $dir -Recurse -File -Filter *.test.ts)
  if ($tests | Where-Object { $_.Name -like '*.component.test.ts' } | Select-Object -First 1) {
    [void]$componentDirs.Add("src/$module")
  }
  if ($tests | Where-Object { $_.Name -notlike '*.component.test.ts' } | Select-Object -First 1) {
    [void]$unitDirs.Add("src/$module")
  }
}

# --- Steps -------------------------------------------------------------------
$steps = [System.Collections.Generic.List[object]]::new()
function Add-Step([string]$name, [string]$command) { $steps.Add([pscustomobject]@{ Name = $name; Command = $command }) }

if ($rustChanged) { Add-Step "fmt" "cargo fmt --all -- --check" }
# CI runs clippy on the whole workspace, so a crate is linted with the features
# other workspace members turn on for it; without them shared code looks unused.
$workspaceFeatures = @{ "zephium-engine" = "agentic-browser" }
foreach ($crate in $crates) {
  $features = if ($workspaceFeatures.ContainsKey($crate)) { " --features $($workspaceFeatures[$crate])" } else { "" }
  Add-Step "clippy:$crate" "cargo clippy -p $crate$features --all-targets --locked -- -D warnings"
  Add-Step "test:$crate" "cargo test -p $crate --locked"
}
if ($crates.Contains("zephium-desktop")) {
  # cargo test -p zephium-desktop regenerates the bindings; a drift means they were not committed.
  Add-Step "bindings-drift" "git diff --exit-code -- frame/src/shared/ipc/bindings.ts frame/src/shared/ipc/work-constants.ts"
}
if ($frameChanged) { Add-Step "frame-check" "pnpm --dir frame run check" }
if ($unitDirs.Count -gt 0) {
  Add-Step "frame-unit" ("pnpm --dir frame exec vitest run --project unit " + ($unitDirs -join " "))
}
# One browser run per folder: one run of every folder together took an hour and
# timed out unrelated tests under the load (batch 25).
foreach ($dir in $componentDirs) {
  Add-Step "frame-component:$dir" "pnpm --dir frame exec vitest run --project component $dir"
}
if ($Only.Count -gt 0) {
  $wanted = $Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ }
  $steps = [System.Collections.Generic.List[object]]@($steps | Where-Object { $wanted -contains $_.Name })
}
if ($steps.Count -eq 0) {
  Write-Output "phase-test: the changes need no test step (docs or config only)."
  exit 0
}

Write-Output "phase-test: crates: $(@($crates) -join ', ')"
Write-Output "phase-test: frame modules: $(@($modules) -join ', ')"
Write-Output "phase-test: component dirs: $(@($componentDirs) -join ', ')"

if ($List) {
  foreach ($step in $steps) { Write-Output "step $($step.Name): $($step.Command)" }
  exit 0
}

# --- Inputs of each step, for skipping what already passed ------------------
function Get-InputKey([string[]]$paths) {
  # Uncommitted edits in the inputs make the key unusable: run the step.
  if (git status --porcelain -- @paths) { return $null }
  $ids = foreach ($path in $paths) { git rev-parse --verify --quiet "HEAD:$path" }
  return ($ids -join "+")
}
$rustKey = Get-InputKey @("crates", "desktop", "xtask", "vendor", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
$frameKey = Get-InputKey @("frame")
$cacheDir = Join-Path $root "target\phase-test"
$cacheFile = Join-Path $cacheDir "passed.txt"
New-Item -ItemType Directory -Force $cacheDir | Out-Null
$passed = @{}
if (Test-Path $cacheFile) { foreach ($line in Get-Content $cacheFile) { $passed[$line] = $true } }
function Get-StepKey($step) {
  if ($step.Name -eq "bindings-drift") { return $null }
  if ($step.Name -like "frame-*") {
    if (-not $frameKey) { return $null }
    return "$($step.Name)|$frameKey|$($step.Command)"
  }
  if (-not $rustKey) { return $null }
  return "$($step.Name)|$rustKey"
}

$failed = @()
$skipped = 0
foreach ($step in $steps) {
  $key = Get-StepKey $step
  if ($key -and $passed.ContainsKey($key)) {
    Write-Output "=== $($step.Name): passed before on the same inputs; skipped"
    $skipped += 1
    continue
  }
  Write-Output ""
  Write-Output "=== $($step.Name): $($step.Command)"
  $started = Get-Date
  cmd /c "$($step.Command) 2>&1" | ForEach-Object { if ($_ -notmatch 'SECRET') { $_ } }
  $code = $LASTEXITCODE
  $secs = [int]((Get-Date) - $started).TotalSeconds
  if ($code -eq 0) {
    Write-Output "=== $($step.Name): ok (${secs}s)"
    if ($key) { Add-Content -Path $cacheFile -Value $key; $passed[$key] = $true }
  }
  else { Write-Output "=== $($step.Name): FAILED exit $code (${secs}s)"; $failed += $step.Name }
}

Write-Output ""
if ($failed.Count -gt 0) {
  Write-Output "phase-test: FAILED steps: $($failed -join ', ')"
  Write-Output "phase-test: fix them all and commit; the next run repeats only the steps whose inputs changed or that failed."
  exit 1
}
Write-Output "phase-test: all $($steps.Count) steps passed ($skipped skipped as already passed)."
exit 0
