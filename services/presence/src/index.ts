// The Fenrir presence service (docs/fenrir-presence.md): which players use Fenrir Client, so
// Fenrir draws its mark before their names, over their heads and in the player list.
//
// A client proves it owns its Minecraft account the way servers check it: the service hands it a
// server id, the client tells Mojang's session server it joins that id, and the service asks
// Mojang whether that player joined it (`hasJoined`). Then it gets a token for a day, checks in
// every few minutes while it plays, and asks which of the players around it use Fenrir.
//
// Stored: each player's UUID, when they last checked in, and whether they show the mark. Players
// not seen for 30 days are forgotten.

export interface Env {
  DB: D1Database;
  /** A long random secret: signs server ids and tokens. */
  SESSION_SECRET: string;
}

// The types this file uses from the Workers runtime, so it needs no type package.
interface D1Database {
  prepare(query: string): D1PreparedStatement;
  batch(statements: D1PreparedStatement[]): Promise<unknown>;
}
interface D1PreparedStatement {
  bind(...values: unknown[]): D1PreparedStatement;
  all<T>(): Promise<{ results: T[] }>;
  run(): Promise<unknown>;
}
interface ScheduledController {
  scheduledTime: number;
}
interface ExecutionContext {
  waitUntil(promise: Promise<unknown>): void;
}

/** How long a token lasts. */
const TOKEN_SECONDS = 24 * 60 * 60;
/** A player checked in within this long counts as playing Fenrir now. */
const ONLINE_SECONDS = 15 * 60;
/** Players not seen for this long are forgotten. */
const FORGET_SECONDS = 30 * 24 * 60 * 60;
/** The most players one lookup answers for (D1 binds at most 100 values a query). */
const LOOKUP_MAX = 90;
const HAS_JOINED = "https://sessionserver.mojang.com/session/minecraft/hasJoined";

const UUID = /^[0-9a-f]{32}$/;
const NAME = /^[A-Za-z0-9_]{1,16}$/;

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8" },
  });
}
function fail(status: number, error: string): Response {
  return json({ error }, status);
}
function now(): number {
  return Math.floor(Date.now() / 1000);
}
/** A UUID as the service keeps it: 32 lowercase hex digits. */
function uuid(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const id = value.replace(/-/g, "").toLowerCase();
  return UUID.test(id) ? id : null;
}

async function hmac(secret: string, message: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signature = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(message));
  return [...new Uint8Array(signature)].map((b) => b.toString(16).padStart(2, "0")).join("");
}
/** Compares in constant time. */
function same(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

/** The server id a player is to join this minute: 40 hex digits only this service can make. */
async function serverId(env: Env, player: string, minute: number): Promise<string> {
  return (await hmac(env.SESSION_SECRET, `join.${player}.${minute}`)).slice(0, 40);
}

/** A token: `<uuid>.<expiry>.<signature>`. */
async function token(env: Env, player: string): Promise<{ token: string; expires: number }> {
  const expires = now() + TOKEN_SECONDS;
  const signature = await hmac(env.SESSION_SECRET, `token.${player}.${expires}`);
  return { token: `${player}.${expires}.${signature}`, expires };
}
/** The player a request's bearer token belongs to, if it is good. */
async function bearer(env: Env, request: Request): Promise<string | null> {
  const header = request.headers.get("authorization") ?? "";
  const [kind, value] = header.split(" ");
  if (kind !== "Bearer" || !value) return null;
  const [player, expires, signature] = value.split(".");
  if (!player || !UUID.test(player) || !expires || !signature) return null;
  if (Number(expires) < now()) return null;
  const expected = await hmac(env.SESSION_SECRET, `token.${player}.${expires}`);
  return same(expected, signature) ? player : null;
}

async function body(request: Request): Promise<Record<string, unknown> | null> {
  try {
    const value = await request.json();
    return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

async function route(request: Request, env: Env): Promise<Response> {
  const url = new URL(request.url);
  const path = url.pathname;
  if (request.method === "GET" && (path === "/" || path === "/v1/health")) {
    return json({ ok: true, service: "fenrir-presence" });
  }
  if (request.method !== "POST") return fail(405, "POST only");

  // 1. A server id for this player to join with Mojang.
  if (path === "/v1/session/start") {
    const b = await body(request);
    const player = uuid(b?.uuid);
    if (!player) return fail(400, "uuid");
    const minute = Math.floor(now() / 60);
    return json({ server_id: await serverId(env, player, minute) });
  }

  // 2. Mojang says the player joined it: a token for a day.
  if (path === "/v1/session/verify") {
    const b = await body(request);
    const player = uuid(b?.uuid);
    const name = typeof b?.name === "string" ? b.name : "";
    const given = typeof b?.server_id === "string" ? b.server_id : "";
    if (!player || !NAME.test(name) || !given) return fail(400, "uuid, name and server_id");
    const minute = Math.floor(now() / 60);
    const fresh = [minute, minute - 1, minute - 2];
    let issued = false;
    for (const m of fresh) {
      if (same(await serverId(env, player, m), given)) issued = true;
    }
    if (!issued) return fail(401, "server id expired");
    const answer = await fetch(
      `${HAS_JOINED}?username=${encodeURIComponent(name)}&serverId=${encodeURIComponent(given)}`,
    );
    if (answer.status !== 200) return fail(401, "not joined");
    const profile = (await answer.json()) as { id?: string };
    if (uuid(profile.id) !== player) return fail(401, "another account");
    return json(await token(env, player));
  }

  const player = await bearer(env, request);
  if (!player) return fail(401, "token");

  // 3. A check-in while playing: whether they show the mark.
  if (path === "/v1/presence") {
    const b = await body(request);
    const marked = b?.marked === false ? 0 : 1;
    await env.DB.prepare(
      `INSERT INTO players (uuid, last_seen, marked) VALUES (?1, ?2, ?3)
       ON CONFLICT (uuid) DO UPDATE SET last_seen = excluded.last_seen, marked = excluded.marked`,
    )
      .bind(player, now(), marked)
      .run();
    return json({ ok: true, next_in: 300 });
  }

  // 4. Which of these players play Fenrir now, and the mark each shows.
  if (path === "/v1/lookup") {
    const b = await body(request);
    const asked = Array.isArray(b?.uuids) ? (b!.uuids as unknown[]) : [];
    const ids = [...new Set(asked.map(uuid).filter((id): id is string => id !== null))].slice(
      0,
      LOOKUP_MAX,
    );
    if (ids.length === 0) return json({ players: [] });
    const marks = ids.map((_, i) => `?${i + 2}`).join(", ");
    const { results } = await env.DB.prepare(
      `SELECT uuid, mark FROM players WHERE marked = 1 AND last_seen >= ?1 AND uuid IN (${marks})`,
    )
      .bind(now() - ONLINE_SECONDS, ...ids)
      .all<{ uuid: string; mark: string }>();
    return json({ players: results });
  }

  return fail(404, "no such path");
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      return await route(request, env);
    } catch (error) {
      console.error(error);
      return fail(500, "server error");
    }
  },
  async scheduled(_controller: ScheduledController, env: Env, ctx: ExecutionContext): Promise<void> {
    ctx.waitUntil(
      env.DB.prepare("DELETE FROM players WHERE last_seen < ?1")
        .bind(now() - FORGET_SECONDS)
        .run(),
    );
  },
};
