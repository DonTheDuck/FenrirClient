# Fenrir Client: build the game and play on an offline-mode server, with no Microsoft sign-in.
#
# Use this to test Fenrir before its own sign-in is approved by Mojang. Online-mode servers
# (most public ones) will refuse you; offline-mode servers (online-mode=false, like a local
# test server) let you in under the name you pass.
#
# Needs: Rust (rustup), JDK 25, and Minecraft: Java Edition 26.3 played once in the official
# launcher (Fenrir builds its resources from your own copy).
#
# Usage, from the repository root in PowerShell:
#   .\fenrir\dev-play.ps1                                 # joins localhost:25565 as FenrirDev
#   .\fenrir\dev-play.ps1 -Server 192.168.1.20 -Name Duck
#   .\fenrir\dev-play.ps1 -World TestWorld               # single player instead of a server

param(
    [string]$Server = "localhost:25565",
    [string]$Name = "FenrirDev",
    [string]$World = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$resources = Join-Path $root ".local\horizon-client\26.3"
$scratch = Join-Path $env:LOCALAPPDATA "FenrirDev"
$gameDir = Join-Path $scratch "game"
New-Item -ItemType Directory -Force -Path $gameDir, (Join-Path $scratch "home"), (Join-Path $scratch "launcher") | Out-Null

if (-not $SkipBuild) {
    Write-Host "Building the game and the resource preparer (first build takes a while)..."
    cargo build --locked --profile fast -p horizon-game -p horizon-prepare
    if ($LASTEXITCODE -ne 0) { throw "Build failed." }
}

$prepare = Join-Path $root "target\fast\horizon-prepare.exe"
$game = Join-Path $root "target\fast\horizon-client.exe"

& $prepare --check --output $resources | Out-Null
if ($LASTEXITCODE -ne 0) {
    # The preparer needs the pinned 26.3 server jar; fetch it from Mojang once.
    $serverJar = Join-Path $root ".local\server-26.3.jar"
    if (-not (Test-Path $serverJar)) {
        Write-Host "Downloading Mojang's 26.3 server jar..."
        $manifest = Invoke-RestMethod "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
        $entry = $manifest.versions | Where-Object { $_.id -eq "26.3" }
        $version = Invoke-RestMethod $entry.url
        Invoke-WebRequest $version.downloads.server.url -OutFile $serverJar
    }
    Write-Host "Preparing resources from your own Minecraft 26.3 install..."
    & $prepare --prepare --complete --server-jar $serverJar --output $resources
    if ($LASTEXITCODE -ne 0) { throw "Preparing resources failed. Play 26.3 once in the official launcher, and check JDK 25 is installed." }
}

# Keep test runs away from real player data (see CLAUDE.md, "Keep your runs away from real player data").
$env:HORIZON_HOME = Join-Path $scratch "home"
$env:HORIZON_LAUNCHER_HOME = Join-Path $scratch "launcher"
$env:HORIZON_LAUNCHER_NO_SELF_UPDATE = "1"

$gameArgs = @("--resources", $resources, "--game-dir", $gameDir, "--name", $Name)
if ($World -ne "") {
    $gameArgs += @("--world", $World)
} else {
    $gameArgs += @("--server", $Server)
}
Write-Host "Starting Fenrir Client as $Name..."
& $game @gameArgs
