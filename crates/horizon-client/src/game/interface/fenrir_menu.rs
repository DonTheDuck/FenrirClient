//! Fenrir's mod menu (`docs/fenrir.md`): Right Shift over the game opens a glass panel with the
//! categories down its side and a card per mod. A card's switch (or a click on the card) turns the
//! mod on or off; its gear (or a right click) slides in that mod's own settings: switches, sliders
//! and choices. The panel fades and rises in, cards come in one after another, hovered cards
//! glow, switches slide, and soft sounds answer hovers, switches and pages. The sidebar opens the
//! HUD editor and every setting. The world keeps running behind it, as behind the HUD editor.
use super::{Game, Screen};
use horizon_client::{
    hud::{HudAtlas, HudBatch, rgba},
    pvp::Opt,
    text::Text,
    ui, widgets,
};
use std::collections::HashMap;
use std::time::Instant;

/// The key that opens and closes the menu over the game, as Lunar's and Badlion's.
pub(super) const KEY: &str = "key.keyboard.right.shift";

/// One tile: a PvP & HUD switch, or fullbright (a graphics setting).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::game) enum Tile {
    Opt(Opt),
    Fullbright,
}

const FENRIR: &[Tile] = &[
    Tile::Opt(Opt::FenrirCrystalOptimizer),
    Tile::Opt(Opt::FenrirAnchorOptimizer),
    Tile::Opt(Opt::FenrirNoSelfPop),
    Tile::Opt(Opt::FenrirPopCounter),
    Tile::Opt(Opt::FenrirDebuffReminder),
    Tile::Opt(Opt::FenrirShieldFixes),
    Tile::Opt(Opt::FenrirHurtcam),
    Tile::Opt(Opt::FenrirHitboxes),
    Tile::Opt(Opt::FenrirHideStuckArrows),
    Tile::Opt(Opt::FenrirPingEqualizer),
    Tile::Opt(Opt::FenrirOlderServers),
    Tile::Opt(Opt::FenrirBrand),
    Tile::Opt(Opt::FenrirLagTracker),
    Tile::Opt(Opt::FenrirVoiceChat),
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
    Tile::Opt(Opt::FenrirZoom),
    Tile::Opt(Opt::FenrirFlatItems),
    Tile::Opt(Opt::FenrirFoodInfo),
    Tile::Opt(Opt::FenrirNameMark),
    Tile::Opt(Opt::FenrirOwnNametag),
    Tile::Opt(Opt::FenrirTotemAnim),
    Tile::Opt(Opt::FenrirFireOverlay),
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


// The look: a deep violet glass, pink and cyan neon.
const PINK: u32 = rgba(255, 110, 199, 255);
const CYAN: u32 = rgba(56, 214, 255, 255);
const WHITE: u32 = rgba(255, 255, 255, 255);
const MUTED: u32 = rgba(176, 164, 206, 255);
const DIM: u32 = rgba(112, 100, 146, 255);
const PANEL: u32 = rgba(11, 7, 26, 236);
const SIDEBAR: u32 = rgba(18, 10, 40, 244);
const CARD: u32 = rgba(27, 16, 56, 232);
const CARD_HOT: u32 = rgba(40, 24, 80, 242);
const TRACK_OFF: u32 = rgba(62, 50, 92, 255);
const LINE: u32 = rgba(70, 44, 120, 255);

const SIDEBAR_W: f32 = 92.0;
const CARD_H: f32 = 46.0;
const CARD_MIN_W: f32 = 104.0;
const GAP: f32 = 6.0;
const PAD: f32 = 8.0;
const HEADER_H: f32 = 24.0;
const ROW_H: f32 = 26.0;
const OPEN_SECS: f32 = 0.24;
const CLOSE_SECS: f32 = 0.12;
const PAGE_SECS: f32 = 0.2;

/// What the cursor can press, as the last frame drew it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tab(usize),
    /// A card's body or its switch: on/off.
    Card(Tile),
    /// A card's gear: its settings.
    Gear(Tile),
    Back,
    Close,
    EditHud,
    AllSettings,
    /// A switch or a choice in a mod's settings.
    Row(Opt),
    /// A slider in a mod's settings: its track's left and width.
    Slider(Opt, f32, f32),
}

