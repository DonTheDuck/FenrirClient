//! Fenrir's PvP features in the game (`horizon_client::pvp::Fenrir`, `docs/fenrir.md`):
//!
//! - Crystal Optimizer + Stay: a crystal this player hits stops blocking the aim and the next
//!   crystal at once; it stays drawn for the linger, and comes back when the server didn't break
//!   it. Servers can turn it off with Marlow's Crystal Optimizer packets (`marlowcrystal:*`).
//! - Hero's Anchor Optimizer: a charged respawn anchor set off outside the Nether is taken out of
//!   this client's level at once, as a prediction the server's answer settles.
//! - Shield Fixes: the block and break sounds of a hit on a raised shield, at once.
//! - StreamSafe Coords: the offset shown coordinates move by.
//! - Combat Hitboxes+: which items count as combat items, and when a shield counts as raised.
//!
//! The mods are MIT (Crystal Optimizer + Stay, StreamSafe Coords, Shield Fixes, Hero's Anchor
//! Optimizer) and Apache-2.0 (Combat Hitboxes+); THIRD_PARTY_NOTICES.md credits them.
use crate::game::Game;
use horizon_client::mobs::Mob;
use horizon_protocol::packets::play::Serverbound as S;
use std::collections::HashMap;

/// Marlow's Crystal Optimizer protocol: a server that doesn't want the optimizer says so.
const CHANNEL_OPT_OUT: &str = "marlowcrystal:opt_out";
const CHANNEL_OPT_OUT_ACK: &str = "marlowcrystal:opt_out_ack";
const CHANNEL_CHALLENGE: &str = "marlowcrystal:challenge";
const CHANNEL_CHALLENGE_RESPONSE: &str = "marlowcrystal:challenge_response";
const CHANNEL_VERSION: &str = "marlowcrystal:version";
/// The version Crystal Optimizer + Stay reports (2.0.0 of the protocol, its build commit).
const VERSION_COMMIT: &str = "b1950c96bcddd6e3eab033b6d9f9fcef34db7519";
/// Combat Hitboxes+' colour for a raised shield.
pub(in crate::game) const SHIELD_COLOUR: u32 = 0xFFFF_CF40;

/// A crystal this player hit, waiting for the server.
#[derive(Clone, Copy, Debug)]
struct Prediction {
    /// The tick of the hit.
    at: u64,
    /// The tick it shows again if the server hasn't removed it.
    until: u64,
    /// The block-change sequence when it was hit: an acknowledgement past it with the crystal
    /// still there means the server refused the hit.
    sequence: i32,
}

#[derive(Default)]
pub(in crate::game) struct FenrirState {
    /// Client ticks since the game started.
    ticks: u64,
    predicted: HashMap<u32, Prediction>,
    /// Crystals the server removed that stay drawn until their tick.
    held: Vec<(super::dragon::Crystal, u64)>,
    /// The server asked for the crystal optimizer to be off (this connection only).
    opted_out: bool,
    notified: bool,
    /// The mod menu's open tab (`interface/fenrir_menu.rs`).
    pub(in crate::game) menu_tab: u8,
    /// Settings or the HUD editor were opened from the mod menu: closing them goes back to it.
    pub(in crate::game) back_to_menu: bool,
    /// The mod menu's motion and what it last drew (`interface/fenrir_menu.rs`).
    pub(in crate::game) menu: super::fenrir_menu::MenuUi,
    /// Ping Equalizer's last public announcement (`game/network/ping_equalizer.rs`).
    pub(in crate::game) pe_last_message: String,
    /// Players a server says play Fenrir (`fenrir:users`), by UUID (`fenrir_extras.rs`).
    pub(in crate::game) users: std::collections::HashSet<u128>,
    /// The camera's turn last frame, for motion blur's turning mode: yaw, pitch, when.
    pub(in crate::game) blur_last: Option<(f32, f32, std::time::Instant)>,
    /// The presence service: who else plays Fenrir (`game/network/fenrir_presence.rs`).
    pub(in crate::game) presence: super::fenrir_presence::Presence,
    /// The zoom's scroll-wheel steps while the key is held (`fenrir_zoom.rs`); 0 when let go.
    pub(in crate::game) zoom_steps: i32,
    /// The FPS drop tracker (`fenrir_lag.rs`).
    pub(in crate::game) lag: super::fenrir_lag::LagTracker,
    /// What the crystal optimizer did this session, for `/fenrir crystals`.
    pub(in crate::game) crystal_stats: CrystalStats,
    /// Totem pops and debuff timers (`interface/fenrir_pvp.rs`).
    pub(in crate::game) pvp: super::fenrir_pvp::PvpTrack,
    /// The hurt camera's start (the frame a hit's tilt began), and the hurt timer seen last frame.
    pub(in crate::game) hurt_started: Option<std::time::Instant>,
    pub(in crate::game) hurt_seen: i32,
    /// Voice chat (`interface/fenrir_voice.rs`): a session is open on this server, and its
    /// microphone and speaker were opened (once, they outlive sessions).
    pub(in crate::game) voice_open: bool,
    pub(in crate::game) voice_audio: bool,
}

