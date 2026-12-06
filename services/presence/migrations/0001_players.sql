-- Fenrir players the presence service has seen (docs/fenrir-presence.md).
-- uuid: the Minecraft profile id, 32 lowercase hex digits without dashes.
-- last_seen: Unix seconds of the last check-in.
-- marked: 1 while the player shows the Fenrir mark ("Show me as Fenrir").
-- mark: which mark they show; "wolf" for everyone now, room for badges and cosmetics later.
CREATE TABLE players (
    uuid TEXT PRIMARY KEY NOT NULL,
    last_seen INTEGER NOT NULL,
    marked INTEGER NOT NULL DEFAULT 1,
    mark TEXT NOT NULL DEFAULT 'wolf'
);
CREATE INDEX players_last_seen ON players (last_seen);
