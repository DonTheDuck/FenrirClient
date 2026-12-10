//! Fenrir's streamer and look extras in the game: the name spoof and `/fenrir name`, the Fenrir
//! mark before names over heads (yours, and players a server says play Fenrir), and what motion
//! blur blends each frame. Steve skin is in `update_remote_skins`, hide chat in `draw_chat`,
//! 2D items in `item_entity_geometry`, motion blur's pass in `gfx/motion_blur.rs`.
use crate::game::Game;
use horizon_client::text::Text;

/// The Fenrir wolf, 8 text pixels square, drawn before a name.
pub(super) const FENRIR_MARK: horizon_hooks::players::Mark = horizon_client::pvp::FENRIR_MARK;

/// The channel a server tells Fenrir players apart on: a list of UUIDs (16 bytes each, a
/// VarInt count first), all of them each time. A server learns who plays Fenrir from
/// `fenrir:hello`, sent on joining.
pub(super) const CHANNEL_USERS: &str = "fenrir:users";
pub(super) const CHANNEL_HELLO: &str = "fenrir:hello";

impl Game<'_> {
    /// Each client tick in a world: the name the screen swaps for the player's own.
    pub(in crate::game) fn fenrir_extras_tick(&mut self) {
        let names = self
            .settings
            .extras
            .pvp
            .fenrir
            .name_spoof
            .then(|| self.fenrir_real_name())
            .map(|real| (real, self.settings.extras.pvp.spoof_name.clone()));
        horizon_client::text::spoof::set(names);
    }

    /// The player's own name, as the server knows it.
    fn fenrir_real_name(&self) -> String {
        self.remote
            .as_ref()
            .and_then(|r| r.tab_players.get(&r.profile).map(|p| p.name.clone()))
            .unwrap_or_else(|| self.options.player_name())
    }

    /// `/fenrir …`: true when it was one, run here and not sent.
    pub(in crate::game) fn fenrir_command(&mut self, command: &str) -> bool {
        let mut words = command.split_whitespace();
        if words.next() != Some("fenrir") {
            return false;
        }
        let say = |game: &mut Self, line: String| game.system_message(Text::literal(line));
        match (words.next(), words.next()) {
            (Some("name"), Some(name)) => match horizon_client::pvp::valid_spoof_name(name) {
                Some(name) => {
                    self.settings.extras.pvp.spoof_name = name.clone();
                    self.settings.extras.pvp.fenrir.name_spoof = true;
                    self.settings.save(&Self::options_path());
                    self.fenrir_extras_tick();
                    say(self, format!("Fenrir: your name now shows as {name} (only to you). /fenrir name off to stop."));
                }
                None if name == "off" => {
                    self.settings.extras.pvp.fenrir.name_spoof = false;
                    self.settings.save(&Self::options_path());
                    self.fenrir_extras_tick();
                    say(self, "Fenrir: your own name shows again.".into());
                }
                None => say(self, "Fenrir: a name is 1 to 16 characters, no spaces.".into()),
            },
            (Some("crystals" | "crystal"), _) => {
                let s = &self.fenrir.crystal_stats;
                let avg = if s.confirmed > 0 {
                    format!("{:.0} ms", s.confirm_ticks as f64 * 50.0 / f64::from(s.confirmed))
                } else {
                    "-".into()
                };
                let lines = [
                    format!(
                        "Fenrir crystals this session: {} hits on things, {} crystal breaks predicted.",
                        s.hits, s.predicted
                    ),
                    format!(
                        "Not predicted: optimizer off {}, server turned it off {}, hit wasn't a known crystal {}, hit too weak {}.",
                        s.off, s.opted_out, s.unknown_entity, s.no_damage
                    ),
                    format!(
                        "Server answers: removed {} (after {avg} on average), refused {}, no answer in time {}. Ping {} ms.",
                        s.confirmed,
                        s.refused,
                        s.timed_out,
                        self.own_latency().unwrap_or(0)
                    ),
                    format!(
                        "Removed after giving up: {}{}. This server takes about {} to remove a crystal.",
                        s.late,
                        if s.late > 0 {
                            format!(" ({:.0} ms on average)", s.late_ticks as f64 * 50.0 / f64::from(s.late))
                        } else {
                            String::new()
                        },
                        s.learned.map_or("-".into(), |t| format!("{:.0} ms", t * 50.0))
                    ),
                ];
                for line in lines {
                    say(self, line);
                }
            }
            (Some("presence"), _) => {
                let text = self.fenrir.presence.summary();
                say(self, text);
            }
            (Some("lag"), _) => {
                let t = &self.fenrir.lag;
                if !self.settings.extras.pvp.fenrir.lag_tracker {
                    say(self, "Fenrir: the FPS drop tracker is off (Fenrir tab in the mod menu).".into());
                } else if t.recent.is_empty() {
                    say(self, "Fenrir: no FPS drops this session.".into());
                } else {
                    let lines: Vec<String> = t.recent.iter().rev().take(5).cloned().collect();
                    let total = t.drops;
                    say(self, format!("Fenrir: {total} FPS drops this session, newest first:"));
                    for line in lines {
                        say(self, format!(" {line}"));
                    }
                }
                let path = super::fenrir_lag::lag_file();
                say(self, format!("All of them: {}", path.display()));
            }
            _ => say(
                self,
                "Fenrir: /fenrir name <name> shows your name as another on your screen; /fenrir name off; /fenrir lag shows the latest FPS drops; /fenrir crystals shows what the crystal optimizer did; /fenrir presence shows the wolf service's status".into(),
            ),
        }
        true
    }

    /// The Fenrir mark before `m`'s name: yours, and players a server says play Fenrir.
    pub(super) fn fenrir_name_mark(&self, m: &horizon_client::mobs::Mob, own: bool) -> Option<horizon_hooks::players::Mark> {
        if !self.settings.extras.pvp.fenrir.name_mark {
            return None;
        }
        let fenrir = own || self.remote_player_uuid(m.id).is_some_and(|uuid| self.plays_fenrir(uuid));
        fenrir.then_some(FENRIR_MARK)
    }

    /// Whether `uuid` plays Fenrir: this player, a server's `fenrir:users`, or the presence service.
    pub(in crate::game) fn plays_fenrir(&self, uuid: u128) -> bool {
        self.remote.as_ref().is_some_and(|r| r.profile == uuid)
            || self.fenrir.users.contains(&uuid)
            || self.fenrir.presence.plays_fenrir(uuid)
    }

    /// On joining: the server learns this client plays Fenrir, if it listens.
    pub(in crate::game) fn fenrir_extras_joined(&mut self) {
        self.fenrir.users.clear();
        // With Say I use Fenrir off the server hears nothing: the client looks vanilla.
        if !self.settings.extras.pvp.fenrir.brand {
            return;
        }
        let channels = [CHANNEL_USERS, CHANNEL_HELLO].join("\0");
        self.fenrir_send("minecraft:register", channels.into_bytes());
        self.fenrir_send(CHANNEL_HELLO, env!("CARGO_PKG_VERSION").as_bytes().to_vec());
    }

    /// A server's `fenrir:users`: who plays Fenrir.
    pub(in crate::game) fn fenrir_users_payload(&mut self, data: &[u8]) {
        let Some((count, mut rest)) = read_var_int(data) else {
            return;
        };
        self.fenrir.users.clear();
        for _ in 0..count.min(4096) {
            let Some((uuid, tail)) = rest.split_first_chunk::<16>() else {
                break;
            };
            self.fenrir.users.insert(u128::from_be_bytes(*uuid));
            rest = tail;
        }
    }

    /// Motion blur for this frame: how much of the last frames stays (0 off), and the sharp
    /// centre's size, from the settings and how fast the camera turns.
    pub(in crate::game) fn fenrir_motion_blur(&mut self) -> (f32, f32) {
        let f = self.settings.extras.pvp.fenrir;
        let now = std::time::Instant::now();
        let (yaw, pitch) = (self.yaw, self.pitch);
        let last = self.fenrir.blur_last.replace((yaw, pitch, now));
        if !f.motion_blur || self.player.is_none() {
            return (0.0, 0.0);
        }
        let frame = last.map_or(1.0 / 60.0, |(_, _, t)| {
            now.duration_since(t).as_secs_f32().clamp(1.0 / 1000.0, 0.25)
        });
        let mut keep = f32::from(f.blur_strength) / 100.0;
        if f.blur_steady {
            // The share kept at 60 FPS, as long a trail at any rate: k^(frame / (1/60)).
            keep = keep.powf(frame * 60.0);
        }
        if f.blur_turning {
            let turned = last.map_or(0.0, |(y, p, _)| {
                let dy = (yaw - y + 540.0).rem_euclid(360.0) - 180.0;
                (dy * dy + (pitch - p) * (pitch - p)).sqrt()
            });
            // Degrees a frame at 60 FPS.
            let speed = turned / (frame * 60.0);
            keep *= (speed / f32::from(f.blur_turn_speed.max(1))).clamp(0.0, 1.0);
        }
        (keep.clamp(0.0, 0.97), f32::from(f.blur_sharp_centre) / 100.0)
    }
}

fn read_var_int(data: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0u32;
    for (i, b) in data.iter().take(5).enumerate() {
        value |= u32::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            return Some((value as usize, &data[i + 1..]));
        }
    }
    None
}