/// The menu's motion and what it last drew.
#[derive(Default)]
pub(in crate::game) struct MenuUi {
    opened: Option<Instant>,
    /// When the cards last came in (the menu opening, a category picked).
    cards_at: Option<Instant>,
    closing: Option<Instant>,
    last: Option<Instant>,
    /// The mod whose settings show, if any, and when the page last changed (to or from it).
    view: Option<Tile>,
    page_changed: Option<(Instant, Option<Tile>)>,
    scroll: f32,
    scroll_to: f32,
    /// Where the content ends below its top, for the scroll's limit.
    content_h: f32,
    view_h: f32,
    /// Eased values by key: hover glows and switch knobs.
    anim: HashMap<u32, f32>,
    tab_y: Option<f32>,
    hovered: Option<u32>,
    drag: Option<Opt>,
    /// A key setting waiting for its key (Zoom key): the next key or side mouse button sets it.
    capture: Option<Opt>,
    hits: Vec<(Hit, [f32; 4])>,
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
fn since(at: Option<Instant>, secs: f32) -> f32 {
    at.map_or(1.0, |at| (at.elapsed().as_secs_f32() / secs).clamp(0.0, 1.0))
}
fn with_alpha(c: u32, a: f32) -> u32 {
    let alpha = ((c >> 24) as f32 * a.clamp(0.0, 1.0)).round() as u32;
    (c & 0x00FF_FFFF) | alpha << 24
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(0) | ch(8) | ch(16) | ch(24)
}
fn inside(cursor: (f32, f32), [x, y, w, h]: [f32; 4]) -> bool {
    ui::hovered(cursor, x, y, w, h)
}
/// A box with its corners cut by a pixel: a rounded look at GUI scale.
fn rounded(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32) {
    if w < 3.0 || h < 3.0 {
        batch.fill(atlas, x, y, w, h, c);
        return;
    }
    batch.fill(atlas, x + 1.0, y, w - 2.0, h, c);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, c);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, c);
}
fn outline(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32) {
    batch.fill(atlas, x + 1.0, y, w - 2.0, 1.0, c);
    batch.fill(atlas, x + 1.0, y + h - 1.0, w - 2.0, 1.0, c);
    batch.fill(atlas, x, y + 1.0, 1.0, h - 2.0, c);
    batch.fill(atlas, x + w - 1.0, y + 1.0, 1.0, h - 2.0, c);
}
/// A neon glow round a box: rings fading out, `strength` 0..1.
fn glow(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4], c: u32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    for (grow, a) in [(1.0, 0.55), (2.0, 0.28), (3.0, 0.13), (4.0, 0.05)] {
        outline(
            batch,
            atlas,
            [x - grow, y - grow, w + grow * 2.0, h + grow * 2.0],
            with_alpha(c, a * strength),
        );
    }
}
/// Pixel art from rows of `X`, at `scale`.
fn pixels(batch: &mut HudBatch, atlas: &HudAtlas, rows: &[&str], x: f32, y: f32, scale: f32, c: u32) {
    for (j, row) in rows.iter().enumerate() {
        for (i, ch) in row.chars().enumerate() {
            if ch == 'X' {
                batch.fill(atlas, x + i as f32 * scale, y + j as f32 * scale, scale, scale, c);
            }
        }
    }
}
const GEAR: [&str; 7] = [
    "..X.X..", ".XXXXX.", "XXX.XXX", ".X...X.", "XXX.XXX", ".XXXXX.", "..X.X..",
];
/// `text` cut to `room` at `scale`, with an ellipsis where it was cut.
fn fit(atlas: &HudAtlas, text: &str, room: f32, scale: f32) -> String {
    let width = |s: &str| atlas.font.width(s) * scale;
    if width(text) <= room {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() && width(&format!("{out}…")) > room {
        out.pop();
    }
    format!("{}…", out.trim_end())
}
/// `text` in up to `lines` lines of `room` at `scale`, the last cut.
fn wrap(atlas: &HudAtlas, text: &str, room: f32, scale: f32, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if atlas.font.width(&next) * scale <= room || line.is_empty() {
            line = next;
        } else {
            out.push(std::mem::take(&mut line));
            line = word.to_owned();
            if out.len() == lines {
                break;
            }
        }
    }
    if out.len() < lines && !line.is_empty() {
        out.push(line);
    } else if out.len() == lines {
        let rest = text
            .split_whitespace()
            .skip(out.iter().map(|l| l.split_whitespace().count()).sum::<usize>() - out[lines - 1].split_whitespace().count())
            .collect::<Vec<_>>()
            .join(" ");
        out[lines - 1] = fit(atlas, &rest, room, scale);
    }
    out
}
fn key_of(tile: Tile) -> u32 {
    match tile {
        Tile::Opt(o) => o as u32,
        Tile::Fullbright => 9_999,
    }
}

/// Where the panel and its parts sit on a `w` × `h` screen.
struct Frame {
    panel: [f32; 4],
    sidebar: [f32; 4],
    content: [f32; 4],
    columns: usize,
    card_w: f32,
}
fn frame_for((w, h): (f32, f32)) -> Frame {
    let pw = (w - 16.0).min(460.0).max(200.0);
    let ph = (h - 16.0).min(280.0).max(150.0);
    let (px, py) = (((w - pw) / 2.0).floor(), ((h - ph) / 2.0).floor());
    let sidebar = [px, py, SIDEBAR_W, ph];
    let content = [px + SIDEBAR_W, py, pw - SIDEBAR_W, ph];
    let room = content[2] - PAD * 2.0;
    let columns = (((room + GAP) / (CARD_MIN_W + GAP)).floor() as usize).clamp(1, 4);
    let card_w = ((room - GAP * (columns as f32 - 1.0)) / columns as f32).floor();
    Frame {
        panel: [px, py, pw, ph],
        sidebar,
        content,
        columns,
        card_w,
    }
}

