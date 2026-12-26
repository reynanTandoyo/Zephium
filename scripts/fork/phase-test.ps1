# Fork-owned (phase test_cmd). Runs only the checks for what the branch changed
# against the target branch (DEC-068): changed crates get fmt, clippy and
# cargo test; a changed frame gets `frame check`, all unit tests, and the component
# tests that reach a change. Every failure is listed
# at the end, and the exit code is 1 if any step failed.
# Component tests (T-1183): affected-tests.mjs follows the import graph and each
# folder step runs only the files that reach a changed file. Styles, config,
# shared/testing or a failing script run the whole folders. A message catalog
# counts as a change of the files that name one of its changed keys (T-1186).
# Cargo steps and frame steps run side by side; neither stops at a failure. Once
# cargo is done, three component areas run at once, and an area known to fail
# under load runs alone at the end (T-1263). A step's output is printed in one piece when it ends.
# Every step prints its duration, and the end shows a table of all steps.
# Rerun only what failed (DEC-068 rule 3): when a Vitest step fails, the failed
# test files are recorded (target\phase-test\failed-vitest.txt). The next run of
# that step runs only those files; when they pass, the step counts as passed.
# -Full runs the whole Vitest step again instead. An unhandled error counts
# against the test file Vitest names for it; without a name the whole step reruns.
# A component step of more than 20 test files that runs alone is split into two
# Vitest processes, each with half of the files (T-1187).
# A changed vendored fork (vendor/<name>, excluded from the root workspace with
# its own manifest and lockfile) gets the unit tests of its own manifest.
# A step that already passed on the same inputs is skipped (DEC-068 rule 3):
# Rust steps are keyed on the committed Rust sources and lockfile, frame steps
# on the committed frame tree, so after a fix only what it touched runs again.
# A component folder that passed at an earlier commit is also skipped when no
# frame file changed since then in that folder's module or in a module it
# imports (a fix in one folder does not rerun every other folder).
#
#   pwsh -NoProfile -File scripts/fork/phase-test.ps1 [-Base origin/main] [-Only step,step] [-List] [-Full]
#
# -Only reruns just the named steps (names as printed in the summary).
# -List prints the steps it would run and runs nothing.
# -KeepGoing is accepted and does nothing: no lane stops at a failure.
# -Full reruns whole Vitest steps instead of only their recorded failed files.
param(
  [string]$Base = "origin/main",
  [string[]]$Only = @(),
  [switch]$List,
  [switch]$KeepGoing,
  [switch]$Full
)
$ErrorActionPreference = "Stop"
$scriptStart = Get-Date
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
# expanded to their importers: svelte-check in `frame-check` covers them.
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
foreach ($module in (@($modules) + @($importers))) {
  $dir = "frame/src/$module"
  if (-not (Test-Path $dir -PathType Container)) { continue }
  $tests = @(Get-ChildItem $dir -Recurse -File -Filter *.test.ts)
  if ($tests | Where-Object { $_.Name -like '*.component.test.ts' } | Select-Object -First 1) {
    [void]$componentDirs.Add("src/$module")
  }
}

# --- Component tests that reach a change --------------------------------------
# Returns $null when the graph cannot narrow the change (or the script fails).
# $since is the commit the files changed since; message catalogs are compared to it.
function Get-AffectedTests([string[]]$files, [string]$since, [switch]$Quiet) {
  try {
    $lines = @($files | node (Join-Path $root "scripts/fork/affected-tests.mjs") --base $since)
    $code = $LASTEXITCODE
  } catch {
    $lines = @("# whole folders: affected-tests.mjs could not run: $_")
    $code = 1
  }
  if (-not $Quiet) {
    foreach ($line in $lines) { if ($line -like "# *") { Write-Host "phase-test: $($line.Substring(2))" } }
    if ($code -ne 0 -and $code -ne 3) { Write-Host "phase-test: whole folders: affected-tests.mjs failed (exit $code)" }
  }
  if ($code -ne 0) { return $null }
  return , @($lines | Where-Object { $_ -and $_ -notlike "# *" })
}
function Get-TestFolder([string]$test) {
  $key = Get-ModuleKey "frame/$test"
  if ($key) { return "src/$key" }
  return ($test -replace '/(tests/)?[^/]+$', '')
}
$componentFiles = @{}
$affected = $null
if ($frameChanged) { $affected = Get-AffectedTests $changed $mergeBase }
if ($null -ne $affected) {
  $componentDirs.Clear()
  foreach ($test in $affected) {
    $dir = Get-TestFolder $test
    [void]$componentDirs.Add($dir)
    $componentFiles[$dir] = @($componentFiles[$dir] | Where-Object { $_ }) + $test
  }
}

