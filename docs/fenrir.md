# Fenrir's PvP features

**Mod menu:** Right Shift in game opens a grid of tiles in three tabs (PvP, HUD, Visuals): a click
turns a feature on or off, a right click opens its settings; buttons open the HUD editor and all
settings (`crates/horizon-client/src/game/interface/fenrir_menu.rs`). Settings and the HUD editor opened
from the menu go back to it when closed. Number settings are sliders.

Options → Horizon Settings... → **PvP & HUD...**, first section **Fenrir**. Stored in
`horizon-extras.txt` (`fenrir*` keys). Code: settings in `crates/horizon-client-render/src/pvp.rs`
(`Fenrir`), game glue in `crates/horizon-client/src/game/entities/fenrir.rs`.

| Feature | Default | From |
|---|---|---|
| Crystal optimizer: a crystal you hit stops blocking your aim and your next crystal at once; it comes back if the server didn't break it (an acknowledged later block action with the crystal still there, or the wait running out: auto = ceil(ping × 1.5 / 50) + 6 ticks, 8 to 30) | on | Crystal Optimizer + Stay |
| Crystal linger: a broken crystal stays drawn 0–200 ticks, from your hit or from the server's removal | 3 ticks from the hit | Crystal Optimizer + Stay |
| Server opt-out: `marlowcrystal:opt_out` turns the optimizer off for the connection (the linger stays), answered with `opt_out_ack`; `challenge` is answered; `version` is sent on join | — | Marlow's Crystal Optimizer protocol |
| Anchor optimizer: a charged respawn anchor you set off outside the Nether (no glowstone going in, not sneaking, ping above 25 ms) leaves your level at once, as a block prediction the server settles | on | HerosAnchorOptimizer |
| No self pop: no totem particles on yourself | on | No Self Pop |
| Shield fixes: the block or break sound of your hit on a raised shield facing you, at once | on | Shield Fixes |
| Old damage tilt: the camera tilts the same way on every hit | on | written from scratch |
| Combat hitboxes: F3+B hitboxes within a range (72), the target and a just-hit entity in the target colour, raised shields orange, pearls by thrower (yours blue, others red), no firework boxes; optionally only with a combat item | on (needs F3+B) | Combat Hitboxes+ |
| Hide stuck arrows and stingers | off | Combat Hitboxes+ |
| Stream safe: shown coordinates (F3, targeted block and fluid, the HUD widget) move by a random offset (multiples of 128, 250 000 to 5 000 000, new each launch, scaled for the Nether); block models pick no position-based variant and plants don't shift (bamboo and pointed dripstone keep theirs) | off | StreamSafe Coords |
| Ping Equalizer: `/pe add <ms>` (0–400) delays your packets, half out and half in; `/pe total <ms>` holds your ping at a target, measured with its own ping requests (median of 5, smoothed); `/pe off`, `/pe status`. Each change is said in public chat (blocked with chat on commands only); `ravenclawspingequalizer:control` lets a server turn it off, `state_query` is answered; off on every new server | on (off until a command) | Ravenclaw's Ping Equalizer |
| Older servers: servers of 1.20.2 to 26.2 can be joined, their packets translated (Horizon's protocol adapter), the version read from the status ping | on | does what ViaFabricPlus does (no code from it) |

## FPS-first settings

Applied once (`fenrirFpsTuned`): render and simulation distance at most 8, VSync off, no frame cap, no
clouds or entity shadows, fullbright on. Change any of them back in Options; they are not applied again.
The PvP preset also turns fullbright on.