impl Game<'_> {
    fn tile_on(&self, tile: Tile) -> bool {
        match tile {
            Tile::Opt(o) => o.switch(&self.settings.extras.pvp).unwrap_or(false),
            Tile::Fullbright => self.settings.extras.fullbright,
        }
    }
    fn tile_name(tile: Tile) -> String {
        match tile {
            Tile::Opt(o) => Text::translate(o.caption_key(), &[]).plain(),
            Tile::Fullbright => horizon_client::lang::get_or("horizon.fenrir.menu.fullbright", "Fullbright"),
        }
    }
    fn tile_description(tile: Tile) -> String {
        match tile {
            Tile::Opt(o) => Text::translate(o.description_key(), &[]).plain(),
            Tile::Fullbright => horizon_client::lang::get_or(
                "horizon.fenrir.menu.fullbright.description",
                "See in the dark: full light everywhere, caves and nights included.",
            ),
        }
    }
    /// A mod's own settings: the options under it on the PvP & HUD page.
    fn tile_settings(tile: Tile) -> Vec<Opt> {
        let Tile::Opt(mod_) = tile else {
            return Vec::new();
        };
        horizon_client::pvp::rows()
            .into_iter()
            .filter_map(Result::ok)
            .filter(|o| *o != mod_ && o.parent() == Some(mod_))
            .collect()
    }
    fn menu_sound(&mut self, event: &str, pitch: f32, volume: f32) {
        self.audio.play_ui(event, pitch, volume);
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
        let m = &mut self.fenrir.menu;
        m.opened = Some(Instant::now());
        m.cards_at = m.opened;
        m.closing = None;
        m.view = None;
        m.page_changed = None;
        m.scroll = 0.0;
        m.scroll_to = 0.0;
        m.drag = None;
        self.menu_sound("minecraft:block.amethyst_block.chime", 1.5, 0.45);
    }
    /// Settings or the HUD editor opened from the menu closed: back to the menu, over the game.
    /// False when they weren't opened from it (or the world is gone).
    pub(super) fn back_to_fenrir_menu(&mut self) -> bool {
        if !std::mem::take(&mut self.fenrir.back_to_menu) || self.player.is_none() {
            return false;
        }
        self.set_screen(Screen::FenrirMenu);
        self.capture(false);
        self.fenrir.menu.closing = None;
        true
    }
    /// The menu fades out, then closes (`draw_fenrir_menu` finishes it).
    pub(super) fn close_fenrir_menu(&mut self) {
        if self.fenrir.menu.closing.is_some() {
            return;
        }
        self.settings.save(&Self::options_path());
        self.fenrir.menu.closing = Some(Instant::now());
        self.fenrir.menu.drag = None;
        self.menu_sound("minecraft:block.amethyst_block.chime", 0.9, 0.3);
    }
    fn finish_closing(&mut self) {
        self.fenrir.menu.closing = None;
        self.screen = Screen::Playing;
        self.capture(true);
    }
    /// Escape: a mod's settings go back to the cards; the cards close the menu.
    /// A key or side mouse button while a key setting waits for one: it is taken (Esc keeps the
    /// old key). `true`: the press went to the setting.
    pub(in crate::game) fn fenrir_menu_capture(&mut self, name: Option<&str>) -> bool {
        if self.screen != Screen::FenrirMenu {
            return false;
        }
        let Some(opt) = self.fenrir.menu.capture.take() else {
            return false;
        };
        let key = name
            .filter(|n| *n != "key.keyboard.escape")
            .and_then(horizon_client::pvp::zoom_key_name);
        if let (Opt::FenrirZoomKey, Some(key)) = (opt, key) {
            self.settings.extras.pvp.fenrir.zoom_key = key;
            self.settings.save(&Self::options_path());
            self.menu_sound("minecraft:block.note_block.pling", 1.4, 0.25);
        }
        true
    }
    pub(super) fn fenrir_menu_escape(&mut self) {
        if self.fenrir.menu.view.is_some() {
            self.fenrir_menu_page(None);
        } else {
            self.close_fenrir_menu();
        }
    }
    fn fenrir_menu_page(&mut self, view: Option<Tile>) {
        let m = &mut self.fenrir.menu;
        m.page_changed = Some((Instant::now(), m.view));
        m.view = view;
        m.scroll = 0.0;
        m.scroll_to = 0.0;
        m.drag = None;
        self.menu_sound("minecraft:item.book.page_turn", 1.25, 0.5);
    }
    pub(super) fn fenrir_menu_scroll(&mut self, d: f32) {
        let m = &mut self.fenrir.menu;
        let limit = (m.content_h - m.view_h).max(0.0);
        m.scroll_to = (m.scroll_to - d * 24.0).clamp(0.0, limit);
    }
    pub(super) fn fenrir_menu_drag(&mut self) {
        let Some(opt) = self.fenrir.menu.drag else {
            return;
        };
        let track = self.fenrir.menu.hits.iter().find_map(|(h, _)| match h {
            Hit::Slider(o, x, w) if *o == opt => Some((*x, *w)),
            _ => None,
        });
        if let Some((x, w)) = track {
            let at = ((self.cursor.0 - x) / w.max(1.0)).clamp(0.0, 1.0);
            opt.set_fraction(&mut self.settings.extras.pvp, at);
            self.apply_settings();
        }
    }
    pub(super) fn fenrir_menu_release(&mut self) {
        if self.fenrir.menu.drag.take().is_some() {
            self.settings.save(&Self::options_path());
            self.menu_sound("minecraft:ui.button.click", 1.6, 0.15);
        }
    }

    pub(super) fn draw_fenrir_menu(&mut self, batch: &mut HudBatch) {
        if let Some(at) = self.fenrir.menu.closing
            && at.elapsed().as_secs_f32() >= CLOSE_SECS
        {
            self.finish_closing();
            return;
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Background);
        let now = Instant::now();
        let dt = self
            .fenrir
            .menu
            .last
            .replace(now)
            .map_or(0.016, |l| now.duration_since(l).as_secs_f32().min(0.1));
        let (w, h) = (batch.width, batch.height);
        let f = frame_for((w, h));
        let cursor = self.cursor;
        let opening = ease_out(since(self.fenrir.menu.opened, OPEN_SECS));
        let closing = self.fenrir.menu.closing.map_or(0.0, |at| ease_out(at.elapsed().as_secs_f32() / CLOSE_SECS));
        let shown = opening * (1.0 - closing);
        // Smooth scrolling.
        {
            let m = &mut self.fenrir.menu;
            m.scroll += (m.scroll_to - m.scroll) * (1.0 - (-dt * 18.0).exp());
        }

        // Everything the menu draws fades with it; the dim behind it too.
        let start = batch.vertices.len();
        let atlas = &self.gui.atlas;
        batch.fill_gradient(atlas, (0.0, 0.0, w, h), rgba(6, 2, 18, 150), rgba(30, 6, 46, 170));
        let panel_start = batch.vertices.len();
        let [px, py, pw, ph] = f.panel;
        // Glow round the panel, the glass, and a neon edge along its top.
        glow(batch, atlas, f.panel, PINK, 0.55);
        rounded(batch, atlas, f.panel, PANEL);
        rounded(batch, atlas, f.sidebar, SIDEBAR);
        batch.fill(atlas, px + SIDEBAR_W, py + 1.0, 1.0, ph - 2.0, LINE);
        batch.fill_gradient(atlas, (px + 1.0, py, (pw - 2.0) / 2.0, 1.0), CYAN, CYAN);
        batch.fill_gradient(atlas, (px + pw / 2.0, py, pw / 2.0 - 1.0, 1.0), PINK, PINK);

        let mut hits: Vec<(Hit, [f32; 4])> = Vec::new();
        let mut hover: Option<u32> = None;
        let mut anim_targets: Vec<(u32, f32)> = Vec::new();
        let anim = |m: &MenuUi, key: u32| m.anim.get(&key).copied().unwrap_or(0.0);

        // --- The sidebar: the wolf and the name, the categories, the way to the rest.
        let [sx, sy, _, sh] = f.sidebar;
        pixels(batch, atlas, &WOLF, sx + 8.0, sy + 8.0, 1.5, CYAN);
        batch.text_styled(atlas, &Text::literal("FENRIR"), sx + 24.0, sy + 9.0, WHITE, true);
        ui::text_scaled(
            batch,
            atlas,
            &Text::literal(horizon_client::lang::get_or("horizon.fenrir.menu.title", "Mods")),
            sx + 24.0,
            sy + 19.0,
            0.6,
            MUTED,
        );
        let tabs_y = sy + 36.0;
        let tab_h = 18.0;
        let selected = usize::from(self.fenrir.menu_tab).min(TABS.len() - 1);
        let target_y = tabs_y + selected as f32 * (tab_h + 2.0);
        let pill_y = {
            let m = &mut self.fenrir.menu;
            let y = m.tab_y.unwrap_or(target_y);
            let y = y + (target_y - y) * (1.0 - (-dt * 16.0).exp());
            m.tab_y = Some(y);
            y
        };
        // The selected category's pill slides to it.
        let pill = [sx + 6.0, pill_y, SIDEBAR_W - 12.0, tab_h];
        glow(batch, atlas, pill, PINK, 0.35);
        rounded(batch, atlas, pill, rgba(52, 22, 92, 255));
        batch.fill(atlas, sx + 6.0, pill_y + 3.0, 2.0, tab_h - 6.0, PINK);
        for (i, (key, fallback, tiles)) in TABS.iter().enumerate() {
            let r = [sx + 6.0, tabs_y + i as f32 * (tab_h + 2.0), SIDEBAR_W - 12.0, tab_h];
            let hot = inside(cursor, r) && self.fenrir.menu.drag.is_none();
            let k = 50_000 + i as u32;
            if hot {
                hover = Some(k);
            }
            let glowing = anim(&self.fenrir.menu, k);
            anim_targets.push((k, if hot { 1.0 } else { 0.0 }));
            if i != selected && glowing > 0.01 {
                rounded(batch, atlas, r, with_alpha(rgba(52, 22, 92, 255), glowing * 0.6));
            }
            let label = horizon_client::lang::get_or(key, fallback);
            let on = tiles.iter().filter(|t| self.tile_on(**t)).count();
            let colour = if i == selected { WHITE } else { mix(MUTED, WHITE, glowing) };
            batch.text_styled(atlas, &Text::literal(label.clone()), r[0] + 8.0 + glowing * 1.5, r[1] + 5.0, colour, true);
            let count = Text::literal(format!("{on}/{}", tiles.len()));
            let cw = atlas.font.width_text(&count) * 0.6;
            ui::text_scaled(batch, atlas, &count, r[0] + r[2] - 5.0 - cw, r[1] + 7.0, 0.6, if on > 0 { CYAN } else { DIM });
            hits.push((Hit::Tab(i), r));
            widgets::record(&label, r, true);
            widgets::target(r);
            widgets::widget_cursor(hot, true);
        }
        // Edit HUD and All settings at the foot of the sidebar.
        let foot = [
            (Hit::EditHud, horizon_client::lang::get_or("horizon.fenrir.menu.edit_hud", "Edit HUD layout")),
            (Hit::AllSettings, horizon_client::lang::get_or("horizon.fenrir.menu.all", "All settings")),
        ];
        for (n, (hit, label)) in foot.iter().enumerate() {
            let r = [sx + 6.0, sy + sh - 44.0 + n as f32 * 20.0, SIDEBAR_W - 12.0, 16.0];
            let hot = inside(cursor, r) && self.fenrir.menu.drag.is_none();
            let k = 50_100 + n as u32;
            if hot {
                hover = Some(k);
            }
            let glowing = anim(&self.fenrir.menu, k);
            anim_targets.push((k, if hot { 1.0 } else { 0.0 }));
            glow(batch, atlas, r, CYAN, glowing * 0.6);
            rounded(batch, atlas, r, mix(rgba(30, 18, 60, 255), rgba(44, 28, 86, 255), glowing));
            let text = fit(atlas, label, r[2] - 8.0, 0.8);
            let tw = atlas.font.width(&text) * 0.8;
            ui::text_scaled(batch, atlas, &Text::literal(text), r[0] + (r[2] - tw) / 2.0, r[1] + 5.0, 0.8, mix(MUTED, WHITE, glowing));
            hits.push((*hit, r));
            widgets::record(label, r, true);
            widgets::target(r);
            widgets::widget_cursor(hot, true);
        }

        // --- The content: the header, then the cards or a mod's settings, sliding between them.
        let [cx, cy, cw, ch] = f.content;
        let close = [cx + cw - 16.0, cy + 6.0, 11.0, 11.0];
        {
            let hot = inside(cursor, close);
            if hot {
                hover = Some(50_200);
            }
            let c = if hot { PINK } else { MUTED };
            for i in 0..7 {
                let i = i as f32;
                batch.fill(atlas, close[0] + 2.0 + i, close[1] + 2.0 + i, 1.0, 1.0, c);
                batch.fill(atlas, close[0] + 8.0 - i, close[1] + 2.0 + i, 1.0, 1.0, c);
            }
            hits.push((Hit::Close, close));
        }
        let page = since(self.fenrir.menu.page_changed.map(|p| p.0), PAGE_SECS);
        let eased = ease_out(page);
        let into_settings = self.fenrir.menu.view.is_some();
        let list_top = cy + HEADER_H;
        let list = [cx, list_top, cw, ch - HEADER_H - 4.0];
        let scroll = self.fenrir.menu.scroll;
        let content_start = batch.vertices.len();
        // The page leaving, sliding away, while the new one slides in.
        let leaving = self.fenrir.menu.page_changed.filter(|_| page < 1.0).map(|p| p.1);
        let mut pages: Vec<(Option<Tile>, f32, f32)> = Vec::new();
        let dir = if into_settings { 1.0 } else { -1.0 };
        if let Some(old) = leaving {
            pages.push((old, -dir * eased * 40.0, 1.0 - eased));
        }
        pages.push((self.fenrir.menu.view, dir * (1.0 - eased) * 40.0, eased));
        let mut content_h: f32 = 0.0;
        for (n, (view, shift, alpha)) in pages.iter().copied().enumerate() {
            let current = n == pages.len() - 1;
            let page_start = batch.vertices.len();
            let x0 = cx + PAD + shift;
            match view {
                None => {
                    // Header: the category's name and how many are on.
                    let (key, fallback, tiles) = TABS[selected];
                    let title = horizon_client::lang::get_or(key, fallback);
                    batch.text_styled(atlas, &Text::literal(title), x0, cy + 8.0, WHITE, true);
                    let on = tiles.iter().filter(|t| self.tile_on(**t)).count();
                    let note = Text::literal(format!("{on} of {} on", tiles.len()));
                    let tw = atlas.font.width_text(&Text::literal(horizon_client::lang::get_or(key, fallback)));
                    ui::text_scaled(batch, atlas, &note, x0 + tw + 6.0, cy + 10.0, 0.6, MUTED);
                    let opened = self.fenrir.menu.cards_at;
                    let cards_start = batch.vertices.len();
                    for (i, &tile) in tiles.iter().enumerate() {
                        let (col, row) = (i % f.columns, i / f.columns);
                        // Each card comes in a little after the one before.
                        let delay = 0.03 * i as f32;
                        let appear = opened.map_or(1.0, |at| ease_out(((at.elapsed().as_secs_f32() - delay) / 0.25).max(0.0)));
                        let r = [
                            x0 + col as f32 * (f.card_w + GAP),
                            list_top + 4.0 + row as f32 * (CARD_H + GAP) - scroll + (1.0 - appear) * 8.0,
                            f.card_w,
                            CARD_H,
                        ];
                        if current {
                            content_h = content_h.max(r[1] + CARD_H - list_top + scroll + 6.0);
                        }
                        let card_start = batch.vertices.len();
                        let visible = r[1] + r[3] > list[1] && r[1] < list[1] + list[3];
                        let on = self.tile_on(tile);
                        let k = key_of(tile);
                        let hot = current && visible && inside(cursor, r) && inside(cursor, list) && self.fenrir.menu.drag.is_none();
                        if hot {
                            hover = Some(k);
                        }
                        let glowing = anim(&self.fenrir.menu, k);
                        let knob = anim(&self.fenrir.menu, 100_000 + k);
                        anim_targets.push((k, if hot { 1.0 } else { 0.0 }));
                        anim_targets.push((100_000 + k, if on { 1.0 } else { 0.0 }));
                        let r = [r[0], r[1] - glowing, r[2], r[3]];
                        glow(batch, atlas, r, mix(CYAN, PINK, knob), glowing * 0.9 + knob * 0.15);
                        rounded(batch, atlas, r, mix(CARD, CARD_HOT, glowing));
                        // A neon edge on the left, lit while on.
                        batch.fill_gradient(atlas, (r[0], r[1] + 3.0, 2.0, r[3] - 6.0), with_alpha(CYAN, 0.25 + 0.75 * knob), with_alpha(PINK, 0.25 + 0.75 * knob));
                        let name = Self::tile_name(tile);
                        let name = fit(atlas, &name, r[2] - 12.0, 1.0);
                        batch.text_styled(atlas, &Text::literal(name.clone()), r[0] + 7.0, r[1] + 5.0, WHITE, true);
                        let lines = wrap(atlas, &Self::tile_description(tile), r[2] - 12.0, 0.55, 2);
                        for (l, line) in lines.iter().enumerate() {
                            ui::text_scaled(batch, atlas, &Text::literal(line.clone()), r[0] + 7.0, r[1] + 16.0 + l as f32 * 5.5, 0.55, MUTED);
                        }
                        // The gear: its settings.
                        let gear = [r[0] + 5.0, r[1] + r[3] - 13.0, 11.0, 11.0];
                        let gear_hot = hot && inside(cursor, gear);
                        let has_settings = !Self::tile_settings(tile).is_empty();
                        // Only a mod with settings has a gear; one that is only on or off has none.
                        if has_settings {
                            let gear_colour = if gear_hot { CYAN } else { MUTED };
                            if gear_hot {
                                rounded(batch, atlas, gear, rgba(60, 36, 110, 255));
                            }
                            pixels(batch, atlas, &GEAR, gear[0] + 2.0, gear[1] + 2.0, 1.0, gear_colour);
                        }
                        // The switch: a pill whose knob slides, lit pink while on.
                        let sw = [r[0] + r[2] - 23.0, r[1] + r[3] - 12.0, 18.0, 9.0];
                        if knob > 0.05 {
                            glow(batch, atlas, sw, PINK, knob * 0.5);
                        }
                        rounded(batch, atlas, sw, mix(TRACK_OFF, PINK, knob));
                        batch.fill(atlas, sw[0] + 1.5 + knob * 8.0, sw[1] + 1.5, 6.0, 6.0, WHITE);
                        if visible && current {
                            // The gear before the card, so it wins the press.
                            if has_settings {
                                hits.push((Hit::Gear(tile), gear));
                            }
                            hits.push((Hit::Card(tile), r));
                            widgets::record(&name, r, true);
                            widgets::target(r);
                            widgets::widget_cursor(hot, true);
                        }
                        fade_since(batch, card_start, appear);
                    }
                    // Cards scrolled past the header are cut at the list's edge.
                    batch.clip_since(cards_start, cx + 1.0, list[1], cx + cw - 1.0, list[1] + list[3]);
                }
                Some(tile) => {
                    // Header: back, the mod's name, its switch.
                    let back = [x0 - 2.0, cy + 5.0, 34.0, 13.0];
                    let back_hot = current && inside(cursor, back);
                    if back_hot {
                        hover = Some(50_300);
                    }
                    rounded(batch, atlas, back, if back_hot { rgba(52, 22, 92, 255) } else { rgba(30, 18, 60, 255) });
                    ui::text_scaled(batch, atlas, &Text::literal("‹ Back"), back[0] + 4.0, back[1] + 3.5, 0.8, if back_hot { WHITE } else { MUTED });
                    let name = Self::tile_name(tile);
                    batch.text_styled(atlas, &Text::literal(fit(atlas, &name, cw - 110.0, 1.0)), x0 + 40.0, cy + 8.0, WHITE, true);
                    let on = self.tile_on(tile);
                    let k = key_of(tile);
                    let knob = anim(&self.fenrir.menu, 100_000 + k);
                    anim_targets.push((100_000 + k, if on { 1.0 } else { 0.0 }));
                    let sw = [cx + cw - 46.0 + shift, cy + 7.0, 22.0, 10.0];
                    glow(batch, atlas, sw, PINK, knob * 0.5);
                    rounded(batch, atlas, sw, mix(TRACK_OFF, PINK, knob));
                    batch.fill(atlas, sw[0] + 1.5 + knob * 11.0, sw[1] + 1.5, 7.0, 7.0, WHITE);
                    if current {
                        hits.push((Hit::Back, back));
                        hits.push((Hit::Card(tile), sw));
                    }
                    let rows_start = batch.vertices.len();
                    // Its description, then a row per setting.
                    let desc = wrap(atlas, &Self::tile_description(tile), cw - PAD * 2.0, 0.6, 2);
                    let mut y = list_top + 2.0 - scroll;
                    for line in &desc {
                        ui::text_scaled(batch, atlas, &Text::literal(line.clone()), x0, y, 0.6, MUTED);
                        y += 6.0;
                    }
                    y += 4.0;
                    let settings = Self::tile_settings(tile);
                    if settings.is_empty() {
                        ui::text_scaled(
                            batch,
                            atlas,
                            &Text::literal(horizon_client::lang::get_or("horizon.fenrir.menu.no_settings", "Nothing to set: it is on or off.")),
                            x0,
                            y + 4.0,
                            0.8,
                            DIM,
                        );
                    }
                    let extras = &self.settings.extras;
                    let pvp = &extras.pvp;
                    for opt in settings {
                        let r = [x0, y, cw - PAD * 2.0, ROW_H - 3.0];
                        let row_hot = current && inside(cursor, r) && inside(cursor, list);
                        let k = 200_000 + opt as u32;
                        if row_hot && self.fenrir.menu.drag.is_none() {
                            hover = Some(k);
                        }
                        let glowing = anim(&self.fenrir.menu, k);
                        anim_targets.push((k, if row_hot { 1.0 } else { 0.0 }));
                        rounded(batch, atlas, r, mix(CARD, CARD_HOT, glowing));
                        let label = Text::translate(opt.caption_key(), &[]).plain();
                        let label_room = r[2] * 0.5;
                        batch.text_styled(atlas, &Text::literal(fit(atlas, &label, label_room, 1.0)), r[0] + 6.0, r[1] + 4.0, WHITE, true);
                        let d = Text::translate(opt.description_key(), &[]).plain();
                        ui::text_scaled(batch, atlas, &Text::literal(fit(atlas, &d, label_room, 0.55)), r[0] + 6.0, r[1] + 14.0, 0.55, MUTED);
                        let control_x = r[0] + r[2] * 0.55;
                        let control_w = r[2] * 0.45 - 6.0;
                        let visible = r[1] + r[3] > list[1] && r[1] < list[1] + list[3];
                        if let Some(on) = opt.switch(pvp) {
                            let kk = 300_000 + opt as u32;
                            let knob = anim(&self.fenrir.menu, kk);
                            anim_targets.push((kk, if on { 1.0 } else { 0.0 }));
                            let sw = [r[0] + r[2] - 26.0, r[1] + 6.0, 20.0, 10.0];
                            glow(batch, atlas, sw, PINK, knob * 0.45);
                            rounded(batch, atlas, sw, mix(TRACK_OFF, PINK, knob));
                            batch.fill(atlas, sw[0] + 1.5 + knob * 10.0, sw[1] + 1.5, 7.0, 7.0, WHITE);
                            if visible && current {
                                hits.push((Hit::Row(opt), r));
                            }
                        } else if let Some((position, _)) = opt.fraction(pvp) {
                            // A slider: its track, the filled part glowing, a knob, the value.
                            let value = value_of(opt, extras);
                            let vw = atlas.font.width(&value) * 0.8;
                            let track = [control_x, r[1] + 9.0, control_w - vw - 8.0, 3.0];
                            let dragging = self.fenrir.menu.drag == Some(opt);
                            rounded(batch, atlas, [track[0], track[1], track[2], track[3]], TRACK_OFF);
                            let fill = track[2] * position;
                            batch.fill_gradient(atlas, (track[0], track[1], fill, track[3]), CYAN, PINK);
                            let knob = [track[0] + fill - 3.0, track[1] - 3.0, 7.0, 9.0];
                            if dragging || row_hot {
                                glow(batch, atlas, knob, PINK, if dragging { 0.9 } else { 0.5 });
                            }
                            rounded(batch, atlas, knob, WHITE);
                            ui::text_scaled(batch, atlas, &Text::literal(value), r[0] + r[2] - 6.0 - vw, r[1] + 8.0, 0.8, if dragging { PINK } else { MUTED });
                            if visible && current {
                                hits.push((Hit::Slider(opt, track[0], track[2]), [control_x - 4.0, r[1], control_w + 4.0, r[3]]));
                            }
                        } else {
                            // A choice: its value in a pill, arrows either side. A key setting
                            // waiting for its key says so.
                            let waiting = self.fenrir.menu.capture == Some(opt);
                            let value = if waiting {
                                Text::translate("horizon.fenrir.menu.press_key", &[]).plain()
                            } else {
                                value_of(opt, extras)
                            };
                            let pill = [control_x, r[1] + 4.0, control_w, 14.0];
                            let hot = current && inside(cursor, pill);
                            rounded(batch, atlas, pill, if hot { rgba(60, 36, 110, 255) } else { rgba(36, 22, 70, 255) });
                            glow(batch, atlas, pill, CYAN, if hot { 0.45 } else { 0.0 });
                            let shown = fit(atlas, &value, pill[2] - 22.0, 0.8);
                            let vw = atlas.font.width(&shown) * 0.8;
                            ui::text_scaled(batch, atlas, &Text::literal(shown), pill[0] + (pill[2] - vw) / 2.0, pill[1] + 4.0, 0.8, WHITE);
                            ui::text_scaled(batch, atlas, &Text::literal("‹"), pill[0] + 3.0, pill[1] + 3.5, 0.8, CYAN);
                            ui::text_scaled(batch, atlas, &Text::literal("›"), pill[0] + pill[2] - 6.0, pill[1] + 3.5, 0.8, PINK);
                            if visible && current {
                                hits.push((Hit::Row(opt), pill));
                            }
                        }
                        y += ROW_H;
                    }
                    if current {
                        content_h = y + scroll - list_top + 4.0;
                    }
                    batch.clip_since(rows_start, cx + 1.0, list[1], cx + cw - 1.0, list[1] + list[3]);
                }
            }
            fade_since(batch, page_start, alpha);
        }
        batch.clip_since(content_start, list[0] + 1.0, cy + 1.0, list[0] + list[2] - 1.0, list[1] + list[3]);
        // The scroll bar, while the content runs past the bottom.
        let view_h = list[3];
        if content_h > view_h + 1.0 {
            let bar_h = (view_h * view_h / content_h).max(14.0);
            let bar_y = list[1] + (view_h - bar_h) * (scroll / (content_h - view_h)).clamp(0.0, 1.0);
            rounded(batch, atlas, [cx + cw - 4.0, bar_y, 2.0, bar_h], with_alpha(PINK, 0.7));
        }
        // The whole panel rises a little and grows into place as it fades in.
        let rise = (1.0 - shown) * 10.0;
        for v in &mut batch.vertices[panel_start..] {
            v.pos[1] += rise;
        }
        let grow = 0.96 + 0.04 * shown;
        batch.scale_since(panel_start, px + pw / 2.0, py + ph / 2.0, grow, grow);
        fade_since(batch, start, shown);

        // Motion: each eased value moves toward its target.
        let m = &mut self.fenrir.menu;
        let step = 1.0 - (-dt * 14.0).exp();
        for (k, target) in anim_targets {
            let v = m.anim.entry(k).or_insert(target);
            *v += (target - *v) * step;
        }
        m.hits = hits;
        m.content_h = content_h;
        m.view_h = view_h;
        m.scroll_to = m.scroll_to.clamp(0.0, (content_h - view_h).max(0.0));
        // A soft tick as the cursor comes onto something new.
        let fresh = hover.is_some() && hover != m.hovered;
        m.hovered = hover;
        if fresh && closing == 0.0 {
            self.menu_sound("minecraft:block.note_block.hat", 2.0, 0.08);
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
    }

    pub(super) fn fenrir_menu_press(&mut self, right: bool) {
        // A click while a key setting waits for its key: it keeps its old key.
        if self.fenrir.menu.capture.take().is_some() {
            return;
        }
        if self.fenrir.menu.closing.is_some() {
            return;
        }
        let cursor = self.cursor;
        let Some(hit) = self
            .fenrir
            .menu
            .hits
            .iter()
            .find(|(_, r)| inside(cursor, *r))
            .map(|(h, _)| *h)
        else {
            return;
        };
        match hit {
            Hit::Tab(i) => {
                if usize::from(self.fenrir.menu_tab) != i || self.fenrir.menu.view.is_some() {
                    self.fenrir.menu_tab = i as u8;
                    let m = &mut self.fenrir.menu;
                    m.view = None;
                    m.page_changed = None;
                    m.scroll = 0.0;
                    m.scroll_to = 0.0;
                    m.cards_at = Some(Instant::now());
                    self.menu_sound("minecraft:ui.button.click", 1.4, 0.2);
                }
            }
            Hit::Close => self.close_fenrir_menu(),
            Hit::Back => self.fenrir_menu_page(None),
            Hit::Gear(tile) => self.fenrir_menu_page(Some(tile)),
            Hit::Card(tile) if right => {
                if !Self::tile_settings(tile).is_empty() {
                    self.fenrir_menu_page(Some(tile));
                }
            }
            Hit::Card(tile) => {
                let on = self.tile_on(tile);
                match tile {
                    Tile::Opt(o) => o.cycle(&mut self.settings.extras.pvp, false),
                    Tile::Fullbright => {
                        self.settings.extras.fullbright = !self.settings.extras.fullbright
                    }
                }
                self.settings.save(&Self::options_path());
                self.apply_settings();
                self.hold_fullbright();
                self.menu_sound("minecraft:block.note_block.pling", if on { 0.9 } else { 1.6 }, 0.3);
            }
            Hit::EditHud | Hit::AllSettings => {
                self.audio.play_button_click();
                self.settings.save(&Self::options_path());
                self.fenrir.menu.closing = None;
                if hit == Hit::EditHud {
                    self.open_hud_editor(false);
                    self.fenrir.back_to_menu = self.screen == Screen::HudEditor;
                } else {
                    self.open_options_at(false, horizon_client::options_ui::Page::Pvp);
                    self.fenrir.back_to_menu = true;
                }
            }
            Hit::Row(Opt::FenrirZoomKey) => {
                self.fenrir.menu.capture = Some(Opt::FenrirZoomKey);
                self.menu_sound("minecraft:ui.button.click", 1.6, 0.2);
            }
            Hit::Row(opt) => {
                let was = opt.switch(&self.settings.extras.pvp);
                opt.cycle(&mut self.settings.extras.pvp, right);
                self.settings.save(&Self::options_path());
                self.apply_settings();
                let pitch = match was {
                    Some(true) => 0.9,
                    Some(false) => 1.6,
                    None => 1.3,
                };
                self.menu_sound("minecraft:block.note_block.pling", pitch, 0.25);
            }
            Hit::Slider(opt, ..) => {
                self.fenrir.menu.drag = Some(opt);
                self.fenrir_menu_drag();
                self.menu_sound("minecraft:ui.button.click", 1.8, 0.15);
            }
        }
    }
}