# --- Steps -------------------------------------------------------------------
$steps = [System.Collections.Generic.List[object]]::new()
# Tier "quick" runs first and stops the slow tier when it fails. Project is set
# for Vitest steps, so a rerun can be narrowed to the files that failed.
function Add-Step([string]$name, [string]$command, [string]$tier = "slow", [string]$project = "", [string[]]$parts = @()) {
  if ($parts.Count -eq 0) { $parts = @($command) }
  $lane = if ($name -like "frame-*") { "frame" } else { "cargo" }
  $steps.Add([pscustomobject]@{ Name = $name; Command = $command; Tier = $tier; Project = $project; Parts = $parts; Lane = $lane })
}

if ($rustChanged) { Add-Step "fmt" "cargo fmt --all -- --check" "quick" }
# The parts of `pnpm run check` without its unit tests, which frame-unit runs.
# Each part runs even after an earlier one failed.
if ($frameChanged) {
  $checks = @("typecheck", "lint", "stylelint", "format:check", "knip" | ForEach-Object { "pnpm --dir frame run $_" })
  Add-Step "frame-check" ($checks -join " ; ") "quick" "" $checks
}
# CI runs clippy on the whole workspace, so a crate is linted and tested with the
# features other workspace members turn on for it; without them shared code looks unused.
$workspaceFeatures = @{
  "zephium-engine" = "agentic-browser"; "zephium-mcp" = "server"
  "zephium-blocker-update" = "official-https"; "zephium-blocker-service" = "official-https"
}
# The update crate's tests build aws-lc, which needs NASM or its own ready objects (T-1195).
$env:AWS_LC_SYS_PREBUILT_NASM = "1"
foreach ($crate in $crates) {
  $features = if ($workspaceFeatures.ContainsKey($crate)) { " --features $($workspaceFeatures[$crate])" } else { "" }
  Add-Step "clippy:$crate" "cargo clippy -p $crate$features --all-targets --locked -- -D warnings" "quick"
}
foreach ($crate in $crates) {
  $features = if ($workspaceFeatures.ContainsKey($crate)) { " --features $($workspaceFeatures[$crate])" } else { "" }
  # The blocker's cache tests need a folder whose owner they may change (FND-027).
  $runner = if ($crate -in "zephium-blocker", "zephium-blocker-update") { " --config scripts/fork/user-folder-runner.toml" } else { "" }
  Add-Step "test:$crate" "cargo test -p $crate$features --locked$runner"
}
if ($crates.Contains("zephium-desktop")) {
  # cargo test -p zephium-desktop regenerates the bindings; a drift means they were not committed.
  Add-Step "bindings-drift" "git diff --exit-code -- frame/src/shared/ipc/bindings.ts frame/src/shared/ipc/work-constants.ts"
}
foreach ($fork in $forks) {
  $extra = if ($forkFeatures.ContainsKey($fork)) { " $($forkFeatures[$fork])" } else { "" }
  Add-Step "vendor-test:$fork" "cargo test --locked --manifest-path vendor/$fork/Cargo.toml --lib$extra"
}
# All unit tests, as `pnpm run check` ran them: about three minutes beside the
# cargo lane, and an indirect effect of a change is never missed.
if ($frameChanged) { Add-Step "frame-unit" "pnpm --dir frame exec vitest run --project unit" "slow" "unit" }
# The installer build stops when a bundle outgrows its budget; find that here,
# not after the whole test phase (batch 36).
if ($frameChanged) {
  $build = @("build", "check:styles" | ForEach-Object { "pnpm --dir frame run $_" })
  Add-Step "frame-build" ($build -join " ; ") "quick" "" $build
}
# One browser run per folder: one run of every folder together took an hour and
# timed out unrelated tests under the load (batch 25).
foreach ($dir in $componentDirs) {
  $command = "pnpm --dir frame exec vitest run --project component "
  $files = @($componentFiles[$dir] | Where-Object { $_ })
  # cmd.exe takes about 8000 characters; a longer list runs the whole folder.
  $fileList = $files -join " "
  $command += if ($files.Count -gt 0 -and $fileList.Length -lt 7000) { $fileList } else { $dir }
  Add-Step "frame-component:$dir" $command "slow" "component"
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
# Failed Vitest files per step from the last run: "<step>|<path relative to frame>".
$failedFile = Join-Path $cacheDir "failed-vitest.txt"
$failedFiles = @{}
if (Test-Path $failedFile) {
  foreach ($line in Get-Content $failedFile) {
    if ($line -match '^([^|]+)\|(.+)$') { $failedFiles[$Matches[1]] = @($failedFiles[$Matches[1]]) + $Matches[2] }
  }
}
function Save-FailedFiles([string]$stepName, [string[]]$files) {
  $failedFiles.Remove($stepName)
  if ($files.Count -gt 0) { $failedFiles[$stepName] = @($files) }
  $lines = foreach ($name in $failedFiles.Keys) { foreach ($f in $failedFiles[$name]) { "$name|$f" } }
  Set-Content -Path $failedFile -Value @($lines)
}
# The files a Vitest step ran last time and failed, when that narrows the rerun.
function Get-NarrowedFiles($step) {
  if (-not $step.Project -or $Full) { return @() }
  return @($failedFiles[$step.Name] | Where-Object { $_ -and (Test-Path (Join-Path "frame" $_)) })
}
# Failed test files from Vitest's JSON report, else from FAIL lines of its output,
# plus the files named for unhandled errors (the report lists none of those).
# Nothing when an unhandled error names no file: the whole step must run again.
function Get-VitestFailedFiles([string]$jsonFile, $outputLines) {
  $found = New-Object System.Collections.Generic.SortedSet[string]
  $prefix = ($root -replace '\\', '/').TrimEnd('/') + "/frame/"
  if (Test-Path $jsonFile) {
    try {
      $report = Get-Content $jsonFile -Raw | ConvertFrom-Json
      foreach ($result in @($report.testResults)) {
        if ($result.status -ne "failed") { continue }
        $path = ([string]$result.name) -replace '\\', '/'
        if ($path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { $path = $path.Substring($prefix.Length) }
        [void]$found.Add($path)
      }
    } catch { }
  }
  $errors = 0
  $named = @()
  foreach ($line in @($outputLines)) {
    $text = $line -replace '\x1b\[[0-9;]*m', ''
    if ($text -match 'Vitest caught (\d+) unhandled error') { $errors += [int]$Matches[1] }
    if ($text -match 'This error originated in "([^"]+)" test file') {
      $path = $Matches[1] -replace '\\', '/'
      if ($path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { $path = $path.Substring($prefix.Length) }
      $named += $path.TrimStart('/')
    }
  }
  if ($named.Count -lt $errors) { return @() }
  if ($found.Count -eq 0) {
    foreach ($line in @($outputLines)) {
      if ($line -match 'FAIL\s+(?:\|[^|]+\|\s+)?(src/[^\s>]+?\.test\.ts)') { [void]$found.Add($Matches[1]) }
    }
  }
  foreach ($path in $named) { [void]$found.Add($path) }
  return @($found)
}
# Splits the test files of a component step into two halves of about equal run
# time; 20 files or fewer stay one group. A file weighs its time in the newest
# report that names it plus 2 s of loading, an unknown file 2 s. Longest first,
# each into the lighter half. $frameDir is the absolute frame folder, which the
# reports' file names start with. A missing or broken report is ignored.
function Split-VitestFiles([string[]]$files, [string[]]$reportFiles, [string]$frameDir) {
  $files = @($files | Sort-Object -Unique)
  if ($files.Count -le 20) { return , @(, $files) }
  $prefix = ($frameDir -replace '\\', '/').TrimEnd('/') + "/"
  $times = @{}
  $reports = @($reportFiles | Where-Object { $_ -and (Test-Path $_) } | Get-Item | Sort-Object LastWriteTimeUtc)
  foreach ($file in $reports) {
    try {
      $report = Get-Content $file.FullName -Raw | ConvertFrom-Json
      foreach ($result in @($report.testResults)) {
        $path = ([string]$result.name) -replace '\\', '/'
        if ($path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { $path = $path.Substring($prefix.Length) }
        $secs = ([double]$result.endTime - [double]$result.startTime) / 1000
        if ($secs -gt 0) { $times[$path] = $secs }
      }
    } catch { }
  }
  $sorted = @($files | Sort-Object @{ Expression = { [double]$times[$_] }; Descending = $true }, @{ Expression = { $_ } })
  $halves = @([System.Collections.Generic.List[string]]::new(), [System.Collections.Generic.List[string]]::new())
  $loads = @(0.0, 0.0)
  foreach ($path in $sorted) {
    $i = if ($loads[1] -lt $loads[0]) { 1 } else { 0 }
    $halves[$i].Add($path)
    $loads[$i] += 2 + [double]$times[$path]
  }
  return , @($halves[0].ToArray(), $halves[1].ToArray())
}
# The two commands of a component step that runs in two processes, or nothing
# when it runs in one: 20 files or fewer, or a command too long for cmd.exe.
# Call it before the step's old reports are removed.
function Get-HalfRuns($step, [string[]]$narrow, [string]$safeName) {
  $base = "pnpm --dir frame exec vitest run --project component "
  $files = @($narrow)
  if ($files.Count -eq 0) {
    foreach ($arg in @($step.Command.Substring($base.Length) -split ' ' | Where-Object { $_ })) {
      if ($arg -like "*.component.test.ts") { $files += $arg; continue }
      $files += @(Get-ChildItem (Join-Path "frame" $arg) -Recurse -File -Filter *.component.test.ts |
          ForEach-Object { ($_.FullName.Substring((Join-Path $root "frame").Length + 1)) -replace '\\', '/' })
    }
  }
  $stem = (Join-Path $cacheDir $safeName) -replace '\\', '/'
  if ($stem -match '\s') { return @() }
  $groups = Split-VitestFiles $files @("$stem.json", "$stem-1.json", "$stem-2.json") (Join-Path $root "frame")
  if ($groups.Count -lt 2) { return @() }
  $halves = @(for ($i = 0; $i -lt 2; $i++) {
      $json = "$stem-$($i + 1).json"
      [pscustomobject]@{
        Commands = @("$base$($groups[$i] -join ' ') --reporter=default --reporter=json --outputFile.json=$json")
        Part = 0; Code = 0; Process = $null; Log = "$stem-$($i + 1).log"; Json = $json
      }
    })
  if (@($halves | Where-Object { $_.Commands[0].Length -ge 7000 }).Count -gt 0) { return @() }
  return $halves
}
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
    if ($null -ne $affected) {
      $again = Get-AffectedTests $since $sha -Quiet
      if ($null -eq $again) { continue }
      if (@($again | Where-Object { (Get-TestFolder $_) -eq "src/$dir" }).Count -eq 0) { return $sha }
      continue
    }
    $outside = @($since | Where-Object { -not (Get-ModuleKey $_) -and $_ -notmatch '^frame/src/[^/]+/[^/]+/.*tests/' })
    if ($outside.Count -gt 0) { continue }
    $touched = Get-Modules $since
    if (@($touched | Where-Object { $_ -match '^shared/(ipc|i18n)$' }).Count -gt 0) { continue }
    # Test files only affect their own module; code also affects its importers.
    $code = @($since | Where-Object { $_ -notmatch '/tests/' })
    $users = if ($code.Count -gt 0) { Get-Importers (Get-Modules $code) } else { @() }
    $covered = @($touched) + @($users)
    if ($covered -notcontains $dir) { return $sha }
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
    $narrow = @(Get-NarrowedFiles $step)
    if ($narrow.Count -gt 0 -and -not $note) { $note = " (rerun only $($narrow.Count) failed file(s): $($narrow -join ' '))" }
    Write-Output "step $($step.Name) [$($step.Tier)]: $($step.Command)$note"
  }
  exit 0
}

$failed = @()
$skipped = 0
$results = @{}
$narrowed = @{}
function Add-Result($step, [string]$status, $secs) {
  $results[$step.Name] = [pscustomobject]@{ Name = $step.Name; Status = $status; Secs = $secs }
}
# One process per part of a step, its output collected in the step's log file.
function Start-Part($run) {
  $info = New-Object System.Diagnostics.ProcessStartInfo
  $info.FileName = "cmd.exe"
  $info.Arguments = "/d /s /c `"$($run.Commands[$run.Part]) >> `"$($run.Log)`" 2>&1`""
  $info.WorkingDirectory = $root
  $info.UseShellExecute = $false
  $run.Process = [System.Diagnostics.Process]::Start($info)
}
# A Vitest browser process now and then freezes and writes nothing more; the
# run once waited two hours for one (2026-12-26). Silent for this long, it is
# ended and started once more; frozen again, it is ended and the step fails.
$frozenAfterMinutes = 6
$restarted = @{}
function Restart-Frozen($run, $part) {
  if ($run.Step.Project -ne "component" -or $part.Process.HasExited) { return }
  $quietSince = $part.Process.StartTime
  $log = Get-Item $part.Log -ErrorAction SilentlyContinue
  if ($log -and $log.LastWriteTime -gt $quietSince) { $quietSince = $log.LastWriteTime }
  if (((Get-Date) - $quietSince).TotalMinutes -lt $frozenAfterMinutes) { return }
  taskkill /T /F /PID $part.Process.Id | Out-Null
  $part.Process.WaitForExit(10000) | Out-Null
  if ($restarted.ContainsKey($part.Log)) {
    Write-Host "=== $($run.Step.Name): frozen again after a restart; ended"
    return
  }
  $restarted[$part.Log] = $true
  Write-Host "=== $($run.Step.Name): silent for $frozenAfterMinutes minutes; ended and started once more"
  Start-Part $part
}
# Starts a step, or records it as skipped and returns $null.
function Start-Step($step, [bool]$cargoIdle) {
  $key = Get-StepKey $step
  if ($key -and $passed.ContainsKey($key)) {
    Write-Host "=== $($step.Name): passed before on the same inputs; skipped"
    Add-Result $step "skipped" $null
    return $null
  }
  $at = Test-UnchangedSincePass $step
  if ($at) {
    Write-Host "=== $($step.Name): passed at $($at.Substring(0, 9)); nothing it covers changed since; skipped"
    Add-Result $step "skipped" $null
    return $null
  }
  $safeName = $step.Name -replace '[^A-Za-z0-9]', '_'
  if (@(Get-NarrowedFiles $step).Count -gt 0) { $narrowed[$step.Name] = $true }
  $run = [pscustomobject]@{
    Step = $step; Key = $key; Commands = @($step.Parts); Part = 0; Code = 0; Process = $null
    Log = Join-Path $cacheDir "$safeName.log"; Json = $null; Narrow = @(Get-NarrowedFiles $step); Started = Get-Date
    Halves = @()
  }
  if ($step.Project -eq "component" -and $cargoIdle) { $run.Halves = @(Get-HalfRuns $step $run.Narrow $safeName) }
  if ($run.Halves.Count -gt 0) {
    $run.Commands = @($run.Halves | ForEach-Object { $_.Commands[0] })
    Write-Host "=== $($step.Name): started in two processes"
    foreach ($half in $run.Halves) {
      Remove-Item $half.Log, $half.Json -ErrorAction SilentlyContinue
      Start-Part $half
    }
    return $run
  }
  if ($step.Project) {
    if ($run.Narrow.Count -gt 0) {
      $run.Commands = @("pnpm --dir frame exec vitest run --project $($step.Project) " + ($run.Narrow -join " "))
    }
    # A JSON report next to the normal output names the failed files for the next run.
    $jsonPath = ((Join-Path $cacheDir "$safeName.json") -replace '\\', '/')
    if ($jsonPath -notmatch '\s') {
      Remove-Item $jsonPath -ErrorAction SilentlyContinue
      $run.Json = $jsonPath
      $run.Commands = @("$($run.Commands[0]) --reporter=default --reporter=json --outputFile.json=$jsonPath")
    }
  }
  Remove-Item $run.Log -ErrorAction SilentlyContinue
  Write-Host "=== $($step.Name): started"
  Start-Part $run
  return $run
}
# Prints a finished step's output in one piece and records its result.
function Complete-Step($run) {
  $step = $run.Step
  $secs = [int]((Get-Date) - $run.Started).TotalSeconds
  # One part per process: a split step has two, each with its own log and report.
  $parts = @(if ($run.Halves.Count -gt 0) { $run.Halves } else { $run })
  $outputs = @(foreach ($part in $parts) {
      $lines = @()
      if (Test-Path $part.Log) { $lines = @(Get-Content $part.Log -Encoding UTF8 | Where-Object { $_ -notmatch 'SECRET' }) }
      , $lines
    })
  Write-Host ""
  if ($run.Narrow.Count -gt 0) { Write-Host "=== $($step.Name): reran only the $($run.Narrow.Count) file(s) that failed last time (-Full runs all)" }
  Write-Host "=== $($step.Name): $($run.Commands -join ' ; ')"
  foreach ($output in $outputs) { foreach ($line in $output) { Write-Host $line } }
  if ($run.Code -eq 0) {
    Write-Host "=== $($step.Name): ok (${secs}s)"
    if ($run.Key) { Add-Content -Path $cacheFile -Value $run.Key; $passed[$run.Key] = $true }
    if ($step.Project) { Save-FailedFiles $step.Name @() }
    Add-Result $step "ok" $secs
    return
  }
  Write-Host "=== $($step.Name): FAILED exit $($run.Code) (${secs}s)"
  if ($step.Project) {
    # A failed process that names no file records nothing for the whole step.
    $files = @()
    for ($i = 0; $i -lt $parts.Count; $i++) {
      if ($run.Halves.Count -gt 0 -and $parts[$i].Code -eq 0) { continue }
      $found = @(Get-VitestFailedFiles $parts[$i].Json $outputs[$i])
      if ($found.Count -eq 0) { $files = @(); break }
      $files += $found
    }
    $files = @($files | Sort-Object -Unique)
    Save-FailedFiles $step.Name $files
    if ($files.Count -gt 0) { Write-Host "=== $($step.Name): failed files recorded for the next run: $($files -join ' ')" }
    else { Write-Host "=== $($step.Name): no failed test file found in the output; the next run runs the whole step" }
  }
  Add-Result $step "FAILED" $secs
}

# Component areas have their own queue (T-1263): one at a time while cargo
# compiles, $componentsAtOnce of them once it is done. An area that is known to
# fail under load runs alone at the very end.
$componentsAtOnce = 3
$aloneAreas = @("frame-component:src/features/work")
$queues = @{}
foreach ($lane in "cargo", "frame", "component", "alone") { $queues[$lane] = New-Object System.Collections.Queue }
foreach ($step in $steps) {
  $queue = if ($step.Name -in $aloneAreas) { "alone" } elseif ($step.Project -eq "component") { "component" } else { $step.Lane }
  $queues[$queue].Enqueue($step)
}
$workers = @("cargo", "frame") + @(1..($componentsAtOnce - 1) | ForEach-Object { "component$_" })
$running = @{}
function Get-Waiting { ($queues.Values | ForEach-Object { $_.Count } | Measure-Object -Sum).Sum }
# The next step for a worker, or nothing while it has to wait.
function Get-NextStep([string]$worker) {
  if ($worker -eq "cargo") { if ($queues["cargo"].Count -gt 0) { return $queues["cargo"].Dequeue() }; return $null }
  $cargoDone = $queues["cargo"].Count -eq 0 -and -not $running.ContainsKey("cargo")
  if ($worker -eq "frame" -and $queues["frame"].Count -gt 0) { return $queues["frame"].Dequeue() }
  $frameDone = $queues["frame"].Count -eq 0
  if ($queues["component"].Count -gt 0 -and $frameDone -and ($worker -eq "frame" -or $cargoDone)) { return $queues["component"].Dequeue() }
  if ($queues["alone"].Count -gt 0 -and $queues["component"].Count -eq 0 -and $frameDone -and $cargoDone -and $running.Count -eq 0) { return $queues["alone"].Dequeue() }
  return $null
}
try {
  while ((Get-Waiting) + $running.Count -gt 0) {
    foreach ($lane in $workers) {
      $run = $running[$lane]
      if ($null -eq $run) {
        $step = Get-NextStep $lane
        if ($step) {
          # A big area is split in two processes only when it runs alone.
          $run = Start-Step $step ($step.Name -in $aloneAreas)
          if ($run) { $running[$lane] = $run }
        }
        continue
      }
      foreach ($part in @(if ($run.Halves.Count -gt 0) { $run.Halves } else { $run })) { Restart-Frozen $run $part }
      if ($run.Halves.Count -gt 0) {
        if (@($run.Halves | Where-Object { -not $_.Process.HasExited }).Count -gt 0) { continue }
        foreach ($half in $run.Halves) {
          $half.Code = $half.Process.ExitCode
          if ($run.Code -eq 0) { $run.Code = $half.Code }
        }
        Complete-Step $run
        $running.Remove($lane)
        continue
      }
      if (-not $run.Process.HasExited) { continue }
      if ($run.Code -eq 0) { $run.Code = $run.Process.ExitCode }
      $run.Part += 1
      if ($run.Part -lt $run.Commands.Count) { Start-Part $run; continue }
      Complete-Step $run
      $running.Remove($lane)
    }
    Start-Sleep -Milliseconds 200
  }
}
finally {
  # An interrupted run leaves no build or browser behind.
  foreach ($run in @($running.Values)) {
    foreach ($part in @(if ($run.Halves.Count -gt 0) { $run.Halves } else { $run })) {
      if ($part.Process -and -not $part.Process.HasExited) { taskkill /T /F /PID $part.Process.Id | Out-Null }
    }
  }
}
$failed = @($steps | Where-Object { $results[$_.Name].Status -eq "FAILED" } | ForEach-Object { $_.Name })
$skipped = @($results.Values | Where-Object { $_.Status -eq "skipped" }).Count

Write-Output ""
Write-Output "phase-test: step durations"
foreach ($step in $steps) {
  $r = $results[$step.Name]
  $time = if ($null -ne $r.Secs) { "{0,6}s" -f $r.Secs } else { "     -" }
  Write-Output ("  {0}  {1,-8} {2}" -f $time, $r.Status, $r.Name)
}
$totalSecs = [int]((Get-Date) - $scriptStart).TotalSeconds
Write-Output "phase-test: total ${totalSecs}s"
if ($failed.Count -gt 0) {
  Write-Output "phase-test: FAILED steps: $($failed -join ', ')"
  Write-Output "phase-test: fix them all and commit; the next run repeats only the steps whose inputs changed or that failed (Vitest steps: only the failed files)."
  exit 1
}
# phase runs each task's own check after this script, unless the script names the
# task as covered (T-1243): its tests really ran here, in this run, whole. A step
# that was skipped or narrowed to failed files covers nothing, and a check in any
# other form than the ones below is left to phase.
function Test-Covered([string]$verify) {
  $ran = { param($name) $results.ContainsKey($name) -and $results[$name].Status -eq "ok" -and -not $narrowed.ContainsKey($name) }
  if ($verify -match '^cargo test -p (?<crate>[a-z-]+)( --lib)? --locked( [A-Za-z0-9_:]+)?$') { return (& $ran "test:$($Matches.crate)") }
  if ($verify -match '^pnpm --dir frame exec vitest run --project unit( src/[^\s]+)+$') { return (& $ran "frame-unit") }
  if ($verify -match '^pnpm --dir frame exec vitest run --project component (?<file>src/[^\s]+\.component\.test\.ts)$') {
    $file = $Matches.file
    foreach ($step in @($steps | Where-Object { $_.Name -like "frame-component:*" })) {
      $folder = $step.Name.Substring("frame-component:".Length)
      if (-not $file.StartsWith("$folder/")) { continue }
      $named = @(($step.Command -split ' ') | Where-Object { $_ -like "src/*" })
      if ($named -contains $file -or $named -contains $folder) { return (& $ran $step.Name) }
    }
  }
  return $false
}
if ($env:PHASE_TASK_CHECKS_PATH -and $env:PHASE_COVERED_CHECKS_PATH -and (Test-Path $env:PHASE_TASK_CHECKS_PATH)) {
  $covered = @(Get-Content $env:PHASE_TASK_CHECKS_PATH -Encoding UTF8 | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json } |
      Where-Object { Test-Covered $_.verify.Trim() } | ForEach-Object { $_.task })
  if ($covered.Count -gt 0) {
    Add-Content -Path $env:PHASE_COVERED_CHECKS_PATH -Value $covered -Encoding UTF8
    Write-Output "phase-test: covered task checks: $($covered -join ', ')"
  }
}
Write-Output "phase-test: all $($steps.Count) steps passed ($skipped skipped as already passed)."
exit 0
