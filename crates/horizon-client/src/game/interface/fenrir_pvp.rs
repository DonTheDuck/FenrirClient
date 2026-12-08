//! Fenrir's PvP helpers (Fenrir tab in the mod menu):
//!
//! - Totem pop counter: each player's pops this life, after their name and in chat.
//! - Debuff reminder: when this player's splash potion gives someone a debuff, a timer counts it
//!   down from the splash (vanilla's duration for their distance) and says when it ends. The client
//!   can't see other players' effects, so the timer is the best it can know.
use crate::game::Game;
use horizon_client::hud_layout::GuiDraw;
use horizon_client::text::Text;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long after a throw its splash is still taken as this player's.
const THROW_WINDOW: Duration = Duration::from_secs(5);
/// `ThrownSplashPotion.applySplash`: who is within 4 blocks of the splash is hit.
const SPLASH_RANGE: f64 = 4.0;

struct Throw {
    /// The potion's colour, which the splash's level event carries.
    color: u32,
    /// Its harmful, lasting effects: id, duration in ticks, amplifier.
    effects: Vec<(&'static str, i32, i32)>,
    at: Instant,
}

pub(in crate::game) struct Debuff {
    target: i32,
    name: String,
    effect: &'static str,
    amplifier: i32,
    ends: Instant,
}

/// How long an arrow shot is still taken as the one that hits.
const ARROW_WINDOW: Duration = Duration::from_secs(8);

#[derive(Default)]
pub(in crate::game) struct PvpTrack {
    /// Tipped arrows this player shot, oldest first: their harmful effects (an arrow's last
    /// an eighth of the potion's, `Arrow.doPostHurtEffects`).
    arrows: std::collections::VecDeque<Throw>,
    /// Totem pops by entity id (a player's id changes when they respawn, so a life's count ends
    /// with it).
    pops: HashMap<i32, u32>,
    throws: Vec<Throw>,
    debuffs: Vec<Debuff>,
}

fn effect_name(id: &str) -> String {
    let id = id.trim_start_matches("minecraft:");
    Text::translate(&format!("effect.minecraft.{id}"), &[]).plain()
}
fn roman(n: i32) -> &'static str {
    match n {
        1 => " II",
        2 => " III",
        3 => " IV",
        4 => " V",
        _ => "",
    }
}

