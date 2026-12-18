# Fork-owned (phase test_cmd). Runs only the checks for what the branch changed
# against the target branch (DEC-068): changed crates get fmt, clippy and
# cargo test; changed frame modules get `frame check` plus the unit and component tests
# of those modules and of the modules that import them. Every step runs, every
# failure is listed at the end, and the exit code is 1 if any step failed.
# A changed vendored fork (vendor/<name>, excluded from the root workspace with
# its own manifest and lockfile) gets the unit tests of its own manifest.
# A step that already passed on the same inputs is skipped (DEC-068 rule 3):
# Rust steps are keyed on the committed Rust sources and lockfile, frame steps
# on the committed frame tree, so after a fix only what it touched runs again.
# A component folder that passed at an earlier commit is also skipped when no
# frame file changed since then in that folder's module or in a module it
# imports (a fix in one folder does not rerun every other folder).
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
# phase land pushes every landed task, so origin/main alone can hide the whole
# cycle's work. Without an explicit -Base, test from the commit the current
# phase cycle started at when that is older than the merge base.
if (-not $PSBoundParameters.ContainsKey('Base')) {
  $phaseExe = Join-Path $env:LOCALAPPDATA 'Programs/phase/phase.exe'
  $startedAt = $null
  if (Test-Path $phaseExe) {
    try { $startedAt = ((& $phaseExe status --json 2>$null) | Out-String | ConvertFrom-Json).data.started_at } catch { $startedAt = $null }
  }
  if ($startedAt) {
    $cycleStart = (git rev-list -1 --first-parent "--before=$startedAt" HEAD 2>$null)
    if ($cycleStart) {
      $cycleStart = $cycleStart.Trim()
      git merge-base --is-ancestor $cycleStart $mergeBase 2>$null
      if ($LASTEXITCODE -eq 0) {
        $mergeBase = $cycleStart
        $Base = "the phase cycle start"
      }
    }
  }
}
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

# --- Vendored forks ---------------------------------------------------------
# A fork under vendor/ is excluded from the root workspace, so `cargo test -p`
# does not reach it. Its own manifest (--manifest-path, as its FORK.toml and
# REBASE.md run it) does, so a changed fork is tested from there.
# A fork without its own Cargo.lock is patched into the root workspace instead
# and is not run here. Documentation, licences and fork metadata do not build
# or test anything, so a change to them alone runs nothing.
$forkNonBuild = '(\.md|\.spdx|\.orig|\.gitattributes|\.gitignore|rustfmt\.toml|/LICENSE[^/]*|/(FORK|UPSTREAM_FILES)\.toml)$'
$forks = New-Object System.Collections.Generic.SortedSet[string]
foreach ($file in $changed) {
  if ($file -match '^vendor/([^/]+)/' -and $file -notmatch $forkNonBuild) {
    $name = $Matches[1]
    if ((Test-Path "vendor/$name/Cargo.toml") -and (Test-Path "vendor/$name/Cargo.lock")) { [void]$forks.Add($name) }
  }
}
# Feature sets a fork's unit tests need on Windows (its FORK.toml gate). The
# adblock defaults turn on upstream's single-thread mode, which no production
# graph uses.
$forkFeatures = @{
  "adblock" = "--no-default-features --features full-regex-handling,css-validation,embedded-domain-resolver"
}

