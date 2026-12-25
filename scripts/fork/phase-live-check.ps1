# Fork-owned (phase live_check_cmd). Installs the newest Zephium Custom
# installer built from this checkout, starts the real app and checks its
# diagnostics log: the new session must write lines, stay alive and log no
# panic. It never touches profile data, credentials or the official identity.
# The feature checks of the batch are done afterwards from the written
# checklist (LES-019); this script is the smoke gate that the build runs.
$ErrorActionPreference = "Stop"
$root = (git rev-parse --show-toplevel).Trim()
Set-Location $root

$installer = Get-ChildItem "target\release\bundle\nsis" -Filter "Zephium Custom_*_x64-setup.exe" -ErrorAction SilentlyContinue |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $installer) { Write-Output "live-check: FAILED - no installer; run phase run build first."; exit 1 }
# Only commits that change the app count: notes (TODO.md, DOSSIER) do not (T-1193).
$headTime = [DateTimeOffset]::FromUnixTimeSeconds([long](git log -1 --format=%ct -- . ':!TODO.md' ':!TODO-archive.md' ':!DOSSIER')).LocalDateTime
if ($installer.LastWriteTime -lt $headTime) {
  Write-Output "live-check: FAILED - the installer is older than the newest code commit; run phase run build first."
  exit 1
}

$app = Join-Path $env:LOCALAPPDATA "Zephium\zephium-desktop.exe"
$log = Join-Path $env:APPDATA "app.zephium.custom\zephium-diagnostics.log"

# Close the running app gently, then make sure it is gone.
$running = Get-Process zephium-desktop -ErrorAction SilentlyContinue
foreach ($process in $running) { [void]$process.CloseMainWindow() }
if ($running) {
  $deadline = (Get-Date).AddSeconds(15)
  while ((Get-Process zephium-desktop -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
  Get-Process zephium-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
}

Write-Output "live-check: installing $($installer.Name)"
$setup = Start-Process -FilePath $installer.FullName -ArgumentList "/S" -Wait -PassThru
if ($setup.ExitCode -ne 0) { Write-Output "live-check: FAILED - installer exit $($setup.ExitCode)"; exit 1 }
if (-not (Test-Path $app)) { Write-Output "live-check: FAILED - app not found after install"; exit 1 }

$started = Start-Process -FilePath $app -PassThru
$appId = $started.Id
Write-Output "live-check: started pid $appId"

# The session id in the log ends with the pid of the process that writes it.
$tag = "-$appId "
$deadline = (Get-Date).AddSeconds(90)
$lines = @()
while ((Get-Date) -lt $deadline) {
  Start-Sleep -Seconds 3
  if (Test-Path $log) { $lines = @(Get-Content $log -Tail 2000 | Where-Object { $_.Contains($tag) }) }
  if ($lines.Count -gt 0) { break }
}
if ($lines.Count -eq 0) { Write-Output "live-check: FAILED - the new session wrote no log line in 90 s"; exit 1 }

# Give startup work (mail, calendar, extensions) time to run, then judge.
Start-Sleep -Seconds 30
$alive = Get-Process -Id $appId -ErrorAction SilentlyContinue
$lines = @(Get-Content $log -Tail 4000 | Where-Object { $_.Contains($tag) })
$panics = @($lines | Where-Object { $_ -match 'panic' })
$urls = @($lines | Where-Object { $_ -match '://' })
Write-Output "live-check: session lines $($lines.Count), panics $($panics.Count), lines with an address $($urls.Count)"
if (-not $alive) { Write-Output "live-check: FAILED - the app exited during startup"; exit 1 }
if ($panics.Count -gt 0) { Write-Output "live-check: FAILED - panic logged"; exit 1 }
if ($urls.Count -gt 0) { Write-Output "live-check: FAILED - a log line contains an address"; exit 1 }
Write-Output "live-check: ok - Zephium Custom pid $appId is running."

# Optional scripted batch checklist (T-1162, docs/fork-live-qa.md): the module
# named by LIVE_CHECKLIST, else scripts\fork\live\checklists\current.mjs when it
# exists. The runner closes this smoke-test instance, starts Zephium with
# --qa-control, drives the interface through Playwright and closes it again.
$checklist = $env:LIVE_CHECKLIST
if (-not $checklist) {
  $current = Join-Path $root "scripts\fork\live\checklists\current.mjs"
  if (Test-Path $current) { $checklist = $current }
}
if ($checklist) {
  Write-Output "live-check: running the scripted checklist"
  & node (Join-Path $root "scripts\fork\live\run.mjs") $checklist
  if ($LASTEXITCODE -ne 0) { Write-Output "live-check: FAILED - the scripted checklist failed (exit $LASTEXITCODE)"; exit 1 }
  Write-Output "live-check: ok - the scripted checklist passed; do the hands-on steps by hand."
} else {
  Write-Output "live-check: no scripted checklist (set LIVE_CHECKLIST or add checklists\current.mjs); continue with the batch checklist."
}
exit 0
