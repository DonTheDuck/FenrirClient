# Fenrir Client

A free PvP client for Minecraft: Java Edition 26.3, built on Horizon (see `../NOTICE.md` and
`../PROVENANCE.md`). This folder holds Fenrir's own tools and notes; engine code stays in
`crates/` so it can keep up with Horizon.

## Test a build

- `Play-Fenrir.cmd` starts the game without signing in: single player and offline-mode servers.
- `Use-In-Launcher.cmd` copies the build into the Fenrir Launcher, which signs you in with Microsoft
  for online-mode servers.
- `dev-play.ps1` builds from source and starts the game (`-Server`, `-Name`, `-World`).

What Fenrir adds to Horizon is listed in [../docs/fenrir.md](../docs/fenrir.md).