impl Game<'_> {
    fn fenrir_player_name(&self, id: i32) -> Option<String> {
        self.remote_player_name(id as u32).map(str::to_owned)
    }

    /// Entity event 35 on a player that isn't this one: one more pop.
    pub(in crate::game) fn fenrir_totem_popped(&mut self, id: i32) {
        let f = self.settings.extras.pvp.fenrir;
        let own = self.remote.as_ref().map(|r| r.entity_id) == Some(id);
        if !f.pop_counter || own {
            return;
        }
        let Some(name) = self.fenrir_player_name(id) else {
            return;
        };
        let count = self.fenrir.pvp.pops.entry(id).or_insert(0);
        *count += 1;
        let count = *count;
        if f.pop_chat {
            let line = Text::colored(
                format!(
                    "{name} popped {count} totem{}",
                    if count == 1 { "" } else { "s" }
                ),
                0xFFFF_5555,
            );
            self.system_message(line);
        }
    }

    /// The count after a player's name over their head, when there is one.
    pub(in crate::game) fn fenrir_pop_suffix(&self, id: i32) -> Option<Text> {
        let f = &self.settings.extras.pvp.fenrir;
        if !f.pop_counter || !f.pop_tag {
            return None;
        }
        let n = *self.fenrir.pvp.pops.get(&id)?;
        Some(Text::colored(format!(" -{n}"), 0xFFFF_5555))
    }

    /// This player throws a splash potion: its harmful, lasting effects wait for the splash.
    pub(in crate::game) fn fenrir_potion_thrown(&mut self, stack: &horizon_client::items::ItemStack) {
        if !self.settings.extras.pvp.fenrir.debuff_reminder
            || &*stack.item != "minecraft:splash_potion"
        {
            return;
        }
        let effects: Vec<_> = horizon_client::brewing::contents_effects(stack)
            .into_iter()
            .filter(|(id, _, _)| {
                horizon_client_core::potions::effect(id).is_some_and(|e| {
                    !e.instant && e.category == horizon_client_core::potions::Category::Harmful
                })
            })
            .collect();
        if effects.is_empty() {
            return;
        }
        let color = horizon_client::brewing::contents_color(stack) & 0x00FF_FFFF;
        let now = Instant::now();
        self.fenrir.pvp.throws.retain(|t| now - t.at < THROW_WINDOW);
        self.fenrir.pvp.throws.push(Throw {
            color,
            effects,
            at: now,
        });
    }

    /// This player shoots an arrow: a tipped one's harmful effects wait for it to hit.
    pub(in crate::game) fn fenrir_arrow_shot(&mut self, stack: &horizon_client::items::ItemStack) {
        if !self.settings.extras.pvp.fenrir.debuff_reminder {
            return;
        }
        let now = Instant::now();
        let t = &mut self.fenrir.pvp;
        t.arrows.retain(|a| now - a.at < ARROW_WINDOW);
        if &*stack.item != "minecraft:tipped_arrow" {
            // A plain arrow still flies: its hit isn't a tipped one's.
            t.arrows.push_back(Throw {
                color: 0,
                effects: Vec::new(),
                at: now,
            });
            return;
        }
        let effects: Vec<_> = horizon_client::brewing::contents_effects(stack)
            .into_iter()
            .filter(|(id, _, _)| {
                horizon_client_core::potions::effect(id).is_some_and(|e| {
                    !e.instant && e.category == horizon_client_core::potions::Category::Harmful
                })
            })
            .map(|(id, duration, amplifier)| (id, (duration / 8).max(1), amplifier))
            .collect();
        t.arrows.push_back(Throw {
            color: 0,
            effects,
            at: now,
        });
    }

    /// This player's arrow hit `target`: the oldest arrow in flight is taken as the one, and its
    /// debuffs start on them if they are a player.
    pub(in crate::game) fn fenrir_arrow_hit(&mut self, target: i32) {
        if !self.settings.extras.pvp.fenrir.debuff_reminder {
            return;
        }
        let now = Instant::now();
        let t = &mut self.fenrir.pvp;
        t.arrows.retain(|a| now - a.at < ARROW_WINDOW);
        let Some(arrow) = t.arrows.pop_front() else {
            return;
        };
        let Some(name) = self.fenrir_player_name(target) else {
            return;
        };
        for (effect, ticks, amplifier) in arrow.effects {
            if ticks <= 20 {
                continue;
            }
            self.fenrir_debuff_start(target, &name, effect, amplifier, now + Duration::from_millis(ticks as u64 * 50));
        }
    }

    fn fenrir_debuff_start(
        &mut self,
        target: i32,
        name: &str,
        effect: &'static str,
        amplifier: i32,
        ends: Instant,
    ) {
        let list = &mut self.fenrir.pvp.debuffs;
        list.retain(|b| !(b.target == target && b.effect == effect));
        list.push(Debuff {
            target,
            name: name.to_owned(),
            effect,
            amplifier,
            ends,
        });
    }

    /// A splash (level events 2002 and 2007, the potion's colour as data): if it is this player's
    /// potion, every other player within 4 blocks gets its debuffs, for vanilla's time at their
    /// distance.
    pub(in crate::game) fn fenrir_potion_splashed(&mut self, pos: [i32; 3], color: i32) {
        if !self.settings.extras.pvp.fenrir.debuff_reminder {
            return;
        }
        let now = Instant::now();
        let color = (color as u32) & 0x00FF_FFFF;
        let t = &mut self.fenrir.pvp;
        t.throws.retain(|t| now - t.at < THROW_WINDOW);
        let Some(index) = t.throws.iter().position(|t| t.color == color) else {
            return;
        };
        let throw = t.throws.remove(index);
        let at = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        let own = self.remote.as_ref().map(|r| r.entity_id);
        let hit: Vec<(i32, String, f64)> = self
            .mobs
            .iter()
            .filter(|m| Some(m.id as i32) != own)
            .filter_map(|m| {
                let name = self.fenrir_player_name(m.id as i32)?;
                let d = ((m.position.x - at[0]).powi(2)
                    + (m.position.y - at[1]).powi(2)
                    + (m.position.z - at[2]).powi(2))
                .sqrt();
                (d < SPLASH_RANGE).then_some((m.id as i32, name, d))
            })
            .collect();
        for (target, name, d) in hit {
            let factor = 1.0 - d / SPLASH_RANGE;
            for &(effect, duration, amplifier) in &throw.effects {
                let ticks = (factor * f64::from(duration) + 0.5) as i64;
                if ticks <= 20 {
                    continue;
                }
                let ends = now + Duration::from_millis(ticks as u64 * 50);
                let list = &mut self.fenrir.pvp.debuffs;
                list.retain(|b| !(b.target == target && b.effect == effect));
                list.push(Debuff {
                    target,
                    name: name.clone(),
                    effect,
                    amplifier,
                    ends,
                });
            }
        }
    }

    /// Each client tick: debuffs that ran out say so.
    pub(in crate::game) fn fenrir_pvp_tick(&mut self) {
        let now = Instant::now();
        let (gone, left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fenrir.pvp.debuffs)
            .into_iter()
            .partition(|b| b.ends <= now);
        self.fenrir.pvp.debuffs = left;
        if !self.settings.extras.pvp.fenrir.debuff_chat {
            return;
        }
        for b in gone {
            let line = Text::colored(
                format!(
                    "{}{} ran out on {}",
                    effect_name(b.effect),
                    roman(b.amplifier),
                    b.name
                ),
                0xFFFF_AA00,
            );
            self.system_message(line);
        }
    }

    /// A new world or server: counts and timers start over.
    pub(in crate::game) fn fenrir_pvp_reset(&mut self) {
        self.fenrir.pvp = PvpTrack::default();
    }

    /// The running debuff timers, right of the hotbar, soonest last.
    pub(in crate::game) fn fenrir_debuff_draws(&self, wi: i32, hi: i32, draws: &mut Vec<GuiDraw>) {
        if !self.settings.extras.pvp.fenrir.debuff_reminder || self.fenrir.pvp.debuffs.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut list: Vec<&Debuff> = self.fenrir.pvp.debuffs.iter().collect();
        list.sort_by_key(|b| std::cmp::Reverse(b.ends));
        let x = wi / 2 + 98;
        for (i, b) in list.iter().take(6).enumerate() {
            let left = b.ends.saturating_duration_since(now).as_secs();
            let y = hi - 20 - (list.len().min(6) - i) as i32 * 10;
            let colour = if left <= 5 { 0xFFFF_5555 } else { 0xFFFF_FFFF };
            draws.push(GuiDraw::Text {
                text: Text::literal(format!(
                    "{}{} {} {}:{:02}",
                    effect_name(b.effect),
                    roman(b.amplifier),
                    b.name,
                    left / 60,
                    left % 60
                )),
                x,
                y,
                color: colour,
                shadow: true,
            });
        }
    }
}
