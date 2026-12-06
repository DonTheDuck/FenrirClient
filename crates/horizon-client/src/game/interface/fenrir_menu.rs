//! Fenrir's mod menu (`docs/fenrir.md`): Right Shift over the game opens a grid of tiles, one per
//! feature, in three tabs (Fenrir's PvP features, the HUD widgets, visuals). A click turns a
//! feature on or off; a right click opens its settings on the PvP & HUD page. Buttons below open
//! the HUD editor and every setting. The world keeps running behind it, as behind the HUD editor.
use super::{Game, Screen};
use horizon_client::{
    hud::{HudBatch, rgba},
    pvp::Opt,
    text::Text,
    ui, widgets,
};

/// The key that opens and closes the menu over the game, as Lunar's and Badlion's.
pub(super) const KEY: &str = "key.keyboard.right.shift";

/// One tile: a PvP & HUD switch, or fullbright (a graphics setting).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tile {
    Opt(Opt),
    Fullbright,
}

const FENRIR: &[Tile] = &[
    Tile::Opt(Opt::FenrirCrystalOptimizer),
    Tile::Opt(Opt::FenrirAnchorOptimizer),
    Tile::Opt(Opt::FenrirNoSelfPop),
    Tile::Opt(Opt::FenrirShieldFixes),
    Tile::Opt(Opt::FenrirLegacyTilt),
    Tile::Opt(Opt::FenrirHitboxes),
    Tile::Opt(Opt::FenrirHideStuckArrows),
    Tile::Opt(Opt::FenrirPingEqualizer),
    Tile::Opt(Opt::FenrirOlderServers),
];
const HUD: &[Tile] = &[
    Tile::Opt(Opt::HudFps),
    Tile::Opt(Opt::HudCps),
    Tile::Opt(Opt::HudKeys),
    Tile::Opt(Opt::HudArmour),
    Tile::Opt(Opt::HudEffects),
    Tile::Opt(Opt::HudCoords),
    Tile::Opt(Opt::HudPing),
    Tile::Opt(Opt::HudReach),
    Tile::Opt(Opt::HudCombo),
    Tile::Opt(Opt::HudSpeed),
    Tile::Opt(Opt::HudClock),
    Tile::Opt(Opt::HudHeld),
    Tile::Opt(Opt::HudServer),
];
const VISUALS: &[Tile] = &[
    Tile::Fullbright,
    Tile::Opt(Opt::Crosshair),
    Tile::Opt(Opt::Outline),
    Tile::Opt(Opt::Hit),
    Tile::Opt(Opt::ClearWater),
    Tile::Opt(Opt::ClearLava),
    Tile::Opt(Opt::NumericEnchants),
    Tile::Opt(Opt::CombatIndicator),
    Tile::Opt(Opt::ChatTimestamps),
    Tile::Opt(Opt::FenrirMotionBlur),
    Tile::Opt(Opt::FenrirFlatItems),
    Tile::Opt(Opt::FenrirNameMark),
];
const STREAMER: &[Tile] = &[
    Tile::Opt(Opt::FenrirStreamSafe),
    Tile::Opt(Opt::FenrirNameSpoof),
    Tile::Opt(Opt::FenrirSteveSkin),
    Tile::Opt(Opt::FenrirHideChat),
];
const TABS: [(&str, &str, &[Tile]); 4] = [
    ("horizon.fenrir.menu.tab.pvp", "PvP", FENRIR),
    ("horizon.fenrir.menu.tab.hud", "HUD", HUD),
    ("horizon.fenrir.menu.tab.visuals", "Visuals", VISUALS),
    ("horizon.fenrir.menu.tab.streamer", "Streamer", STREAMER),
];

const TILE_W: f32 = 96.0;
const TILE_H: f32 = 30.0;
const GAP: f32 = 6.0;
const TAB_W: f32 = 70.0;
const TAB_H: f32 = 16.0;
const BUTTON_W: f32 = 110.0;
const BUTTON_H: f32 = 20.0;
/// Fenrir's vaporwave: pink for on, a dim violet for off, a deep night under both.
const PINK: u32 = rgba(255, 110, 199, 255);
const OFF: u32 = rgba(110, 90, 140, 255);
const PANEL: u32 = rgba(16, 8, 40, 215);
const TILE_BG: u32 = rgba(34, 14, 78, 235);
const TILE_HOT: u32 = rgba(58, 24, 112, 245);
const MUTED: u32 = rgba(190, 170, 215, 255);

