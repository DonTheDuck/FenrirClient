//! The Fenrir presence service's client (docs/fenrir-presence.md): while this player is in a world
//! signed in, a thread of its own proves the account to the service (Mojang's session check), checks
//! in every few minutes ("Show me as Fenrir"), and asks which of the players around use Fenrir, so
//! the wolf goes before their names over their heads and in the player list.
//!
//! Nothing here blocks the game: requests go to the thread, answers come back on a channel, and a
//! service that doesn't answer only leaves the wolves off.
use crate::game::Game;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the service answers; `FENRIR_PRESENCE_URL` changes it (a test service).
const SERVICE: &str = "https://api.fenrirclient.com";
/// How often a playing client checks in.
const CHECK_IN: Duration = Duration::from_secs(300);
/// How long an answer about a player holds before it is asked again.
const KNOWN_FOR: Duration = Duration::from_secs(600);
/// The most players one lookup asks about (the service's limit).
const LOOKUP_MAX: usize = 90;

enum Ask {
    CheckIn { marked: bool },
    Lookup(Vec<u128>),
}

/// The thread's side of the game.
#[derive(Default)]
pub(in crate::game) struct Presence {
    asks: Option<Sender<Ask>>,
    answers: Option<Receiver<Vec<(u128, bool)>>>,
    /// What the service said of each player, and when.
    known: HashMap<u128, (bool, Instant)>,
    /// Players asked about and not answered yet.
    asked: HashMap<u128, Instant>,
    last_check_in: Option<(Instant, bool)>,
    last_lookup: Option<Instant>,
    /// The account the thread signed in as (`auth::generation`).
    generation: u64,
    /// What the thread did last, for `/fenrir presence`.
    status: Arc<Mutex<String>>,
}

/// Sets the status `/fenrir presence` shows, and logs it when it changes.
fn report(status: &Mutex<String>, now: String) {
    let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
    if *s != now {
        log::info!("Fenrir presence: {now}");
        *s = now;
    }
}

impl Presence {
    /// Whether the service says `uuid` plays Fenrir.
    pub(in crate::game) fn plays_fenrir(&self, uuid: u128) -> bool {
        self.known.get(&uuid).is_some_and(|(fenrir, _)| *fenrir)
    }

    fn start(&mut self) -> bool {
        let generation = horizon_client::auth::generation();
        if self.asks.is_some() && self.generation == generation {
            return true;
        }
        // Another account: a new thread signs it in, and what the old one knew goes.
        *self = Self {
            generation,
            ..Self::default()
        };
        let Some(session) = horizon_client::auth::current() else {
            report(&self.status, "not signed in to a Microsoft account".into());
            return false;
        };
        let (asks, inbox) = channel::<Ask>();
        let (outbox, answers) = channel();
        let spawned = std::thread::Builder::new()
            .name("fenrir-presence".into())
            .spawn({
                let status = Arc::clone(&self.status);
                move || run(&session, &inbox, &outbox, &status)
            });
        if spawned.is_err() {
            return false;
        }
        self.asks = Some(asks);
        self.answers = Some(answers);
        true
    }
}

fn service() -> String {
    std::env::var("FENRIR_PRESENCE_URL").unwrap_or_else(|_| SERVICE.to_owned())
}
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("Fenrir/", env!("CARGO_PKG_VERSION")))
        .build()
}
fn uuid_hex(uuid: u128) -> String {
    format!("{uuid:032x}")
}

/// The thread: a token when first needed (and again when it runs out), then each request.
fn run(
    session: &horizon_client::auth::AuthSession,
    inbox: &Receiver<Ask>,
    outbox: &Sender<Vec<(u128, bool)>>,
    status: &Mutex<String>,
) {
    report(status, format!("connecting to {}", service()));
    let agent = agent();
    let base = service();
    let mut token: Option<(String, u64)> = None;
    let mut failed_until: Option<Instant> = None;
    for ask in inbox {
        // After a failure, the service is left alone for a while.
        if failed_until.is_some_and(|t| Instant::now() < t) {
            if let Ask::Lookup(ids) = ask {
                let _ = outbox.send(ids.into_iter().map(|id| (id, false)).collect());
            }
            continue;
        }
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if token.as_ref().is_none_or(|(_, expires)| *expires < unix + 60) {
            token = match sign_in(&agent, &base, session) {
                Ok(t) => {
                    report(status, "signed in".into());
                    Some(t)
                }
                Err(e) => {
                    report(status, format!("sign-in failed: {e} (trying again in 5 minutes)"));
                    None
                }
            };
        }
        let Some((bearer, _)) = &token else {
            failed_until = Some(Instant::now() + Duration::from_secs(300));
            if let Ask::Lookup(ids) = ask {
                let _ = outbox.send(ids.into_iter().map(|id| (id, false)).collect());
            }
            continue;
        };
        let auth = format!("Bearer {bearer}");
        match ask {
            Ask::CheckIn { marked } => {
                let sent = agent
                    .post(&format!("{base}/v1/presence"))
                    .set("Authorization", &auth)
                    .set("Content-Type", "application/json")
                    .send_string(&serde_json::json!({ "marked": marked }).to_string());
                match sent {
                    Ok(_) => report(status, format!("checked in (Show me as Fenrir: {})", if marked { "on" } else { "off" })),
                    Err(ureq::Error::Status(401, _)) => token = None,
                    Err(e) => report(status, format!("check-in failed: {e}")),
                }
            }
            Ask::Lookup(ids) => {
                let asked: Vec<String> = ids.iter().map(|id| uuid_hex(*id)).collect();
                let answer = agent
                    .post(&format!("{base}/v1/lookup"))
                    .set("Authorization", &auth)
                    .set("Content-Type", "application/json")
                    .send_string(&serde_json::json!({ "uuids": asked }).to_string())
                    .map_err(|e| report(status, format!("lookup failed: {e}")))
                    .ok()
                    .and_then(|r| r.into_string().ok())
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
                let fenrir: Vec<u128> = answer
                    .as_ref()
                    .and_then(|a| a.get("players"))
                    .and_then(|p| p.as_array())
                    .map(|players| {
                        players
                            .iter()
                            .filter_map(|p| p.get("uuid")?.as_str())
                            .filter_map(|u| u128::from_str_radix(u, 16).ok())
                            .collect()
                    })
                    .unwrap_or_default();
                if answer.is_none() {
                    failed_until = Some(Instant::now() + Duration::from_secs(120));
                }
                let _ = outbox.send(ids.iter().map(|id| (*id, fenrir.contains(id))).collect());
            }
        }
    }
}