/// The crystal optimizer's record this session (`/fenrir crystals`): why hits were or weren't
/// predicted, and how long the server took to take a hit crystal away.
#[derive(Default, Debug)]
pub(in crate::game) struct CrystalStats {
    pub hits: u32,
    pub predicted: u32,
    pub off: u32,
    pub opted_out: u32,
    pub no_damage: u32,
    pub unknown_entity: u32,
    pub refused: u32,
    pub timed_out: u32,
    pub confirmed: u32,
    /// Ticks from the hit to the server's removal, summed over `confirmed`.
    pub confirm_ticks: u64,
    /// Removals that came after the prediction had given up, and their ticks summed.
    pub late: u32,
    pub late_ticks: u64,
    /// Hits whose prediction gave up, by crystal: the tick of the hit (for `late`).
    pub expired: HashMap<u32, u64>,
    /// How long this server takes to remove a hit crystal, in ticks: an average of what it did.
    pub learned: Option<f32>,
}

/// Whether `m` holds a shield up, as Combat Hitboxes+ reads it: using an item with a shield in
/// the hand in use.
pub(in crate::game) fn shield_raised(m: &Mob) -> bool {
    let hand = if m.extra.using_off_hand {
        m.extra.off_hand_id()
    } else {
        m.extra.main_hand_id()
    };
    m.extra.using_item > 0 && hand.is_some_and(|id| id.trim_start_matches("minecraft:") == "shield")
}

/// Combat Hitboxes+' weapon filter, with its default choices: weapons and the items of a crystal
/// or anchor fight.
fn combat_item(id: &str) -> bool {
    let id = id.trim_start_matches("minecraft:");
    id.ends_with("_sword")
        || id.ends_with("_axe")
        || id.ends_with("_spear")
        || matches!(
            id,
            "mace"
                | "trident"
                | "bow"
                | "crossbow"
                | "ender_pearl"
                | "wind_charge"
                | "golden_apple"
                | "enchanted_golden_apple"
                | "experience_bottle"
                | "totem_of_undying"
                | "end_crystal"
                | "respawn_anchor"
                | "glowstone"
                | "obsidian"
                | "cobweb"
        )
}

/// StreamSafe's random base offset, in blocks: a multiple of 128 between 250 000 and 5 000 000
/// either way on each axis, new each launch.
fn stream_base() -> [i32; 2] {
    use std::hash::{BuildHasher, Hasher};
    static BASE: std::sync::OnceLock<[i32; 2]> = std::sync::OnceLock::new();
    *BASE.get_or_init(|| {
        let random = || {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(0x5EED);
            h.finish()
        };
        let (lo, hi) = (250_000 / 128, 5_000_000 / 128);
        let axis = || {
            let r = random();
            let chunks = lo + (r % (hi - lo) as u64) as i32;
            let sign = if (r >> 63) & 1 == 1 { -1 } else { 1 };
            sign * chunks * 128
        };
        [axis(), axis()]
    })
}

/// `Scrambler.scaled`: the offset in a dimension whose coordinates are `scale` times the
/// Overworld's, kept on whole chunks so chunk-relative positions stay true.
fn scaled(base: i32, scale: f64) -> i32 {
    if scale <= 0.0 {
        return base;
    }
    ((f64::from(base) / scale / 16.0).round() as i32) * 16
}

