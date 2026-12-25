# Runs a test program from a folder of the user profile. The cache tests of
# zephium-blocker make their folders where they start and change the owner of
# them, which Windows refuses under C:\Project on this computer (FND-027).
$program, $rest = $args
$folder = Join-Path $env:LOCALAPPDATA "Temp\zephium-blocker-tests"
New-Item -ItemType Directory -Force $folder | Out-Null
$program = (Resolve-Path $program).Path
Set-Location $folder
& $program @rest
exit $LASTEXITCODE