/// Proves the account to the service: its server id, joined with Mojang, checked by the service.
fn sign_in(
    agent: &ureq::Agent,
    base: &str,
    session: &horizon_client::auth::AuthSession,
) -> Result<(String, u64), String> {
    let uuid = uuid_hex(session.uuid);
    let json = |r: Result<ureq::Response, ureq::Error>, step: &str| -> Result<serde_json::Value, String> {
        let body = r.map_err(|e| format!("{step}: {e}"))?.into_string().map_err(|e| format!("{step}: {e}"))?;
        serde_json::from_str(&body).map_err(|_| format!("{step}: not JSON: {}", body.chars().take(120).collect::<String>()))
    };
    let start = json(
        agent
            .post(&format!("{base}/v1/session/start"))
            .set("Content-Type", "application/json")
            .send_string(&serde_json::json!({ "uuid": uuid }).to_string()),
        "start",
    )?;
    let server_id = start
        .get("server_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("start: no server_id in {start}"))?
        .to_owned();
    horizon_client::auth::join_server(session, &server_id).map_err(|e| format!("Mojang join: {e:?}"))?;
    let verified = json(
        agent
            .post(&format!("{base}/v1/session/verify"))
            .set("Content-Type", "application/json")
            .send_string(
                &serde_json::json!({
                    "uuid": uuid,
                    "name": session.name,
                    "server_id": server_id,
                })
                .to_string(),
            ),
        "verify",
    )?;
    let token = verified.get("token").and_then(|v| v.as_str());
    let expires = verified.get("expires").and_then(|v| v.as_u64());
    match (token, expires) {
        (Some(t), Some(e)) => Ok((t.to_owned(), e)),
        _ => Err(format!("verify: unexpected answer {verified}")),
    }
}

impl Presence {
    /// `/fenrir presence`: what the thread did last, and what it learned.
    pub(in crate::game) fn summary(&self) -> String {
        let status = self.status.lock().map_or_else(|e| e.into_inner().clone(), |s| s.clone());
        let fenrir = self.known.values().filter(|(f, _)| *f).count();
        format!(
            "Fenrir presence: {}. Players looked up: {}, playing Fenrir: {fenrir}.",
            if status.is_empty() { "not started (join a server)" } else { &status },
            self.known.len()
        )
    }
}

impl Game<'_> {
    /// Each client tick in a world: check in, ask about players not known yet, take answers.
    pub(in crate::game) fn fenrir_presence_tick(&mut self) {
        let f = self.settings.extras.pvp.fenrir;
        if (!f.name_mark && !f.show_me) || self.remote.is_none() {
            return;
        }
        if !self.fenrir.presence.start() {
            return;
        }
        let now = Instant::now();
        let p = &mut self.fenrir.presence;
        if let Some(answers) = &p.answers {
            for batch in answers.try_iter() {
                for (id, fenrir) in batch {
                    p.asked.remove(&id);
                    p.known.insert(id, (fenrir, now));
                }
            }
        }
        // Check in every few minutes, and at once when "Show me as Fenrir" changes.
        let due = p
            .last_check_in
            .is_none_or(|(at, marked)| now.duration_since(at) >= CHECK_IN || marked != f.show_me);
        if due && let Some(asks) = &p.asks {
            let _ = asks.send(Ask::CheckIn { marked: f.show_me });
            p.last_check_in = Some((now, f.show_me));
        }
        if !f.name_mark {
            return;
        }
        // Players in the list the service hasn't answered about lately, a batch every 2 seconds.
        if p.last_lookup.is_some_and(|t| now.duration_since(t) < Duration::from_secs(2)) {
            return;
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let own = remote.profile;
        let p = &mut self.fenrir.presence;
        p.asked.retain(|_, at| now.duration_since(*at) < Duration::from_secs(30));
        let wanted: Vec<u128> = remote
            .tab_players
            .keys()
            .copied()
            .filter(|id| *id != own && !p.asked.contains_key(id))
            .filter(|id| {
                p.known
                    .get(id)
                    .is_none_or(|(_, at)| now.duration_since(*at) >= KNOWN_FOR)
            })
            .take(LOOKUP_MAX)
            .collect();
        if wanted.is_empty() {
            return;
        }
        if let Some(asks) = &p.asks {
            for id in &wanted {
                p.asked.insert(*id, now);
            }
            let _ = asks.send(Ask::Lookup(wanted));
            p.last_lookup = Some(now);
        }
    }
}