impl Game<'_> {
    /// The (x, z) offset shown coordinates move by: none unless Stream safe is on.
    pub(in crate::game) fn stream_offset(&self) -> [i32; 2] {
        if !self.settings.extras.pvp.fenrir.stream_safe {
            return [0, 0];
        }
        let scale = self.dimension_type().coordinate_scale;
        stream_base().map(|b| scaled(b, scale))
    }

    /// Whether the main hand holds a combat item (Combat Hitboxes+' "only with combat items").
    pub(in crate::game) fn fenrir_holds_combat_item(&self) -> bool {
        let main = self.stack_in(self.selected).map(|s| s.item.clone());
        let off = self.offhand.as_ref().map(|s| s.item.clone());
        main.into_iter().chain(off).any(|id| combat_item(&id))
    }

    fn crystal_optimizer_on(&self) -> bool {
        self.settings.extras.pvp.fenrir.crystal_optimizer && !self.fenrir.opted_out
    }

    /// `CrystalTracker.confirmTimeoutTicks`: the setting, or from the ping: ceil(ping * 1.5 /
    /// 50) + 6 ticks, between 8 and 30.
    fn crystal_confirm_ticks(&self) -> u64 {
        let set = self.settings.extras.pvp.fenrir.crystal_confirm;
        if set > 0 {
            return u64::from(set.min(30));
        }
        let ping = self.own_latency().unwrap_or(0).max(0);
        let ticks = (f64::from(ping) * 1.5 / 50.0).ceil() as i64 + 6;
        // Fenrir: a server slower than its ping says (a busy one, or one behind a version
        // translator) gets the time it has been taking, and a little more.
        let learned = self
            .fenrir
            .crystal_stats
            .learned
            .map_or(0, |t| (f64::from(t) * 1.5).ceil() as i64 + 3);
        ticks.max(learned).clamp(8, 60) as u64
    }

    /// `AttackDamage.breaksCrystal`: the hit does damage: 1, the weapon, Strength (unless it
    /// ends within 30 ticks) less Weakness, above 0.
    fn hit_breaks_crystal(&self) -> bool {
        let weapon = self
            .stack_in(self.selected)
            .and_then(|s| horizon_client::legacy_combat::weapon_damage(&s.item))
            .unwrap_or(0.0);
        let mut damage = 1.0 + weapon;
        for e in &self.potions.effects.list {
            let level = f64::from(e.amplifier + 1);
            match e.id {
                "minecraft:strength" if e.duration < 0 || e.duration > 30 => damage += 3.0 * level,
                "minecraft:weakness" => damage -= 4.0 * level,
                _ => {}
            }
        }
        damage > 0.0
    }

    /// After this player's attack packet on entity `id` (`MultiPlayerGameMode.attack`): a crystal
    /// it breaks is predicted gone.
    pub(in crate::game) fn fenrir_crystal_attacked(&mut self, id: i32) {
        let is_crystal = self.crystals.iter().any(|c| c.id == id as u32);
        let s = &mut self.fenrir.crystal_stats;
        s.hits += 1;
        if !self.settings.extras.pvp.fenrir.crystal_optimizer {
            s.off += 1;
            return;
        }
        if self.fenrir.opted_out {
            s.opted_out += 1;
            return;
        }
        if !is_crystal {
            s.unknown_entity += 1;
            return;
        }
        if !self.hit_breaks_crystal() {
            self.fenrir.crystal_stats.no_damage += 1;
            return;
        }
        let id = id as u32;
        if self.fenrir.predicted.contains_key(&id) {
            return;
        }
        self.fenrir.crystal_stats.predicted += 1;
        let sequence = self.block_sequence();
        let at = self.fenrir.ticks;
        let until = at + self.crystal_confirm_ticks();
        self.fenrir.predicted.insert(
            id,
            Prediction {
                at,
                until,
                sequence,
            },
        );
    }

    /// A crystal that no longer blocks this player's aim or the next crystal: one it hit and the
    /// server hasn't answered for yet.
    pub(in crate::game) fn fenrir_crystal_ghost(&self, id: u32) -> bool {
        self.crystal_optimizer_on() && self.fenrir.predicted.contains_key(&id)
    }

    /// `CrystalTracker.shouldHideRender`: a hit crystal is drawn for the linger from the hit, or
    /// until the server removes it when the linger counts from there.
    pub(in crate::game) fn fenrir_crystal_hidden(&self, id: u32) -> bool {
        let f = &self.settings.extras.pvp.fenrir;
        self.fenrir.predicted.get(&id).is_some_and(|p| {
            !f.crystal_linger_from_server && self.fenrir.ticks - p.at >= u64::from(f.crystal_linger)
        })
    }

    /// The crystals the server removed that still show for their linger.
    pub(in crate::game) fn fenrir_held_crystals(
        &self,
    ) -> impl Iterator<Item = &super::dragon::Crystal> {
        self.fenrir.held.iter().map(|(c, _)| c)
    }

    /// `CrystalTracker.holdOnRemoval`, before the server's removal of entity `id` takes it out: a
    /// crystal stays drawn for the rest of its linger.
    pub(in crate::game) fn fenrir_hold_crystal(&mut self, id: i32) {
        let id = id as u32;
        let prediction = self.fenrir.predicted.remove(&id);
        let now = self.fenrir.ticks;
        let stats = &mut self.fenrir.crystal_stats;
        let took = if let Some(p) = &prediction {
            stats.confirmed += 1;
            stats.confirm_ticks += now - p.at;
            Some(now - p.at)
        } else if let Some(at) = stats.expired.remove(&id) {
            stats.late += 1;
            stats.late_ticks += now - at;
            log::info!("Fenrir crystal {id}: the server removed it {} ticks after the hit, after the prediction gave up", now - at);
            Some(now - at)
        } else {
            None
        };
        if let Some(took) = took {
            let took = took as f32;
            stats.learned = Some(stats.learned.map_or(took, |l| l + (took - l) * 0.3));
        }
        let Some(crystal) = self.crystals.iter().find(|c| c.id == id) else {
            return;
        };
        let f = &self.settings.extras.pvp.fenrir;
        let linger = u64::from(f.crystal_linger);
        let left = if f.crystal_linger_from_server {
            linger
        } else if let Some(p) = prediction {
            linger.saturating_sub(self.fenrir.ticks - p.at)
        } else {
            0
        };
        if left > 0 {
            let until = self.fenrir.ticks + left;
            self.fenrir.held.push((crystal.clone(), until));
        }
    }

    /// `CrystalTracker.acknowledged`: the server answered a block action sent after the hit, and
    /// the crystal is still there, so it refused the hit: it shows again.
    pub(in crate::game) fn fenrir_block_ack(&mut self, sequence: i32) {
        let crystals = &self.crystals;
        let before = self.fenrir.predicted.len();
        self.fenrir
            .predicted
            .retain(|id, p| !(p.sequence < sequence && crystals.iter().any(|c| c.id == *id)));
        self.fenrir.crystal_stats.refused += (before - self.fenrir.predicted.len()) as u32;
    }

    /// Each client tick: predictions the server didn't settle in time end, and held crystals
    /// expire.
    pub(in crate::game) fn fenrir_tick(&mut self) {
        self.fenrir.ticks += 1;
        let now = self.fenrir.ticks;
        let crystals = &self.crystals;
        let stats = &mut self.fenrir.crystal_stats;
        self.fenrir.predicted.retain(|id, p| {
            let keep = now < p.until && crystals.iter().any(|c| c.id == *id);
            if !keep && now >= p.until {
                stats.timed_out += 1;
                stats.expired.insert(*id, p.at);
                log::info!(
                    "Fenrir crystal {id}: no removal from the server {} ticks after the hit; showing it again",
                    now - p.at
                );
            }
            keep
        });
        // Hits given up on more than 10 seconds ago won't be heard of.
        stats.expired.retain(|_, at| now - *at < 200);
        self.fenrir.held.retain(|(_, until)| now < *until);
        for (c, _) in &mut self.fenrir.held {
            c.time += 1;
        }
    }

    /// A new play session (`ClientboundLoginPacket`): the server's choices start over, and a
    /// server that isn't this window's own learns the optimizer's version.
    pub(in crate::game) fn fenrir_joined(&mut self) {
        self.fenrir_pvp_reset();
        self.fenrir.predicted.clear();
        self.fenrir.held.clear();
        self.fenrir.opted_out = false;
        self.fenrir.notified = false;
        // With Say I use Fenrir off the server hears nothing: the client looks vanilla.
        if !self.settings.extras.pvp.fenrir.crystal_optimizer
            || !self.settings.extras.pvp.fenrir.brand
            || self.has_singleplayer_server()
        {
            return;
        }
        // VersionPacket: major, minor, patch, snapshot, loader, commit (40), dirty, timestamp.
        let mut data = Vec::new();
        for v in [2, 0, 0] {
            write_var_int(&mut data, v);
        }
        data.push(0);
        write_var_int(&mut data, 0);
        write_var_int(&mut data, VERSION_COMMIT.len() as i32);
        data.extend_from_slice(VERSION_COMMIT.as_bytes());
        data.push(0);
        data.extend_from_slice(&0i64.to_be_bytes());
        self.fenrir_send(CHANNEL_VERSION, data);
    }

    /// A server's `marlowcrystal:*` payload; false for any other channel.
    pub(in crate::game) fn fenrir_payload(&mut self, channel: &str, data: &[u8]) -> bool {
        match channel {
            CHANNEL_OPT_OUT => {
                self.fenrir.opted_out = true;
                self.fenrir.predicted.clear();
                if !self.fenrir.notified {
                    self.fenrir.notified = true;
                    let line = horizon_client::lang::get_or(
                        "horizon.fenrir.crystal_opt_out",
                        "Crystal optimizer disabled on this server. Crystal linger (visual only) still works.",
                    );
                    self.system_message(horizon_client::text::Text::literal(line));
                }
                self.fenrir_send(CHANNEL_OPT_OUT_ACK, Vec::new());
                true
            }
            CHANNEL_CHALLENGE => {
                if let Some(id) = data.get(..4) {
                    self.fenrir_send(CHANNEL_CHALLENGE_RESPONSE, id.to_vec());
                }
                true
            }
            _ => false,
        }
    }

    pub(in crate::game) fn fenrir_send(&mut self, channel: &str, data: Vec<u8>) {
        if self.remote.is_some() {
            self.send(S::CustomPayload(
                horizon_protocol::packets::configuration::CustomPayload {
                    channel: channel.to_owned(),
                    data,
                },
            ));
        }
    }

    /// Hero's Anchor Optimizer, after this player's use packet on `pos`: a charged respawn
    /// anchor that will explode (outside the Nether, no glowstone going in) leaves this client's
    /// level at once, as a prediction under `sequence` that the server's answer settles.
    pub(in crate::game) fn fenrir_anchor_used(&mut self, pos: [i32; 3], sequence: i32) {
        if !self.settings.extras.pvp.fenrir.anchor_optimizer
            || self.has_singleplayer_server()
            || self.remote_shift_down()
            || self.anchor_works()
        {
            return;
        }
        // HerosAnchorOptimizer: only worth it above 25 ms.
        if self.own_latency().is_some_and(|ms| ms <= 25) {
            return;
        }
        let state = self.world.block(pos[0], pos[1], pos[2]);
        let Some(s) = self.pack.assets.registry.state(state) else {
            return;
        };
        if s.name.trim_start_matches("minecraft:") != "respawn_anchor" {
            return;
        }
        let charges: i32 = s
            .properties
            .get("charges")
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        let glowstone = |s: Option<&horizon_client::items::ItemStack>| {
            s.is_some_and(|s| &*s.item == "minecraft:glowstone")
        };
        let fuel = glowstone(self.stack_in(self.selected)) || glowstone(self.offhand.as_ref());
        if charges == 0 || (charges < 4 && fuel) {
            return;
        }
        let air = horizon_world::registry::BlockStateId(0);
        self.predict_blocks(
            &vec![(
                horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]),
                air,
            )],
            sequence,
        );
    }

    /// Shield Fixes, after this player's attack on mob `index`: a raised shield facing the hit
    /// sounds at once (it breaks when an axe disables it).
    pub(in crate::game) fn fenrir_shield_hit(&mut self, index: usize) {
        if !self.settings.extras.pvp.fenrir.shield_fixes {
            return;
        }
        let Some(me) = self.player.as_ref().map(|p| p.position) else {
            return;
        };
        let m = &self.mobs[index];
        if !shield_raised(m) {
            return;
        }
        if self.settings.extras.pvp.fenrir.shield_delay && m.extra.using_item < 5 {
            return;
        }
        // ShieldStateManager.isUsingShield: the hit comes from in front of the shield.
        let yaw = m.head_yaw.to_radians();
        let facing = (-f64::from(yaw.sin()), f64::from(yaw.cos()));
        let to_me = (me.x - m.position.x, me.z - m.position.z);
        if facing.0 * to_me.0 + facing.1 * to_me.1 <= 0.0 {
            return;
        }
        let axe = self
            .stack_in(self.selected)
            .is_some_and(|s| s.item.ends_with("_axe"));
        let sound = if axe {
            "minecraft:item.shield.break"
        } else {
            "minecraft:item.shield.block"
        };
        let at = [m.position.x, m.position.y, m.position.z];
        self.audio.play_unshared(sound, Some(at), 1.0, 1.0);
    }
}

pub(in crate::game) fn write_var_int(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if v & !0x7F == 0 {
            out.push(v as u8);
            return;
        }
        out.push((v as u8 & 0x7F) | 0x80);
        v >>= 7;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_offset_keeps_chunks_and_follows_the_nether_scale() {
        let base = 1_234_560; // 9645 * 128
        assert_eq!(scaled(base, 1.0), base);
        let nether = scaled(base, 8.0);
        assert_eq!(nether % 16, 0);
        assert_eq!(nether, 154_320);
        let [x, z] = stream_base();
        for v in [x, z] {
            assert_eq!(v % 128, 0);
            assert!((250_000..=5_000_000).contains(&v.abs()), "{v}");
        }
    }

    #[test]
    fn version_payload_is_marlows_layout() {
        let mut data = Vec::new();
        write_var_int(&mut data, 300);
        assert_eq!(data, [0xAC, 0x02]);
    }
}
