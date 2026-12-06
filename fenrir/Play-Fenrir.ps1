# Fenrir Client test build: prepares the game files from your own Minecraft once, then starts Fenrir.
#
# Started this way there is no Microsoft sign-in: single player and offline-mode servers work. To join
# online-mode servers, run Use-In-Launcher.cmd and play from the Fenrir Launcher, signed in.
#
# Needs: Minecraft: Java Edition 26.3 played once in the official launcher (its Java runtime prepares the
# game files with the exporters shipped beside this script).
#
# Run this script (or Play-Fenrir.cmd) the first time: it prepares the game files into
# .local\horizon-client\26.3 beside the game, where horizon-client.exe also finds them when started directly.
#
#   .\Play-Fenrir.ps1                                  # title screen
#   .\Play-Fenrir.ps1 -World TestWorld                 # straight into a single-player world
#   .\Play-Fenrir.ps1 -Server localhost:25565 -Name Duck
#   .\Play-Fenrir.ps1 -Resources <folder>              # reuse game files another Horizon install prepared
#   .\Play-Fenrir.ps1 -Launcher                        # put this build into the Fenrir Launcher, to play signed in

param(
    [string]$Name = "FenrirDev",
    [string]$Server = "",
    [string]$World = "",
    [string]$Resources = "",
    [switch]$Launcher
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$resources = if ($Resources -ne "") { $Resources } else { Join-Path $root ".local\horizon-client\26.3" }
$data = Join-Path $env:LOCALAPPDATA "FenrirClient"
$gameDir = Join-Path $data "game"
New-Item -ItemType Directory -Force -Path $gameDir, (Join-Path $data "home") | Out-Null

# An update delivered in pieces (horizon-client.exe.part0, part1, ... and horizon-client.exe.sha256):
# join them into the new game, check it, and remove the pieces.
$parts = Get-ChildItem $root -Filter "horizon-client.exe.part*" | Sort-Object { [int]($_.Name -replace '.*part', '') }
$expected = Join-Path $root "horizon-client.exe.sha256"
if ($parts -and (Test-Path $expected)) {
    Write-Host "Applying the Fenrir update..."
    $new = Join-Path $root "horizon-client.exe.new"
    $out = [System.IO.File]::Create($new)
    foreach ($part in $parts) { $bytes = [System.IO.File]::ReadAllBytes($part.FullName); $out.Write($bytes, 0, $bytes.Length) }
    $out.Close()
    $want = (Get-Content $expected -Raw).Trim().ToLower()
    if ((Get-FileHash $new -Algorithm SHA256).Hash.ToLower() -eq $want) {
        Move-Item -Force $new (Join-Path $root "horizon-client.exe")
        $parts | Remove-Item
        Remove-Item $expected
    } else {
        Remove-Item $new
        Write-Host "The update's pieces don't match; starting the current version."
    }
}

# A build for x86-64-v3 CPUs (CPU.txt) needs AVX2: say so plainly instead of crashing.
$cpuFile = Join-Path $root "CPU.txt"
if ((Test-Path $cpuFile) -and (Get-Content $cpuFile -Raw).Trim() -eq "x86-64-v3") {
    Add-Type -Namespace Fenrir -Name Cpu -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool IsProcessorFeaturePresent(uint feature);'
    # PF_AVX2_INSTRUCTIONS_AVAILABLE
    if (-not [Fenrir.Cpu]::IsProcessorFeaturePresent(40)) {
        Write-Host "This Fenrir build needs a CPU with AVX2 (most CPUs from 2015 on). Ask for the x86-64 build."
        Read-Host "Press Enter to close"
        exit 1
    }
}

$prepare = Join-Path $root "horizon-prepare.exe"
$game = Join-Path $root "horizon-client.exe"

& $prepare --root $root --check --output $resources | Out-Null
if ($LASTEXITCODE -ne 0 -and $Resources -eq "") {
    # Reuse game files a Horizon install already prepared, if this preparer accepts them as complete
    # and current (same layout and output version): no JDK and no new preparing needed.
    $versions = Join-Path $env:APPDATA "horizon-launcher\versions"
    if (Test-Path $versions) {
        $candidates = Get-ChildItem $versions -Directory | Sort-Object LastWriteTime -Descending |
            ForEach-Object { Join-Path $_.FullName ".local\horizon-client\26.3" } |
            Where-Object { Test-Path (Join-Path $_ "horizon-resources.json") }
        foreach ($candidate in $candidates) {
            & $prepare --root $root --check --output $candidate | Out-Null
            if ($LASTEXITCODE -eq 0) {
                Write-Host "Using the game files Horizon prepared: $candidate"
                $resources = $candidate
                break
            }
        }
    }
    & $prepare --root $root --check --output $resources | Out-Null
}
if ($LASTEXITCODE -ne 0) {
    $serverJar = Join-Path $data "server-26.3.jar"
    if (-not (Test-Path $serverJar)) {
        Write-Host "Downloading Mojang's 26.3 server jar (needed once to prepare the game files)..."
        $manifest = Invoke-RestMethod "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
        $entry = $manifest.versions | Where-Object { $_.id -eq "26.3" }
        $version = Invoke-RestMethod $entry.url
        Invoke-WebRequest $version.downloads.server.url -OutFile $serverJar
    }
    Write-Host "Preparing the game files from your own Minecraft 26.3 install (a few minutes, once)..."
    & $prepare --root $root --prepare --complete --server-jar $serverJar --output $resources
    if ($LASTEXITCODE -ne 0) {
        Write-Host ""
        Write-Host "Preparing failed. Check that Minecraft 26.3 has been played once in the official launcher,"
        Write-Host "then send the text above to whoever gave you this build."
        Read-Host "Press Enter to close"
        exit 1
    }
}

# -Launcher: this build becomes the Fenrir Launcher's installed version, so its Play signs you in with
# your Microsoft account and online-mode servers let you join. Run it again after each update.
if ($Launcher) {
    $tag = "v2026.12.6"
    $versions = Join-Path $env:APPDATA "fenrir-launcher\versions"
    $dest = Join-Path $versions $tag
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Write-Host "Copying this build into the Fenrir Launcher ($dest)..."
    robocopy $root $dest /E /NFL /NDL /NJH /NJS /NP /XF "horizon-client.exe.part*" "horizon-client.exe.sha256" | Out-Null
    if ($LASTEXITCODE -ge 8) {
        Write-Host "Copying failed (robocopy $LASTEXITCODE). Close the game and the launcher, then try again."
        Read-Host "Press Enter to close"
        exit 1
    }
    $prepared = Join-Path $dest ".local\horizon-client\26.3"
    if ($resources -ne (Join-Path $root ".local\horizon-client\26.3") -and -not (Test-Path (Join-Path $prepared "horizon-resources.json"))) {
        robocopy $resources $prepared /E /NFL /NDL /NJH /NJS /NP | Out-Null
    }
    New-Item -ItemType File -Force -Path (Join-Path $dest ".installed") | Out-Null
    Write-Host ""
    Write-Host "Done. Open the Fenrir Launcher, sign in with Microsoft (Accounts), and press Play."
    Read-Host "Press Enter to close"
    exit 0
}

$env:HORIZON_HOME = Join-Path $data "home"

Set-Location $root
$gameArgs = @("--resources", $resources, "--game-dir", $gameDir, "--name", $Name)
if ($World -ne "") { $gameArgs += @("--world", $World) }
elseif ($Server -ne "") { $gameArgs += @("--server", $Server) }

Write-Host "Starting Fenrir Client as $Name..."
& $game @gameArgs