/// Where everything sits on a `w` × `h` screen.
struct Layout {
    columns: usize,
    panel: [f32; 4],
    tabs_y: f32,
    grid_x: f32,
    grid_y: f32,
    buttons_y: f32,
}
fn layout((w, h): (f32, f32), tiles: usize) -> Layout {
    let columns = (((w - 24.0 + GAP) / (TILE_W + GAP)).floor() as usize).clamp(1, 4);
    let rows = tiles.div_ceil(columns).max(1);
    let grid_w = columns as f32 * (TILE_W + GAP) - GAP;
    let grid_h = rows as f32 * (TILE_H + GAP) - GAP;
    let inner_h = 18.0 + TAB_H + 8.0 + grid_h + 10.0 + BUTTON_H;
    let panel_w = grid_w.max(3.0 * BUTTON_W + 2.0 * GAP) + 20.0;
    let panel_h = inner_h + 20.0;
    let px = ((w - panel_w) / 2.0).floor();
    let py = ((h - panel_h) / 2.0).floor().max(2.0);
    let tabs_y = py + 10.0 + 18.0;
    let grid_y = tabs_y + TAB_H + 8.0;
    Layout {
        columns,
        panel: [px, py, panel_w, panel_h],
        tabs_y,
        grid_x: ((w - grid_w) / 2.0).floor(),
        grid_y,
        buttons_y: grid_y + grid_h + 10.0,
    }
}
fn tile_rect(l: &Layout, i: usize) -> [f32; 4] {
    let (col, row) = (i % l.columns, i / l.columns);
    [
        l.grid_x + col as f32 * (TILE_W + GAP),
        l.grid_y + row as f32 * (TILE_H + GAP),
        TILE_W,
        TILE_H,
    ]
}
fn tab_rect(l: &Layout, w: f32, i: usize) -> [f32; 4] {
    let all = TABS.len() as f32 * (TAB_W + GAP) - GAP;
    [
        ((w - all) / 2.0).floor() + i as f32 * (TAB_W + GAP),
        l.tabs_y,
        TAB_W,
        TAB_H,
    ]
}
fn button_x(w: f32, i: usize) -> f32 {
    let all = 3.0 * BUTTON_W + 2.0 * GAP;
    ((w - all) / 2.0).floor() + i as f32 * (BUTTON_W + GAP)
}
fn inside(cursor: (f32, f32), [x, y, w, h]: [f32; 4]) -> bool {
    ui::hovered(cursor, x, y, w, h)
}
fn frame(batch: &mut HudBatch, atlas: &horizon_client::hud::HudAtlas, r: [f32; 4], c: u32) {
    let [x, y, w, h] = r;
    batch.fill(atlas, x, y, w, 1.0, c);
    batch.fill(atlas, x, y + h - 1.0, w, 1.0, c);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, c);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, c);
}