/// An option's value as its settings show it.
fn value_of(opt: Opt, extras: &horizon_client::extras::Extras) -> String {
    horizon_client::extras::Item::Pvp(opt).value(extras)
}

/// Every vertex drawn since `start` at `alpha` of its opacity.
fn fade_since(batch: &mut HudBatch, start: usize, alpha: f32) {
    if alpha >= 0.999 {
        return;
    }
    for v in &mut batch.vertices[start..] {
        v.color = with_alpha(v.color, alpha);
    }
}

/// The wolf of the Fenrir mark, as rows.
const WOLF: [&str; 8] = [
    ".X....X.", ".XX..XX.", ".XXXXXX.", "XXXXXXXX", "XX.XX.XX", ".XXXXXX.", "..XXXX..", "...XX...",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_and_its_cards_fit_a_small_screen() {
        for screen in [(320.0, 240.0), (427.0, 240.0), (640.0, 360.0)] {
            let f = frame_for(screen);
            let [px, py, pw, ph] = f.panel;
            assert!(px >= 0.0 && py >= 0.0 && px + pw <= screen.0 && py + ph <= screen.1);
            let used = f.columns as f32 * f.card_w + (f.columns as f32 - 1.0) * GAP;
            assert!(used <= f.content[2] - PAD * 2.0 + 0.5);
        }
    }
}
