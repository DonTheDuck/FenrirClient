//! Fenrir's food info (`fenrir_food_info`), as AppleSkin shows it, written for Fenrir: a gold edge
//! on the hunger icons for the saturation the player has; holding food, the hunger and saturation it
//! would restore pulsing on the bar; and a food's values in its tooltip.
use crate::game::Game;
use horizon_client::hud_layout::{GuiDraw, HealthInputs};
use horizon_client::text::Text;
use std::borrow::Cow;

const GOLD: u32 = 0xFFFF_D24A;

fn with_alpha(argb: u32, a: f32) -> u32 {
    (((argb >> 24) as f32 * a.clamp(0.0, 1.0)).round() as u32) << 24 | argb & 0x00FF_FFFF
}

/// A gold edge round the icon at `(x, y)`, at `alpha`.
fn edge(out: &mut Vec<GuiDraw>, x: i32, y: i32, alpha: f32) {
    let c = with_alpha(GOLD, alpha);
    for (x0, y0, x1, y1) in [
        (x, y, x + 9, y + 1),
        (x, y + 8, x + 9, y + 9),
        (x, y + 1, x + 1, y + 8),
        (x + 8, y + 1, x + 9, y + 8),
    ] {
        out.push(GuiDraw::Fill {
            x0,
            y0,
            x1,
            y1,
            color: c,
        });
    }
}

impl Game<'_> {
    /// The food the main hand holds: (hunger, saturation, can always eat).
    fn held_food(&self) -> Option<(i32, f32, bool)> {
        let stack = self.held()?;
        let info = self.items().get(&stack.item)?;
        let (nutrition, saturation) = horizon_client::item_sync::food(stack, info.food)?;
        let always = horizon_client::item_sync::can_always_eat(stack, info.can_always_eat);
        Some((nutrition as i32, saturation, always))
    }

    /// The food info drawn over the hunger bar the layout drew (`draws`), at its icons' places.
    pub(super) fn food_info_draws(&self, i: &HealthInputs, draws: &mut Vec<GuiDraw>) {
        let f = &self.settings.extras.pvp.fenrir;
        if !f.food_info || i.vehicle_hearts != 0 {
            return;
        }
        // The icons, right to left, as the bar drew them (shaking included).
        let icons: Vec<(i32, i32)> = draws
            .iter()
            .filter_map(|d| match d {
                GuiDraw::Sprite { sprite, x, y, .. } if sprite.starts_with("hud/food_empty") => {
                    Some((*x, *y))
                }
                _ => None,
            })
            .collect();
        if icons.len() != 10 {
            return;
        }
        let mut out = Vec::new();
        let saturation = i.saturation.max(0.0);
        if f.food_saturation {
            for (n, &(x, y)) in icons.iter().enumerate() {
                let part = (saturation - n as f32 * 2.0).clamp(0.0, 2.0) / 2.0;
                if part > 0.0 {
                    edge(&mut out, x, y, 0.45 + 0.55 * part);
                }
            }
        }
        if f.food_preview
            && let Some((nutrition, gain, always)) = self.held_food()
            && (i.food < 20 || always)
        {
            let pulse = 0.3 + 0.45 * (0.5 + 0.5 * (i.millis as f32 / 280.0).sin());
            let food = (i.food + nutrition).min(20);
            let new_saturation = (saturation + gain).min(food as f32);
            let colour = with_alpha(0xFFFF_FFFF, pulse);
            for (n, &(x, y)) in icons.iter().enumerate() {
                let (low, high) = (n as i32 * 2, n as i32 * 2 + 2);
                if food > i.food.max(low) && i.food < high {
                    let sprite = if food >= high {
                        "hud/food_full"
                    } else {
                        "hud/food_half"
                    };
                    out.push(GuiDraw::Sprite {
                        sprite: Cow::Borrowed(sprite),
                        x,
                        y,
                        w: 9,
                        h: 9,
                        region: None,
                        color: colour,
                        blend: horizon_client::hud_layout::Blend::Textured,
                    });
                }
                let now = (saturation - low as f32).clamp(0.0, 2.0);
                let then = (new_saturation - low as f32).clamp(0.0, 2.0);
                if f.food_saturation && then > now {
                    edge(&mut out, x, y, pulse * (0.5 + then / 4.0));
                }
            }
        }
        draws.extend(out);
    }

    /// A food's line for its tooltip: its hunger and saturation.
    pub(super) fn food_info_tooltip(
        &self,
        stack: &horizon_client::items::ItemStack,
    ) -> Option<(Text, u32)> {
        let f = &self.settings.extras.pvp.fenrir;
        if !f.food_info || !f.food_tooltip {
            return None;
        }
        let info = self.items().get(&stack.item)?;
        let (nutrition, saturation) = horizon_client::item_sync::food(stack, info.food)?;
        let line = format!(
            "§6{}: §f+{} {} §e+{:.1} {}",
            horizon_client::lang::get_or("horizon.fenrir.food", "Food"),
            nutrition,
            horizon_client::lang::get_or("horizon.fenrir.food.hunger", "hunger"),
            saturation,
            horizon_client::lang::get_or("horizon.fenrir.food.saturation", "saturation"),
        );
        Some((Text::legacy(&line), 0xFFAA_AAAA))
    }
}