impl Game<'_> {
    fn fenrir_tiles(&self) -> &'static [Tile] {
        TABS[usize::from(self.fenrir.menu_tab).min(TABS.len() - 1)].2
    }
    fn tile_on(&self, tile: Tile) -> bool {
        match tile {
            Tile::Opt(o) => o.switch(&self.settings.extras.pvp).unwrap_or(false),
            Tile::Fullbright => self.settings.extras.fullbright,
        }
    }
    fn tile_name(tile: Tile) -> Text {
        match tile {
            Tile::Opt(o) => Text::translate(o.caption_key(), &[]),
            Tile::Fullbright => Text::literal(horizon_client::lang::get_or(
                "horizon.fenrir.menu.fullbright",
                "Fullbright",
            )),
        }
    }
    /// Right Shift from the game.
    pub(super) fn fenrir_menu_key_press(&mut self, name: &str) -> bool {
        if name != KEY {
            return false;
        }
        match self.screen {
            Screen::Playing => {
                self.open_fenrir_menu();
                self.screen == Screen::FenrirMenu
            }
            Screen::FenrirMenu => {
                self.close_fenrir_menu();
                true
            }
            _ => false,
        }
    }
    pub(super) fn open_fenrir_menu(&mut self) {
        if self.player.is_none() || self.title.is_some() {
            return;
        }
        self.native_input.mappings.release_all();
        self.keys.clear();
        self.screen = Screen::FenrirMenu;
        self.capture(false);
    }
    /// Settings or the HUD editor opened from the menu closed: back to the menu, over the game.
    /// False when they weren't opened from it (or the world is gone).
    pub(super) fn back_to_fenrir_menu(&mut self) -> bool {
        if !std::mem::take(&mut self.fenrir.back_to_menu) || self.player.is_none() {
            return false;
        }
        self.set_screen(Screen::FenrirMenu);
        self.capture(false);
        true
    }
    pub(super) fn close_fenrir_menu(&mut self) {
        self.settings.save(&Self::options_path());
        self.screen = Screen::Playing;
        self.capture(true);
    }
    pub(super) fn draw_fenrir_menu(&mut self, batch: &mut HudBatch) {
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Background);
        let (w, h) = (batch.width, batch.height);
        let tiles = self.fenrir_tiles();
        let l = layout((w, h), tiles.len());
        let cursor = self.cursor;
        let atlas = &self.gui.atlas;
        let [px, py, pw, ph] = l.panel;
        batch.fill(atlas, px, py, pw, ph, PANEL);
        frame(batch, atlas, l.panel, rgba(120, 40, 150, 255));
        batch.fill(atlas, px, py, pw, 2.0, PINK);
        // The wordmark and what this is.
        let brand = Text::literal("FENRIR");
        batch.text_styled(atlas, &brand, px + 10.0, py + 8.0, PINK, true);
        let mods = Text::literal(horizon_client::lang::get_or(
            "horizon.fenrir.menu.title",
            "Mods",
        ));
        let bw = atlas.font.width_text(&brand);
        batch.text_styled(atlas, &mods, px + 14.0 + bw, py + 8.0, MUTED, true);
        let hint = Text::literal(horizon_client::lang::get_or(
            "horizon.fenrir.menu.hint",
            "Click: on/off · Right click: settings",
        ));
        let hw = atlas.font.width_text(&hint);
        batch.text_styled(atlas, &hint, px + pw - 10.0 - hw, py + 8.0, MUTED, true);
        // Tabs.
        for (i, (key, fallback, _)) in TABS.iter().enumerate() {
            let r = tab_rect(&l, w, i);
            let label = Text::literal(horizon_client::lang::get_or(key, fallback));
            let selected = usize::from(self.fenrir.menu_tab) == i;
            let hot = inside(cursor, r);
            batch.fill(
                atlas,
                r[0],
                r[1],
                r[2],
                r[3],
                if hot { TILE_HOT } else { TILE_BG },
            );
            if selected {
                batch.fill(atlas, r[0], r[1] + r[3] - 2.0, r[2], 2.0, PINK);
            }
            let tw = atlas.font.width_text(&label);
            let colour = if selected { u32::MAX } else { MUTED };
            batch.text_styled(
                atlas,
                &label,
                r[0] + (r[2] - tw) / 2.0,
                r[1] + 4.0,
                colour,
                true,
            );
            widgets::record(&label.plain(), r, true);
            widgets::target(r);
            widgets::widget_cursor(hot, true);
        }
        // Tiles.
        for (i, &tile) in tiles.iter().enumerate() {
            let r = tile_rect(&l, i);
            let on = self.tile_on(tile);
            let hot = inside(cursor, r);
            batch.fill(
                atlas,
                r[0],
                r[1],
                r[2],
                r[3],
                if hot { TILE_HOT } else { TILE_BG },
            );
            frame(batch, atlas, r, if on { PINK } else { OFF });
            let name = Self::tile_name(tile);
            let nw = atlas.font.width_text(&name);
            let room = r[2] - 12.0;
            if nw > room {
                ui::text_scaled(
                    batch,
                    atlas,
                    &name,
                    r[0] + 6.0,
                    r[1] + 6.0,
                    room / nw,
                    u32::MAX,
                );
            } else {
                batch.text_styled(atlas, &name, r[0] + 6.0, r[1] + 5.0, u32::MAX, true);
            }
            let state = Text::translate(if on { "options.on" } else { "options.off" }, &[]);
            batch.text_styled(
                atlas,
                &state,
                r[0] + 6.0,
                r[1] + r[3] - 12.0,
                if on { PINK } else { OFF },
                true,
            );
            // A switch drawn at the right: a pill with its knob on the side it is set to.
            let (sx, sy) = (r[0] + r[2] - 24.0, r[1] + r[3] - 12.0);
            batch.fill(atlas, sx, sy, 18.0, 8.0, if on { PINK } else { OFF });
            batch.fill(
                atlas,
                if on { sx + 11.0 } else { sx + 1.0 },
                sy + 1.0,
                6.0,
                6.0,
                u32::MAX,
            );
            widgets::record(&name.plain(), r, true);
            widgets::target(r);
            widgets::widget_cursor(hot, true);
        }
        // HUD editor, all settings, Done.
        let labels = [
            Text::literal(horizon_client::lang::get_or(
                "horizon.fenrir.menu.edit_hud",
                "Edit HUD layout",
            )),
            Text::literal(horizon_client::lang::get_or(
                "horizon.fenrir.menu.all",
                "All settings",
            )),
            Text::translate("gui.done", &[]),
        ];
        for (i, label) in labels.iter().enumerate() {
            let x = button_x(w, i);
            let hover = ui::hovered(cursor, x, l.buttons_y, BUTTON_W, BUTTON_H);
            ui::button(
                batch,
                atlas,
                x,
                l.buttons_y,
                BUTTON_W,
                BUTTON_H,
                label,
                true,
                hover,
            );
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
    }
    pub(super) fn fenrir_menu_press(&mut self, right: bool) {
        let (w, h) = self.gui_size();
        let tiles = self.fenrir_tiles();
        let l = layout((w, h), tiles.len());
        let cursor = self.cursor;
        if !right {
            for i in 0..TABS.len() {
                if inside(cursor, tab_rect(&l, w, i)) {
                    self.fenrir.menu_tab = i as u8;
                    self.audio.play_button_click();
                    return;
                }
            }
            for i in 0..3 {
                if !ui::hovered(cursor, button_x(w, i), l.buttons_y, BUTTON_W, BUTTON_H) {
                    continue;
                }
                self.audio.play_button_click();
                self.settings.save(&Self::options_path());
                match i {
                    0 => {
                        self.open_hud_editor(false);
                        self.fenrir.back_to_menu = self.screen == Screen::HudEditor;
                    }
                    1 => {
                        self.open_options_at(false, horizon_client::options_ui::Page::Pvp);
                        self.fenrir.back_to_menu = true;
                    }
                    _ => self.close_fenrir_menu(),
                }
                return;
            }
        }
        let Some(&tile) = tiles
            .iter()
            .enumerate()
            .find(|(i, _)| inside(cursor, tile_rect(&l, *i)))
            .map(|(_, t)| t)
        else {
            return;
        };
        self.audio.play_button_click();
        if right {
            // Its settings: fullbright's are on the graphics screen, the rest on PvP & HUD.
            let page = match tile {
                Tile::Fullbright => horizon_client::options_ui::Page::Graphics,
                Tile::Opt(_) => horizon_client::options_ui::Page::Pvp,
            };
            self.settings.save(&Self::options_path());
            self.open_options_at(false, page);
            self.fenrir.back_to_menu = true;
            return;
        }
        match tile {
            Tile::Opt(o) => o.cycle(&mut self.settings.extras.pvp, false),
            Tile::Fullbright => self.settings.extras.fullbright = !self.settings.extras.fullbright,
        }
        self.settings.save(&Self::options_path());
        self.apply_settings();
        self.hold_fullbright();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_fits_a_small_screen_without_overlap() {
        let screen = (427.0, 240.0); // 1280 x 720 at scale 3
        for (_, _, tiles) in TABS {
            let l = layout(screen, tiles.len());
            let [px, py, pw, ph] = l.panel;
            assert!(px >= 0.0 && py >= 0.0 && px + pw <= screen.0 && py + ph <= screen.1);
            for i in 0..tiles.len() {
                let [x, y, w, h] = tile_rect(&l, i);
                assert!(x >= px && y >= py && x + w <= px + pw && y + h <= l.buttons_y);
            }
        }
    }
}
