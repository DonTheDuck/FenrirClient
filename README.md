<p align="center">
  <img src="crates/horizon-theme/icons/horizon-64.png" alt="Fenrir" width="96">
</p>

<h1 align="center">Fenrir Client</h1>

<p align="center">
  <b>A free, open-source PvP client for Minecraft: Java Edition 26.3, written in Rust for high FPS.</b><br>
  Crystal PvP tools, a clean mod menu, HUD widgets and streamer protection, with no ads and no accounts of its own.
</p>

<p align="center">
  <sub>You need your own copy of Minecraft: Java Edition. Fenrir ships no Minecraft files.</sub>
</p>

## Why Fenrir

- **Fast.** Fenrir runs on a Rust rewrite of Minecraft instead of Java, built for modern CPUs, with FPS-first defaults.
- **Made for PvP.** Crystal and anchor optimizers, combat hitboxes, shield fixes and more, built in. Nothing to install.
- **Clean.** Right Shift opens a mod menu with a switch and a settings page for every mod.
- **Free and open.** No ads, no sponsors, no telemetry. The source is here.

## Features

Every feature has its own switch in the Right Shift menu, and its own settings.

### Crystal and PvP

- **Crystal Optimizer + Stay:** a crystal you hit stops blocking your next one at once, with adjustable linger time and server wait
- **Anchor Optimizer:** respawn anchors you set off turn into a ghost instantly
- **No Self Pop:** no totem particles on yourself
- **Shield Fixes:** instant shield block and break sounds, optional raise delay
- **Old damage tilt:** the camera tilt from before 1.19.4
- **Combat Hitboxes:** only nearby hitboxes, your target highlighted, optionally only with combat items
- **Hide stuck arrows**
- **Ping Equalizer:** `/pe add`, `/pe total`, `/pe off`, `/pe status`; every change is announced in chat, and servers can turn it off
- **1.8 combat feel:** 1.8.9 animations and hit sounds, and 1.8 rules in worlds you host

### HUD

FPS, clicks per second, keystrokes, armour durability, potion effects, coordinates, ping, reach, combo counter, speed, clock, held item count and server address. Move and resize them in the HUD editor.

### Visuals

- Custom crosshair (six shapes, size, gap, thickness, colour, outline, dot)
- Custom block outline and hit colour
- **Motion blur:** strength, only while turning, a sharp area around the crosshair, the same at any FPS
- **2D items:** dropped items as flat icons
- **Food & saturation:** saturation on the hunger bar, a preview of what held food restores, food values in tooltips
- Fullbright, clear water and lava, lower fire, shield and totem size, enchantment glint colour
- Enchantment levels as numbers, client-side time of day and weather

### Chat

Timestamps, compact chat, click to copy, Ctrl+F search, and **Hide chat** until you open it.

### Streamer

- **Stream safe:** on-screen coordinates shifted by a secret offset, and block textures that don't give your base away
- **Name spoof:** `/fenrir name <name>` shows your name as another on your screen
- **Steve skin:** your own skin shows as Steve on your screen

### Servers

- Microsoft sign-in through the Fenrir Launcher
- Join servers from 1.20.2 to 26.2 as well as 26.3
- The Fenrir wolf before Fenrir players' names, over heads and in the player list, on any server (see [docs/fenrir-mark.md](docs/fenrir-mark.md) and [docs/fenrir-presence.md](docs/fenrir-presence.md))

## Install

1. Install Minecraft: Java Edition 26.3 and start it once in the official launcher.
2. Download the **Fenrir Launcher**, sign in with your Microsoft account and press Play.

Releases are coming soon.

## Build from source

You need Rust (see `tools/ci/rust-version`) and, on Linux, `libasound2-dev libudev-dev`.

```sh
cargo build --release -p horizon-game          # the game
cargo build --release --manifest-path launcher/Cargo.toml   # the launcher
```

Fenrir's own notes live in [docs/fenrir.md](docs/fenrir.md) and [fenrir/](fenrir/).

## Credits

Fenrir is built on **[Horizon](https://github.com/horizon-rust/horizon)**, a Rust rewrite of Minecraft: Java Edition by the Horizon Team, used under the LGPL-3.0-or-later. See [NOTICE.md](NOTICE.md) and [PROVENANCE.md](PROVENANCE.md).

Fenrir's PvP features build on these mods, credited in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md):

- Marlow's Crystal Optimizer and Crystal Stay
- Hero's Anchor Optimizer
- No Self Pop
- Combat Hitboxes+
- Shield Fixes
- Ravenclaw's Ping Equalizer

## License

LGPL-3.0-or-later, as Horizon. See [LICENSE](LICENSE).

Fenrir is not affiliated with Mojang or Microsoft. Minecraft is a trademark of Mojang.
