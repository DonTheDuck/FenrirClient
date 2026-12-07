//! Fenrir's zoom: hold its key (C unless changed) to look closer (Visuals → Zoom). It goes through the same path as a mod's
//! zoom (`extras.rs` `zoom_now`): smooth eases with the field-of-view change, instant divides the
//! field of view, and the mouse turns slower in step. A mod's own zoom comes first.
use crate::game::Game;
/// Each wheel notch multiplies the zoom by this much.
const WHEEL_STEP: f32 = 1.25;
/// The furthest the wheel takes it, times closer.
const MAX: f32 = 50.0;

impl Game<'_> {
    fn fenrir_zooming(&self) -> bool {
        let f = &self.settings.extras.pvp.fenrir;
        // The key set in Zoom's settings: a key, or a side mouse button.
        let held = horizon_client::keybinds::key_code(f.zoom_key)
            .map(|k| self.physical_keys.contains(&k))
            .or_else(|| {
                horizon_client::keybinds::mouse_button(f.zoom_key)
                    .map(|b| self.physical_buttons.contains(&b))
            })
            .unwrap_or(false);
        f.zoom
            && held
            && self.playing()
            && !self.scoping()
            && self.command_prompt.is_none()
    }
    /// The zoom while its key is held: (times closer, smooth, mouse turning scale).
    pub(super) fn fenrir_zoom(&self) -> Option<(f32, bool, f64)> {
        if !self.fenrir_zooming() {
            return None;
        }
        let f = &self.settings.extras.pvp.fenrir;
        let factor = (f32::from(f.zoom_level) * WHEEL_STEP.powi(self.fenrir.zoom_steps))
            .clamp(1.1, MAX);
        let turn = if f.zoom_slow_turn {
            f64::from(1.0 / factor).clamp(0.05, 1.0)
        } else {
            1.0
        };
        Some((factor, f.zoom_smooth, turn))
    }
    /// A wheel notch while zoomed: closer or further instead of the hotbar. Letting go of the key
    /// forgets the notches, so the next zoom starts at the set level.
    pub(super) fn fenrir_zoom_wheel(&mut self, wheel: i32) -> bool {
        if !self.fenrir_zooming() {
            self.fenrir.zoom_steps = 0;
            return false;
        }
        if !self.settings.extras.pvp.fenrir.zoom_scroll {
            return false;
        }
        let level = f32::from(self.settings.extras.pvp.fenrir.zoom_level);
        let steps = (self.fenrir.zoom_steps + wheel.signum()).clamp(
            ((1.1 / level).ln() / WHEEL_STEP.ln()).ceil() as i32,
            ((MAX / level).ln() / WHEEL_STEP.ln()).floor() as i32,
        );
        self.fenrir.zoom_steps = steps;
        true
    }
    /// Each tick: the notches go when the key is let go.
    pub(in crate::game) fn fenrir_zoom_tick(&mut self) {
        if self.fenrir.zoom_steps != 0 && !self.fenrir_zooming() {
            self.fenrir.zoom_steps = 0;
        }
    }
}
