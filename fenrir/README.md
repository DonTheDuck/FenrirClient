# Fenrir Client

A free PvP client for Minecraft: Java Edition 26.3, built on Horizon (see `../NOTICE.md` and
`../PROVENANCE.md`). This folder holds Fenrir's own tools and notes; engine code stays in
`crates/` so it can keep up with Horizon.

## Test without signing in

Until Fenrir's Microsoft sign-in is approved by Mojang, test on offline-mode servers
(`online-mode=false`) or in single player:

```powershell
.\fenrir\dev-play.ps1                          # localhost:25565 as FenrirDev
.\fenrir\dev-play.ps1 -Server 192.168.1.20 -Name Duck
.\fenrir\dev-play.ps1 -World TestWorld         # single player
```

You need Rust, JDK 25, and Minecraft 26.3 played once in the official launcher.

## What Fenrir has changed so far

- Hot-pink vaporwave palette and a neon sunset sky (`crates/horizon-theme`).
- "Fenrir Client" window titles, boot wordmark and English menu names.
- Accepts Mojang's current 26.3 game files (`research-lock.json`).

## Not done yet

- The launcher is still Horizon's (name, install folder, updates).
- Horizon's online services are still wired in (cosmetics, telemetry, mod registry, Discord
  presence, the official server). Fenrir must not use them; they get replaced or switched off next.
- Fenrir's own Microsoft app ID (needs Mojang's App ID review).
- Languages other than English still say Horizon.
