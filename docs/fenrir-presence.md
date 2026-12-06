# The Fenrir presence service

How Fenrir players see each other's wolf on **any** server, with no server plugin.

- The service is a small Cloudflare Worker in [`services/presence/`](../services/presence/), with
  a D1 (SQLite) database. It runs on Cloudflare's free plan.
- The game's side is `crates/horizon-client/src/game/network/fenrir_presence.rs`.
- The workflow [`fenrir-presence.yml`](../.github/workflows/fenrir-presence.yml) deploys it.

## How it works

1. **Proving the account.** The client asks the service for a one-time server id, then joins
   that id with Mojang, the same way it joins an online-mode server. The service asks Mojang
   (`hasJoined`) whether that account joined it. If Mojang says yes, the service hands back a
   signed token good for 24 hours. Nobody can claim someone else's account, and the service never
   sees a password or a Microsoft token.
2. **Checking in.** While the player is in a world with **Show me as Fenrir** on, the client checks
   in every 5 minutes. Turning the setting off tells the service at once, and the player stops
   being reported.
3. **Looking up.** The client sends the UUIDs in the player list (up to 90 at a time) and gets
   back the ones that checked in during the last 15 minutes with Show me as Fenrir on. Answers are
   kept for 10 minutes.
4. **The wolf** then goes before those names, over heads and in the player list. Servers that run
   the [Fenrir mark plugin](fenrir-mark.md) still work too; both sources add up.

If the service is down or unreachable, nothing breaks: the wolves just don't show, and the client
leaves the service alone for a few minutes before trying again.

### What it stores

One row per player: Minecraft UUID, last check-in time, whether they want to be shown, and which
mark they wear (`wolf` for everyone today). Names, IPs, servers and chat are never stored. Rows
for players not seen in 30 days are deleted every night.

### The API

| Call | Body | Answer |
| --- | --- | --- |
| `POST /v1/session/start` | `{uuid}` | `{server_id}` |
| `POST /v1/session/verify` | `{uuid, name, server_id}` | `{token, expires}` |
| `POST /v1/presence` (Bearer token) | `{marked}` | `{ok, next_in}` |
| `POST /v1/lookup` (Bearer token) | `{uuids: [...]}` | `{players: [{uuid, mark}]}` |
| `GET /v1/health` | | `{ok}` |

UUIDs are 32 hex digits without dashes. `mark` is there so cosmetics can come later without
changing the client's protocol.

## Setting it up

About 15 minutes. You need a Cloudflare account and admin on the GitHub repo.

### 1. The domain

1. In the Cloudflare dashboard, open **Domain Registration → Register Domains** and buy
   `fenrirclient.com`. It's added to your account as a zone automatically.
2. Nothing else to do for DNS: the deploy creates `api.fenrirclient.com` itself.

### 2. The database

1. Open **Storage & Databases → D1 SQL Database → Create**.
2. Name it `fenrir-presence`, location automatic, then **Create**.
3. Copy its **Database ID** (a long id with dashes).

### 3. The account ID

On the dashboard's home page, open the account menu (⋯ next to the account name) and choose
**Copy account ID**. It's also shown on any domain's Overview page, on the right.

### 4. An API token

1. Open **My Profile → API Tokens → Create Token**.
2. Pick the **Edit Cloudflare Workers** template.
3. Under **Permissions**, add **Account → D1 → Edit**.
4. Under **Account Resources**, pick your account. Under **Zone Resources**, pick
   `fenrirclient.com`.
5. **Continue to summary → Create Token**, and copy the token. Cloudflare shows it only once.

### 5. GitHub

In the repo, open **Settings → Secrets and variables → Actions**.

Under **Secrets**, add:

| Name | Value |
| --- | --- |
| `CLOUDFLARE_API_TOKEN` | the token from step 4 |
| `FENRIR_PRESENCE_SECRET` | a long random password (40+ characters) that signs the tokens. Keep it; changing it signs everyone out, nothing worse |

Under **Variables**, add:

| Name | Value |
| --- | --- |
| `CLOUDFLARE_ACCOUNT_ID` | the account ID from step 3 |
| `FENRIR_D1_ID` | the database ID from step 2 |

### 6. Deploy

Open **Actions → Fenrir presence service → Run workflow** on `base`. It:

1. creates the table,
2. deploys the Worker to `api.fenrirclient.com`,
3. sets the signing secret,
4. checks `https://api.fenrirclient.com/v1/health`.

The first time, the new address can take a few minutes to answer, so a warning at the last step
is fine. Open `https://api.fenrirclient.com/v1/health` in a browser later; it should say
`{"ok":true}`.

After that, any push to `services/presence/` on `base` deploys again on its own.

### 7. Try it

Two Fenrir players, both signed in, on the same server (any server, even vanilla). Within a few
seconds of seeing each other in the player list, each sees the other's wolf. Turning **Show me as
Fenrir** off hides your wolf from others within about 15 minutes. It's under **Fenrir mark** in
the mod menu.

## Costs and limits

Cloudflare's free plan allows 100,000 Worker requests a day. A playing client makes about one
request every 5 minutes, plus lookups as new players appear. That's roughly 300–400 a day for
someone who plays 6 hours, so the free plan covers a few hundred daily players. Beyond that,
Workers Paid is $5 a month for 10 million requests. D1's free allowance is far bigger than what
this uses.

## Testing against another service

Set `FENRIR_PRESENCE_URL` before starting the game (for example `http://localhost:8787` with
`npx wrangler dev` in `services/presence/`) and the client talks to that instead. For a local
run, put `SESSION_SECRET=anything` in `services/presence/.dev.vars`, and create the local table
with `npx wrangler d1 migrations apply fenrir-presence --local`.
