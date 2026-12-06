# The Fenrir mark: the wolf before Fenrir players' names

Fenrir draws a small wolf before a player's name over their head when that player uses Fenrir, as
Lunar and Badlion do for theirs. This page lays out how it works today, what a server does to
support it, and the plan for showing it everywhere.

## What works today

| Where | Who gets the wolf |
| --- | --- |
| Any server, single player | You, over your own head (third person, F5) |
| A server running the Fenrir mark plugin | Every Fenrir player on that server |
| Any other server | Only you |

A client can't tell on its own who else uses Fenrir: vanilla servers don't pass that between
players. Something has to tell it. Today that is the server; later it can be a Fenrir service
(see "The plan").

The wolf has its own switch: **Fenrir mark** in the Right Shift menu (Visuals), on by default.

## The protocol

Two plugin channels, carried in `minecraft:custom_payload`:

| Channel | Direction | Body |
| --- | --- | --- |
| `fenrir:hello` | client → server, once on joining | Fenrir's version, UTF-8 (at most 64 bytes) |
| `fenrir:users` | server → client, whenever the list changes | VarInt count, then each player's UUID as 16 big-endian bytes |

- On joining, the client first sends `minecraft:register` with `fenrir:users` and `fenrir:hello`
  (NUL-separated), so Bukkit, Paper and Fabric servers know it takes them, then `fenrir:hello`.
- `fenrir:users` is the whole list each time, not a change: the client replaces what it had.
  It reads at most 4,096 UUIDs.
- The client clears the list on every join (a new server, a server switch behind a proxy).
- A server that sends nothing is fine: the client shows only its own wolf.

Client code:
- [`game/interface/fenrir_extras.rs`](../crates/horizon-client/src/game/interface/fenrir_extras.rs):
  the channels, the list (`fenrir_users_payload`), the hello, and which names get the wolf
  (`fenrir_name_mark`).
- [`game/interface/names.rs`](../crates/horizon-client/src/game/interface/names.rs): where the wolf
  is drawn before the name.
- The wolf's pixels are `FENRIR_MARK` in `fenrir_extras.rs` (8 × 8, cyan with a pink nose).

## The server plugin

[`fenrir/server-plugin/`](../fenrir/server-plugin/) holds a small example Paper plugin, FenrirMark,
that does all of the server's part:

1. Listens on `fenrir:hello` and remembers which online players sent it.
2. Forgets a player when they leave.
3. Each time the list changes, sends it on `fenrir:users` to every Fenrir player online.

Build it with `gradle build` (Java 21+) after setting `paperVersion` in `gradle.properties` to your
server's Paper API, and put the jar from `build/libs/` in the server's `plugins/` folder.

Things a production version would add:
- **Proxies (Velocity, BungeeCord):** run the logic on the proxy, so the list covers every backend
  and survives server switches. The protocol is the same.
- **Folia:** send from each player's own region scheduler instead of the main thread.
- **Opt-out:** a player who doesn't want to be marked could say so in `fenrir:hello`; the protocol
  leaves room (the body can grow, the client ignores what it doesn't read).

## The plan

1. **Now:** your own wolf, and servers that run the plugin. Start with your own PvP server.
2. **Next: a Fenrir presence service,** so the wolf shows on every server.
   - The client, signed in, tells a small Fenrir web service "this Minecraft account plays Fenrir",
     proving it with Mojang's session check (`sessionserver.mojang.com/session/minecraft/join` and
     `hasJoined`), the same check servers use, so nobody can mark someone else.
   - On a server, the client asks the service which of the players it sees are Fenrir players, in
     batches, and caches the answer.
   - The service keeps only UUIDs and a last-seen time, and forgets players after some weeks
     without Fenrir.
   - Needs: a host (a small server or a serverless function and a database), a domain, and a
     privacy note in the launcher. It is the only part that costs money to run.
   - Its address goes in `horizon-addresses` (Horizon's rule for every outside service), and the
     whole feature stays behind the Fenrir mark switch.
3. **Later:** what the service makes possible: Fenrir cosmetics (capes, wings), friends lists,
   badges for supporters or staff, each a choice to make on its own.

## Decisions still open

- Where the presence service runs and who pays for it.
- Whether marking is on by default for everyone, or a player chooses to be marked (privacy).
- Whether the wolf has variants (staff, supporter, partner) and how they are granted.