# --- Frame modules ---------------------------------------------------------
# A module is the first two levels under frame/src (features/mail, domain/tabs,
# session/tools.svelte). Generated contracts (shared/ipc, shared/i18n) are not
# expanded to their importers: svelte-check in `frame check` covers them.
function Get-ModuleKey([string]$path) {
  if ($path -notmatch '^frame/src/([^/]+)/([^/]+)') { return $null }
  $top = $Matches[1]; $name = $Matches[2]
  if ($name -eq "tests") { return $null }
  # shared/ui and shared/lib hold many independent primitives; each folder
  # (shared/ui/Tooltip, shared/lib/qr) is its own module, or a change to one
  # would test every importer of any of them.
  if ($top -eq "shared" -and ($name -eq "ui" -or $name -eq "lib") -and $path -match '^frame/src/shared/[^/]+/([^/]+)/') {
    if ($Matches[1] -ne "tests") { return "shared/$name/$($Matches[1])" }
  }
  $name = $name -replace '\.(ts|svelte)$', ''
  return "$top/$name"
}
$frameChanged = @($changed | Where-Object { $_ -match '^frame/' }).Count -gt 0
function Get-Modules([string[]]$files) {
  $set = New-Object System.Collections.Generic.SortedSet[string]
  foreach ($file in $files) {
    $key = Get-ModuleKey $file
    if ($key) { [void]$set.Add($key) }
    # A test file inside a module's tests folder belongs to that module.
    if (-not $key -and $file -match '^frame/src/([^/]+)/([^/]+)/.*tests/') { [void]$set.Add("$($Matches[1])/$($Matches[2])") }
  }
  return , $set
}
$script:sources = $null
function Get-Importers($moduleSet) {
  $set = New-Object System.Collections.Generic.SortedSet[string]
  foreach ($module in @($moduleSet)) {
    if ($module -match '^shared/(ipc|i18n)$') { continue }
    if ($null -eq $script:sources) {
      $script:sources = Get-ChildItem frame/src -Recurse -File -Include *.ts, *.svelte |
        Where-Object { $_.FullName -notmatch '\\shared\\i18n\\' }
    }
    $pattern = [regex]::Escape("`$$module") + '(["''/.]|$)'
    foreach ($hit in ($script:sources | Select-String -Pattern $pattern -List)) {
      $rel = ($hit.Path.Substring($root.Length + 1)) -replace '\\', '/'
      $key = Get-ModuleKey $rel
      if ($key -and $key -ne $module) { [void]$set.Add($key) }
      if (-not $key -and $rel -match '^frame/src/([^/]+)/([^/]+)/.*tests/') { [void]$set.Add("$($Matches[1])/$($Matches[2])") }
    }
  }
  return , $set
}
$modules = Get-Modules $changed
$importers = Get-Importers $modules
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
# CI runs clippy on the whole workspace, so a crate is linted and tested with the
# features other workspace members turn on for it; without them shared code looks unused.
$workspaceFeatures = @{ "zephium-engine" = "agentic-browser"; "zephium-mcp" = "server" }
foreach ($crate in $crates) {
  $features = if ($workspaceFeatures.ContainsKey($crate)) { " --features $($workspaceFeatures[$crate])" } else { "" }
  Add-Step "clippy:$crate" "cargo clippy -p $crate$features --all-targets --locked -- -D warnings"
  Add-Step "test:$crate" "cargo test -p $crate$features --locked"
}
if ($crates.Contains("zephium-desktop")) {
  # cargo test -p zephium-desktop regenerates the bindings; a drift means they were not committed.
  Add-Step "bindings-drift" "git diff --exit-code -- frame/src/shared/ipc/bindings.ts frame/src/shared/ipc/work-constants.ts"
}
foreach ($fork in $forks) {
  $extra = if ($forkFeatures.ContainsKey($fork)) { " $($forkFeatures[$fork])" } else { "" }
  Add-Step "vendor-test:$fork" "cargo test --locked --manifest-path vendor/$fork/Cargo.toml --lib$extra"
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
# The commits a component folder passed at: its keys hold the frame tree it
# passed on, matched here to the commits of this branch with that frame tree.
$treeCommit = @{}
$branchCommits = @(git rev-list "$mergeBase..HEAD")
if ($branchCommits.Count -gt 0) {
  $trees = @(git rev-parse ($branchCommits | ForEach-Object { "${_}:frame" }))
  for ($i = $branchCommits.Count - 1; $i -ge 0; $i--) { $treeCommit[$trees[$i]] = $branchCommits[$i] }
}
$passedAt = @{}
foreach ($line in $passed.Keys) {
  if ($line -match '^(frame-component:[^|]+)\|([0-9a-f]{40})\|' -and $treeCommit.ContainsKey($Matches[2])) {
    $passedAt[$Matches[1]] = @($passedAt[$Matches[1]]) + $treeCommit[$Matches[2]]
  }
}
# Whether a component folder passed at an earlier commit and nothing it covers
# changed since: no frame file of its module or of a module it imports, and no
# frame file outside the modules (config, generated contracts, styles root).
function Test-UnchangedSincePass($step) {
  if ($step.Name -notlike "frame-component:*" -or -not $frameKey) { return $null }
  $dir = $step.Name.Substring("frame-component:src/".Length)
  foreach ($sha in @($passedAt[$step.Name] | Where-Object { $_ })) {
    git merge-base --is-ancestor $sha HEAD 2>$null
    if ($LASTEXITCODE -ne 0) { continue }
    $since = @(git diff --name-only $sha HEAD -- frame | Where-Object { $_ })
    if ($since.Count -eq 0) { return $sha }
    $outside = @($since | Where-Object { -not (Get-ModuleKey $_) -and $_ -notmatch '^frame/src/[^/]+/[^/]+/.*tests/' })
    if ($outside.Count -gt 0) { continue }
    $touched = Get-Modules $since
    if (@($touched | Where-Object { $_ -match '^shared/(ipc|i18n)$' }).Count -gt 0) { continue }
    # Test files only affect their own module; code also affects its importers.
    $code = @($since | Where-Object { $_ -notmatch '/tests/' })
    $users = if ($code.Count -gt 0) { Get-Importers (Get-Modules $code) } else { @() }
    $affected = @($touched) + @($users)
    if ($affected -notcontains $dir) { return $sha }
  }
  return $null
}
function Get-StepKey($step) {
  if ($step.Name -eq "bindings-drift") { return $null }
  if ($step.Name -like "vendor-test:*") {
    # Keyed on the fork's own tree, so a fix in one fork does not rerun the others.
    $forkKey = Get-InputKey @("vendor/$($step.Name.Substring('vendor-test:'.Length))")
    if (-not $forkKey) { return $null }
    return "$($step.Name)|$forkKey"
  }
  if ($step.Name -like "frame-*") {
    if (-not $frameKey) { return $null }
    return "$($step.Name)|$frameKey|$($step.Command)"
  }
  if (-not $rustKey) { return $null }
  return "$($step.Name)|$rustKey|$($step.Command)"
}

if ($List) {
  foreach ($step in $steps) {
    $key = Get-StepKey $step
    $note = if ($key -and $passed.ContainsKey($key)) { " (skip: passed on the same inputs)" }
    elseif ($at = Test-UnchangedSincePass $step) { " (skip: passed at $($at.Substring(0, 9)))" }
    else { "" }
    Write-Output "step $($step.Name): $($step.Command)$note"
  }
  exit 0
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
  $at = Test-UnchangedSincePass $step
  if ($at) {
    Write-Output "=== $($step.Name): passed at $($at.Substring(0, 9)); nothing it covers changed since; skipped"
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
