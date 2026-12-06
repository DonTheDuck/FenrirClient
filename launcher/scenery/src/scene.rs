//! Fenrir: the sunset became a night sky in space: a nebula across it, three layers of stars
//! drifting and twinkling, the odd shooting star, and the constellation Fenrir (a wolf) tracing
//! itself in light. What follows is the sunset this was built on.
//!
//! The pixel sunset behind the glass look: a port of the website's `HorizonScene`
//! (horizon-site `components/horizon-scene.tsx`, as the launcher mockup draws it with
//! `wideSun={{ x: 0.72, scale: 1.1, rise: 0.1 }}`), with its seeds, its random draws in the same
//! order and its colour sums, so the same window size gives the same picture.
//!
//! The website paints two canvases each frame. Here the parts that never move (the sky's
//! gradients, the sun's halo, the three ridges with their trees and fog) are baked into images
//! once per window size; what moves is a few hundred quads a frame: the stars, a meteor, the
//! clouds and the sun in runs of one colour, and the fireflies. The scene is its own view, so a
//! frame of it doesn't build the launcher's pages again: GPUI Fast draws them from the last frame.
//!
//! A player's accent other than the violet tints the whole picture as the mockup does: a layer
//! of `color-mix(in oklab, accent 58%, #767676)` over it with `mix-blend-mode: color` (each
//! colour keeps its luminance and takes the tint's hue and chroma, [`color_blend`]). The blend
//! is the same sum on every colour, so it is done where each colour is painted.
//!
//! [`Backdrop`] is the same picture blurred, for the glass plates (`glass.rs`): GPUI has no
//! backdrop filter, but the only thing under a plate is this scene.
#![allow(dead_code)]
use crate::art;
use crate::sky::{motion, Clock, Motion};
use gpui::{
    canvas, div, fill, img, point, prelude::*, px, size, Bounds, Context, Corners, Hsla, Pixels,
    RenderImage, Rgba, Window,
};
use std::f64::consts::PI;
use std::sync::Arc;
use std::time::{Duration, Instant};

// Fenrir: a synthwave night, deep navy through violet to hot pink at the horizon.
const SKY: [u32; 15] = [
    0x07051a, 0x0b0626, 0x110833, 0x180b42, 0x1f0d4f, 0x2a0f5c, 0x3a1068, 0x4d1272, 0x631379,
    0x7c167f, 0x981a84, 0xb31f86, 0xcc2a86, 0xe33d88, 0xf5598d,
];
const SKY_STEPS: usize = SKY.len() - 4;
/// The sky gradient's stop positions, `(i / SKY_STEPS)^(1 / 2.3)`: `sky_rgb` runs once per
/// texel of the baked sky, so they are worked out once, not per texel.
static SKY_STOPS: std::sync::LazyLock<[f64; SKY_STEPS + 1]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| (i as f64 / SKY_STEPS as f64).powf(1. / 2.3))
});
// Fenrir's striped sun: yellow at the top to hot pink at the bottom.
const SUN: [u32; 7] = [
    0xfff7a8, 0xfff275, 0xffc865, 0xff9e7a, 0xff7a95, 0xff58a8, 0xff4fb8,
];
const HALO: u32 = 0xff5fb0;
const FOG: u32 = 0xd9449a;
const RIM: u32 = 0xff9ad6;
/// The neon grid on the ground and the line where it meets the sky.
const GRID: u32 = 0xff4fb8;
const CLOUD_HIGH: u32 = 0x5f2c7c;
const CLOUD_LOW: u32 = 0xc95985;
const CLOUD_TOP: u32 = 0xf3a6bd;
const FIREFLY: u32 = 0xffd98c;
const STAR_COOL: u32 = 0xd2c8ff;
const STAR_WARM: u32 = 0xfff3e4;
const MARGIN: i32 = 20;
/// The mockup's sun: right of centre, a little bigger and higher (`wideSun`), on wide windows.
const WIDE_SUN: (f64, f64, f64) = (0.72, 1.1, 0.1);
/// The website draws a frame when 31 ms have passed since the last.
const TICK: Duration = Duration::from_millis(31);
/// How long the scene keeps moving after the window loses focus.
const UNFOCUSED: Duration = Duration::from_secs(10);

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0., 1.);
    t * t * (3. - 2. * t)
}

/// JavaScript's `Math.round`: halves go up.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The website's `mix`: each channel `a + (b - a) * t`, cut to an integer as its bit operations do.
fn mix(a: u32, b: u32, t: f64) -> u32 {
    [16, 8, 0].iter().fold(0, |out, &s| {
        let (x, y) = (((a >> s) & 255) as f64, ((b >> s) & 255) as f64);
        out | ((x + (y - x) * t) as i64 as u32 & 255) << s
    })
}

/// The website's `rng`: mulberry32.
struct Rng(i32);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let s = self.0;
        let mut t = (s ^ ((s as u32) >> 15) as i32).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(61 | t)) ^ t;
        ((t ^ ((t as u32) >> 14) as i32) as u32) as f64 / 4294967296.
    }
}

/// The website's `noise1d`: four octaves of smoothed value noise over 256 random lattice points,
/// kept as 32-bit floats like its `Float32Array`.
struct Noise([f32; 256]);

impl Noise {
    fn new(seed: i32) -> Noise {
        let mut rng = Rng(seed);
        Noise(std::array::from_fn(|_| rng.next() as f32))
    }

    fn at(&self, x: f64) -> f64 {
        let (mut value, mut amp, mut freq, mut norm) = (0., 0.5, 1., 0.);
        for _ in 0..4 {
            let p = x * freq;
            let i = p.floor();
            let s = p - i;
            let i = i as i64;
            let a = self.0[(i & 255) as usize] as f64;
            let b = self.0[((i + 1) & 255) as usize] as f64;
            value += (a + (b - a) * s * s * (3. - 2. * s)) * amp;
            norm += amp;
            amp *= 0.5;
            freq *= 2.1;
        }
        value / norm
    }
}

const TREES: [&[&str]; 3] = [
    &[
        "..###..", ".#####.", "#######", "#######", ".#####.", "...#...", "...#...",
    ],
    &[
        "..#..", "..#..", ".###.", "..#..", ".###.", "#####", "..#..", "..#..",
    ],
    &[".###.", "#####", "#####", "..#..", "..#.."],
];

struct Star {
    x: f64,
    y: f64,
    size: f64,
    b: f64,
    phase: f64,
    speed: f64,
    sparkle: bool,
    cool: bool,
}

struct Cloud {
    x0: f64,
    y: i32,
    w: i32,
    h: i32,
    /// 1 body, 2 the lit bottom row, 3 the top edge.
    mask: Vec<u8>,
    speed: f64,
    depth: f64,
    body: u32,
    rim_base: f64,
}

struct Ridge {
    top: Vec<i32>,
    depth: f64,
    color: u32,
    rim: u32,
    rim_strength: f64,
    /// Trees standing on it: their column and sprite.
    trees: Vec<(i32, usize)>,
}

struct Firefly {
    x: f64,
    y: f64,
    phase: f64,
    blink: f64,
}

/// One window size's scene, as the website's `buildScene` makes it. Lengths are texels (`px`
/// logical pixels square) except the stars', which are logical pixels.
pub struct Model {
    width: f64,
    px: f64,
    w: i32,
    h: i32,
    horizon: i32,
    fog_top: i32,
    fog_bottom: i32,
    sun: (i32, i32, i32),
    glow: Vec<f64>,
    stars: Vec<Star>,
    clouds: Vec<Cloud>,
    ridges: Vec<Ridge>,
    flies: Vec<Firefly>,
    /// The constellation Fenrir: its box's left, top and width, in logical pixels.
    wolf: (f64, f64, f64),
}

/// The constellation Fenrir, a wolf howling: its stars in a box 1 wide and `WOLF_ASPECT` high
/// (nose, brow, ear tip, ear back, neck, back, tail root, tail tip, haunch, hind paw, fore paw,
/// chest, throat, jaw), and the lines between them.
const WOLF: [(f64, f64); 14] = [
    (0.06, 0.08),
    (0.2, 0.15),
    (0.27, 0.0),
    (0.33, 0.19),
    (0.42, 0.33),
    (0.63, 0.44),
    (0.82, 0.5),
    (0.98, 0.33),
    (0.84, 0.72),
    (0.8, 0.98),
    (0.42, 0.98),
    (0.36, 0.63),
    (0.23, 0.33),
    (0.12, 0.17),
];
const WOLF_ASPECT: f64 = 0.8;
const WOLF_LINES: [(usize, usize); 15] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (4, 5),
    (5, 6),
    (6, 7),
    (6, 8),
    (8, 9),
    (8, 11),
    (11, 10),
    (11, 12),
    (12, 13),
    (13, 0),
    (4, 12),
];
const NEBULA_VIOLET: u32 = 0x7a2cff;
const NEBULA_PINK: u32 = 0xff4fb8;
const NEBULA_CYAN: u32 = 0x38d6ff;
const WOLF_STAR: u32 = 0xbfe9ff;
const WOLF_LINE: u32 = 0x8fd8ff;

/// Value noise in two dimensions, four octaves, 0 to 1.
fn noise2(x: f64, y: f64, seed: u32) -> f64 {
    let hash = |i: i64, j: i64| -> f64 {
        let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ u64::from(seed).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 32;
        (h & 0xFFFF) as f64 / 65535.
    };
    let (mut value, mut amp, mut freq, mut norm) = (0., 0.5, 1., 0.);
    for _ in 0..4 {
        let (px_, py) = (x * freq, y * freq);
        let (i, j) = (px_.floor(), py.floor());
        let (fx, fy) = (px_ - i, py - j);
        let (sx, sy) = (fx * fx * (3. - 2. * fx), fy * fy * (3. - 2. * fy));
        let (i, j) = (i as i64, j as i64);
        let top = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * sx;
        let bottom = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * sx;
        value += (top + (bottom - top) * sy) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    value / norm
}

fn make_cloud(rand: &mut Rng, w: i32, h: i32) -> Vec<u8> {
    let mut mask = vec![0u8; (w * h).max(0) as usize];
    let mut lobe = |rand: &mut Rng, from: i32, to: i32| {
        let (mut left, mut right, mut y) = (from, to, h);
        while y > 0 && right - left > 3 {
            let mut k = y.min(1 + (rand.next() * 2.).floor() as i32);
            while k > 0 {
                y -= 1;
                for x in left..right {
                    mask[(y * w + x) as usize] = 1;
                }
                k -= 1;
            }
            let span = (right - left) as f64;
            left += 1f64.max(round(span * (0.06 + rand.next() * 0.2))) as i32;
            right -= 1f64.max(round(span * (0.06 + rand.next() * 0.2))) as i32;
        }
    };
    lobe(rand, 0, w);
    if w > 24 && rand.next() < 0.75 {
        let a = round(w as f64 * (0.1 + rand.next() * 0.4)) as i32;
        let to = w.min(a + round(w as f64 * (0.35 + rand.next() * 0.2)) as i32);
        lobe(rand, a, to);
    }
    for i in 0..(w * h) as usize {
        if mask[i] == 0 {
            continue;
        }
        if i >= ((h - 1) * w) as usize {
            mask[i] = 2;
        } else if i < w as usize || mask[i - w as usize] == 0 {
            mask[i] = 3;
        }
    }
    mask
}

impl Model {
    /// The scene for a window `width` × `height` logical pixels, its land `clamp(30 % of the
    /// height, 180, 320)` high as the website's default.
    pub fn new(width: f64, height: f64) -> Model {
        let land_height = clamp(height * 0.3, 180., 320.);
        let (sun_x, sun_scale, sun_rise) = if width >= 1024. {
            WIDE_SUN
        } else {
            (0.5, 1., 0.)
        };
        let px = clamp(round(width / 340.), 3., 6.);
        let w = (width / px).ceil() as i32;
        let h = (height / px).ceil() as i32;
        let land = land_height / px;
        // Fenrir: a lower horizon than the sunset's, for more of the neon grid.
        let _ = (sun_scale, sun_rise, sun_x);
        // Fenrir: no land; the sky is the whole window.
        let horizon = h + 2;
        // The constellation sits right of the middle, where the pages leave the sky open.
        let wolf_w = (width * 0.3).min(height * 0.62 / WOLF_ASPECT).max(160.);
        let wolf = (width * 0.64 - wolf_w * 0.5, height * 0.16, wolf_w);
        // The "sun" is now the glow behind the constellation (the halo layer, which breathes).
        let r = round(wolf_w * 0.75 / 2.4 / px) as i32;
        let sun = (
            round((wolf.0 + wolf_w * 0.5) / px) as i32,
            round((wolf.1 + wolf_w * WOLF_ASPECT * 0.5) / px) as i32,
            r.max(1),
        );
        let fog_top = round(horizon as f64 - land * 0.18) as i32;
        let glow = (0..w)
            .map(|x| {
                let d = (x - sun.0) as f64 / (w as f64 * 0.3);
                (-d * d).exp()
            })
            .collect::<Vec<_>>();
        let sky_at = |y: f64| {
            let f = clamp(y / horizon as f64, 0., 1.).powf(2.3) * SKY_STEPS as f64;
            let i = f.floor() as usize;
            mix(SKY[i], SKY[(i + 1).min(SKY.len() - 1)], f - i as f64)
        };

        let mut rand = Rng(7);
        let sky_height = horizon as f64 * px;
        let star_count = round(width * height / 2600.) as usize;
        let mut stars = Vec::with_capacity(star_count);
        let _ = sky_height;
        for _ in 0..star_count {
            let x = rand.next() * width;
            let y = rand.next() * height;
            let size = if rand.next() < 0.15 {
                1.8
            } else {
                1. + rand.next() * 0.4
            };
            let b = if rand.next() < 0.1 {
                0.8 + rand.next() * 0.2
            } else {
                0.25 + rand.next() * 0.4
            };
            stars.push(Star {
                x,
                y,
                size,
                b,
                phase: rand.next() * PI * 2.,
                speed: 0.5 + rand.next() * 2.,
                sparkle: rand.next() < 0.06,
                cool: rand.next() < 0.35,
            });
        }

        let mut clouds = Vec::new();
        let mut add_cloud = |rand: &mut Rng, y: f64, cw: f64, ch: f64, speed: f64, depth: f64| {
            let t = clamp(
                (y - horizon as f64 * 0.45) / (horizon as f64 * 0.55),
                0.,
                1.,
            );
            let x0 = rand.next() * (w as f64 + cw);
            let (cw, ch) = (round(cw) as i32, round(ch) as i32);
            clouds.push(Cloud {
                x0,
                y: round(y) as i32,
                w: cw,
                h: ch,
                mask: make_cloud(rand, cw, ch),
                speed,
                depth,
                body: mix(sky_at(y), mix(CLOUD_HIGH, CLOUD_LOW, t * t), 0.55),
                rim_base: 0.15 + t * 0.35,
            });
        };
        for _ in 0..0 {
            let cw = (120. + rand.next() * 140.) / px;
            let y = horizon as f64 - land * (0.45 + rand.next() * 0.25);
            let ch = cw * (0.2 + rand.next() * 0.06);
            let speed = 0.5 + rand.next() * 0.8;
            add_cloud(&mut rand, y, cw, ch, speed, 0.4);
        }
        for _ in 0..0 {
            let y = horizon as f64 - 5. - rand.next() * land * 0.4;
            let cw = w as f64 * (0.08 + rand.next() * 0.12);
            let ch = 3. + rand.next() * 3.;
            let speed = 1. + rand.next() * 1.6;
            add_cloud(&mut rand, y, cw, ch, speed, 0.8);
        }

        let cols = w + MARGIN * 2;
        #[allow(clippy::too_many_arguments)]
        let ridge = |seed: i32,
                     base: f64,
                     amp: f64,
                     block: i32,
                     feature: f64,
                     valley: f64,
                     depth: f64,
                     color: u32,
                     rim: u32,
                     rim_strength: f64| {
            let n = Noise::new(seed);
            let mut top = vec![0i32; cols as usize];
            let mut i = 0;
            while i < cols {
                let x = (i - MARGIN) as f64 + block as f64 / 2.;
                let d = (x - sun.0 as f64).abs() / (w as f64 * 0.5);
                let env = valley + (1. - valley) * (d * d * 1.8).min(1.);
                let v = clamp((n.at(x * px / feature) - 0.2) / 0.6, 0., 1.);
                let y = round((base - amp * env * v) / block as f64) as i32 * block;
                for k in 0..block {
                    if i + k < cols {
                        top[(i + k) as usize] = y;
                    }
                }
                i += block;
            }
            Ridge {
                top,
                depth,
                color,
                rim,
                rim_strength,
                trees: Vec::new(),
            }
        };
        let hz = horizon as f64;
        let mut ridges = vec![
            // Fenrir: dark violet mountains with a neon rim, then flat ground for the grid,
            // its first row the glowing horizon line.
            ridge(
                11,
                hz,
                land * 0.34,
                2,
                170.,
                0.2,
                0.25,
                0x2a0b4f,
                0xff4fb8,
                1.,
            ),
            ridge(23, hz, 0., 2, 130., 1., 0.55, 0x12052a, GRID, 1.),
            ridge(37, hz, 0., 2, 100., 1., 1., 0x12052a, GRID, 1.),
        ];
        let _ = &TREES;
        ridges.clear();

        let flies = (0..0usize)
            .map(|_| Firefly {
                x: rand.next() * w as f64,
                y: hz + land * (0.3 + rand.next() * 0.6),
                phase: rand.next() * PI * 2.,
                blink: 0.6 + rand.next() * 0.9,
            })
            .collect();

        Model {
            width,
            px,
            w,
            h,
            horizon,
            fog_top,
            fog_bottom: round(hz + land * 0.26) as i32,
            sun,
            glow,
            stars,
            clouds,
            ridges,
            flies,
            wolf,
        }
    }

    /// The static sky (`paintStaticSky`) at a point in logical pixels, as straight RGB in 0..=1:
    /// the gradient to the horizon, the sun's glow on it and the haze over the land.
    fn sky_rgb(&self, x: f64, y: f64) -> [f64; 3] {
        // Fenrir's space: near black above, deep violet below, a nebula along a diagonal band.
        let height = (self.h as f64 * self.px).max(1.);
        let (u, v) = (x / self.width.max(1.), y / height);
        let mut c = gradient(
            &[(0., 0x04020c, 1.), (0.55, 0x0b0620, 1.), (1., 0x1c0a35, 1.)],
            clamp(v, 0., 1.),
        )
        .0;
        // The band, from the lower left to the upper right.
        let d = v - (0.92 - 0.78 * u);
        let band = (-(d / 0.2).powi(2)).exp();
        let cloud = noise2(x / 300., y / 300., 1);
        let hue = noise2(x / 170. + 7.3, y / 170. + 2.1, 2);
        let lit = band * smoothstep(0.32, 0.8, cloud);
        let colour = if hue < 0.45 {
            lerp(rgb(NEBULA_CYAN), rgb(NEBULA_VIOLET), hue / 0.45)
        } else {
            lerp(rgb(NEBULA_VIOLET), rgb(NEBULA_PINK), (hue - 0.45) / 0.55)
        };
        c = over(c, (colour, 0.5 * lit));
        // A finer wisp over it, and dark dust lanes through it.
        let wisp = noise2(x / 80. + 3., y / 80. + 9., 3);
        c = over(
            c,
            (rgb(NEBULA_PINK), 0.12 * band * smoothstep(0.6, 0.9, wisp)),
        );
        let dust = noise2(x / 110. + 11., y / 110. + 5., 4);
        c = lerp(c, [0., 0., 0.], 0.45 * band * smoothstep(0.55, 0.8, dust));
        // Faint glows in two corners.
        let corner =
            |cu: f64, cv: f64, spread: f64| (-((u - cu).powi(2) + (v - cv).powi(2)) / spread).exp();
        c = over(c, (rgb(NEBULA_PINK), 0.14 * corner(0.05, 1.0, 0.09)));
        c = over(c, (rgb(NEBULA_CYAN), 0.08 * corner(0.95, 0.05, 0.07)));
        c
    }

    /// The sun's halo at a point, its brightest at `a` (the website breathes it between 0.45 and
    /// 0.5).
    fn halo(&self, x: f64, y: f64, a: f64) -> ([f64; 3], f64) {
        let (sx, sy) = (self.sun.0 as f64 * self.px, self.sun.1 as f64 * self.px);
        let r = self.sun.2 as f64 * 2.4 * self.px;
        let d = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() / r;
        gradient(
            &[
                (0., NEBULA_VIOLET, a * 0.5),
                (0.5, NEBULA_VIOLET, a * 0.16),
                (1., NEBULA_VIOLET, 0.),
            ],
            d.min(1.),
        )
    }

    /// The pixel layer's moving parts at `time` (clouds, then the sun), as runs of one colour:
    /// `(x, y, length, colour)` in texels, fog already laid over the ones in its band.
    fn runs(&self, time: f64, view: (f64, f64)) -> Vec<(i32, i32, i32, u32)> {
        let mut runs = Vec::new();
        let push = |runs: &mut Vec<(i32, i32, i32, u32)>, x: i32, y: i32, c: u32| {
            let c = self.fogged(x, y, c);
            match runs.last_mut() {
                Some((rx, ry, len, rc)) if *ry == y && *rx + *len == x && *rc == c => *len += 1,
                _ => runs.push((x, y, 1, c)),
            }
        };
        for c in &self.clouds {
            let span = (self.w + c.w + 16) as f64;
            let shifted = (c.x0 + c.speed * time - view.0 * c.depth * 3.) % span;
            let left = round((shifted + span) % span) as i32 - c.w - 8;
            for cy in 0..c.h {
                let y = c.y + cy;
                if y < 0 || y >= self.h {
                    continue;
                }
                for cx in 0..c.w {
                    let m = c.mask[(cy * c.w + cx) as usize];
                    let x = left + cx;
                    if m == 0 || x < 0 || x >= self.w {
                        continue;
                    }
                    let color = match m {
                        2 => mix(c.body, RIM, c.rim_base + 0.5 * self.glow[x as usize]),
                        3 => mix(c.body, CLOUD_TOP, 0.14),
                        _ => c.body,
                    };
                    push(&mut runs, x, y, color);
                }
            }
        }
        // Fenrir: no sun.
        if self.sun.2 > 0 {
            return runs;
        }
        // The sun, in slices that drift down (`drawSun`).
        let (sx, sy, r) = (
            self.sun.0 as f64 + round(-view.0 * 1.5),
            self.sun.1 as f64,
            self.sun.2 as f64,
        );
        let stripe = (r / 5.).round().max(4.);
        let phase = time * 2.2;
        let first = (sy - r).ceil().max(0.) as i32;
        let last = ((sy + r).floor() as i32).min(self.h - 1);
        for y in first..=last {
            let dy = y as f64 + 0.5 - sy;
            let half = (r * r - dy * dy).sqrt();
            if half.is_nan() || half <= 0. {
                continue;
            }
            let v = (dy + r) / (2. * r);
            if v > 0.38 {
                let gap = 1. + (v - 0.38) / (1. - 0.38) * stripe * 0.6;
                if (y as f64 - sy - phase).rem_euclid(stripe) < gap {
                    continue;
                }
            }
            let f = v * (SUN.len() - 1) as f64;
            let i = f.floor() as usize;
            let color = mix(SUN[i], SUN[(i + 1).min(SUN.len() - 1)], f - i as f64);
            let from = round(sx - half).max(0.) as i32;
            let to = (round(sx + half) as i32).min(self.w);
            for x in from..to {
                push(&mut runs, x, y, color);
            }
        }
        runs
    }

    /// `c` at texel (`x`, `y`) with the fog the first ridge lays over everything drawn so far.
    fn fogged(&self, x: i32, y: i32, c: u32) -> u32 {
        if y < self.fog_top.max(0) || y >= self.fog_bottom.min(self.h) {
            return c;
        }
        let t = if y < self.horizon {
            (y - self.fog_top) as f64 / (self.horizon - self.fog_top) as f64
        } else {
            1. - (y - self.horizon) as f64 / (self.fog_bottom - self.horizon) as f64
        };
        let g = self.glow[(x.clamp(0, self.w - 1)) as usize];
        mix(c, FOG, t * t * (0.16 + 0.3 * g))
    }

    /// Ridge `n` as texels (straight RGBA, 0 where empty), all its columns (`w + 2 × MARGIN`)
    /// from its highest texel to the bottom of the window plus `extra` rows, and the first row's
    /// texel `y`.
    fn ridge_texels(&self, n: usize, extra: i32) -> (Vec<[u8; 4]>, i32, i32, i32) {
        let ridge = &self.ridges[n];
        let cols = ridge.top.len() as i32;
        let tallest = ridge
            .trees
            .iter()
            .map(|&(_, s)| TREES[s].len() as i32)
            .max()
            .unwrap_or(0);
        let top_row = ridge.top.iter().copied().min().unwrap_or(0) - tallest;
        let rows = self.h + extra - top_row;
        let mut out = vec![[0u8; 4]; (cols * rows).max(0) as usize];
        let glow = |i: i32| self.glow[(i - MARGIN).clamp(0, self.w - 1) as usize];
        let mut put = |x: i32, y: i32, c: u32| {
            if x >= 0 && x < cols && y >= top_row && y < top_row + rows {
                let [r, g, b] = [16, 8, 0].map(|s| ((c >> s) & 255) as u8);
                out[((y - top_row) * cols + x) as usize] = [r, g, b, 255];
            }
        };
        for i in 0..cols {
            let top = ridge.top[i as usize];
            let left = ridge.top[(i - 1).max(0) as usize];
            let right = ridge.top[(i + 1).min(cols - 1) as usize];
            let rim = mix(ridge.color, ridge.rim, glow(i) * ridge.rim_strength);
            for y in top.max(top_row)..top_row + rows {
                let c = if y == top || y < left || y < right {
                    rim
                } else {
                    ridge.color
                };
                let c = if n == 0 {
                    self.fogged(i - MARGIN, y, c)
                } else {
                    c
                };
                put(i, y, c);
            }
        }
        for &(col, sprite) in &ridge.trees {
            let ground = ridge.top[col as usize];
            let rows_ = TREES[sprite];
            let trunk = rows_[rows_.len() - 1].find('#').unwrap_or(0) as i32;
            for (ty, row) in rows_.iter().enumerate() {
                let y = ground - rows_.len() as i32 + ty as i32;
                for (tx, ch) in row.chars().enumerate() {
                    if ch == '#' {
                        put(col - trunk + tx as i32, y, ridge.color);
                    }
                }
            }
        }
        (out, cols, rows, top_row)
    }
}

fn rgb(c: u32) -> [f64; 3] {
    [16, 8, 0].map(|s| ((c >> s) & 255) as f64 / 255.)
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn over(under: [f64; 3], (c, a): ([f64; 3], f64)) -> [f64; 3] {
    [0, 1, 2].map(|i| c[i] * a + under[i] * (1. - a))
}

/// A canvas gradient's colour and opacity at `d` between its stops (interpolated unpremultiplied).
fn gradient(stops: &[(f64, u32, f64)], d: f64) -> ([f64; 3], f64) {
    let mut i = 0;
    while i + 2 < stops.len() && d > stops[i + 1].0 {
        i += 1;
    }
    let (p0, c0, a0) = stops[i];
    let (p1, c1, a1) = stops[i + 1];
    let t = clamp((d - p0) / (p1 - p0), 0., 1.);
    (lerp(rgb(c0), rgb(c1), t), a0 + (a1 - a0) * t)
}

fn byte(v: f64) -> u8 {
    (clamp(v, 0., 1.) * 255.).round() as u8
}

/// A smooth picture of `w` × `h` texels, stretched over its place.
#[derive(Clone)]
struct Smooth {
    image: Arc<RenderImage>,
    w: usize,
    h: usize,
}

impl Smooth {
    /// The texels' colours and opacities. The image gets a border of one texel, its edges
    /// repeated: GPUI samples its atlas linearly, so a stretched image's outer half-texels would
    /// otherwise blend in whatever image sits next to it in the atlas (a dark seam).
    fn new(w: usize, h: usize, pixels: impl Fn(usize, usize) -> ([f64; 3], f64)) -> Smooth {
        let mut buf = image::RgbaImage::new(w as u32 + 2, h as u32 + 2);
        for (y, row) in buf.rows_mut().enumerate() {
            for (x, p) in row.enumerate() {
                let (c, a) = pixels(x.clamp(1, w) - 1, y.clamp(1, h) - 1);
                // BGRA, straight alpha: GPUI blends images by their alpha.
                *p = image::Rgba([byte(c[2]), byte(c[1]), byte(c[0]), byte(a)]);
            }
        }
        Smooth {
            image: Arc::new(RenderImage::new([image::Frame::new(buf)])),
            w,
            h,
        }
    }

    /// Paints the picture over `bounds`, its border just outside them.
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let tx = f32::from(bounds.size.width) / self.w as f32;
        let ty = f32::from(bounds.size.height) / self.h as f32;
        let outer = Bounds::new(
            bounds.origin - point(px(tx), px(ty)),
            bounds.size + size(px(tx * 2.), px(ty * 2.)),
        );
        let _ = window.paint_image(
            bounds,
            outer,
            Corners::default(),
            self.image.clone(),
            0,
            false,
        );
    }
}

/// One window size's images: the sky, the halo at full strength, and the three ridges with
/// where each one's top row is.
struct Baked {
    key: (u32, u32, u32),
    tint: Option<u32>,
    /// The cheaper sky (performance mode) this picture was baked with.
    fast: bool,
    /// Shared with a worker blurring the plates' backdrop from it.
    model: Arc<Model>,
    sky: Smooth,
    halo: (Smooth, Bounds<Pixels>),
    ridges: Vec<(Arc<RenderImage>, i32, i32, i32)>,
}

/// The rows a ridge image has below the window, for it to rise with the pointer.
const RIDGE_EXTRA: i32 = 4;
/// Logical pixels per texel of the baked sky in performance mode: its gradients are smooth.
const SKY_TEXEL: f64 = 4.;

impl Baked {
    fn new(width: f64, height: f64, scale: f32, tint: Option<u32>, fast: bool) -> Baked {
        let model = Model::new(width, height);
        let tint_rgb = tint.map(rgb);
        let tinted = |c: [f64; 3]| tint_rgb.map_or(c, |t| color_blend(c, t));
        // The sky's gradients are smooth: half the window's logical size is enough, and a
        // quarter of it in performance mode.
        let texel = if fast { SKY_TEXEL } else { 2. };
        let (sw, sh) = (
            ((width / texel).ceil() as usize).max(1),
            ((height / texel).ceil() as usize).max(1),
        );
        let sky = Smooth::new(sw, sh, |x, y| {
            (
                tinted(model.sky_rgb((x as f64 + 0.5) * texel, (y as f64 + 0.5) * texel)),
                1.,
            )
        });
        let r = model.sun.2 as f64 * 2.4 * model.px;
        let (cx, cy) = (model.sun.0 as f64 * model.px, model.sun.1 as f64 * model.px);
        let side = ((r * 2.) / 2.).ceil().max(1.) as usize;
        let halo = Smooth::new(side, side, |x, y| {
            let (c, a) = model.halo(
                cx - r + (x as f64 + 0.5) * 2.,
                cy - r + (y as f64 + 0.5) * 2.,
                0.5,
            );
            (tinted(c), a)
        });
        let halo_bounds = Bounds::new(
            point(px((cx - r) as f32), px((cy - r) as f32)),
            size(px((side * 2) as f32), px((side * 2) as f32)),
        );
        let ridges = (0..model.ridges.len())
            .map(|n| {
                let (mut texels, cols, rows, top) = model.ridge_texels(n, RIDGE_EXTRA);
                if let Some(t) = tint {
                    for texel in texels.iter_mut().filter(|t| t[3] > 0) {
                        let c = (texel[0] as u32) << 16 | (texel[1] as u32) << 8 | texel[2] as u32;
                        let c = tinted_u32(c, Some(t));
                        *texel = [(c >> 16) as u8, (c >> 8) as u8, c as u8, texel[3]];
                    }
                }
                let image = art::bake(
                    &texels,
                    cols as usize,
                    rows as usize,
                    model.px as f32,
                    scale,
                );
                (image, cols, rows, top)
            })
            .collect();
        Baked {
            key: key(width, height, scale),
            tint,
            fast,
            model: Arc::new(model),
            sky,
            halo: (halo, halo_bounds),
            ridges,
        }
    }

    fn images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        [self.sky.image, self.halo.0.image]
            .into_iter()
            .chain(self.ridges.into_iter().map(|r| r.0))
    }
}

fn key(width: f64, height: f64, scale: f32) -> (u32, u32, u32) {
    (
        width.round() as u32,
        height.round() as u32,
        (scale * 100.).round() as u32,
    )
}

/// The scene's view: the window's background, drawn again on its own while it moves.
pub struct Scene {
    baked: Option<Baked>,
    replaced: Vec<Arc<RenderImage>>,
    clock: Clock,
    unfocused: Option<Instant>,
    /// The pointer's parallax: where the view is, and where it eases to.
    view: (f64, f64),
    target: (f64, f64),
    last: Option<Instant>,
    /// The frame timer in flight, if any.
    waking: bool,
    /// The accent's tint (the mockup's `mix-blend-mode: color` layer); none for the violet.
    tint: Option<u32>,
    /// The glass plates' blur in px.
    blur: f32,
    /// The window (its `key`), blur and look the plates' backdrop was made for: a new accent
    /// needs neither a new backdrop nor a new blur.
    backdrop_for: Option<((u32, u32, u32), f32, bool)>,
    /// A bake of a new tint is running on a worker thread (one at a time: the next waits).
    baking: bool,
    /// The plates' backdrop is being blurred again on a worker (one at a time, as `baking`).
    blurring: bool,
    /// Performance mode: a quarter-resolution sky, a box blur, resizes baked in the background
    /// and no frame per mouse move.
    fast: bool,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub fn new() -> Scene {
        Scene {
            baked: None,
            replaced: Vec::new(),
            clock: Clock::default(),
            unfocused: None,
            view: (0., 0.),
            target: (0., 0.),
            last: None,
            waking: false,
            tint: None,
            blur: horizon_theme::glass::BLUR,
            backdrop_for: None,
            baking: false,
            blurring: false,
            fast: false,
        }
    }

    /// The player's accent (none for the violet, else the colour every colour of the scene takes
    /// the hue and chroma of) and the plates' blur. The scene is baked again when the tint
    /// changes, the plates' backdrop blurred again when the blur does.
    pub fn set_look(&mut self, tint: Option<u32>, blur: f32, cx: &mut Context<Self>) {
        if self.tint != tint || self.blur != blur {
            if self.tint != tint {
                // The plates' backdrop takes the new tint as it is read: no blur again.
                crate::glass::set_backdrop_tint(tint);
            }
            self.tint = tint;
            self.blur = blur;
            cx.notify();
        }
    }

    /// Turns performance mode on or off: a quarter-resolution sky, a box blur, resizes baked in
    /// the background and the scene not restarted by every mouse move. The pictures are rebuilt
    /// once when it changes.
    pub fn set_performance(&mut self, fast: bool, cx: &mut Context<Self>) {
        if self.fast != fast {
            self.fast = fast;
            self.backdrop_for = None;
            cx.notify();
        }
    }

    /// Makes `baked` the picture shown; the images it replaces are dropped on the next frame.
    fn install(&mut self, baked: Baked) {
        if let Some(old) = self.baked.replace(baked) {
            self.replaced.extend(old.images());
        }
    }

    /// Bakes the scene for the tint now wanted on a worker thread, the last picture staying on
    /// screen meanwhile. When it lands, `render` sees whether yet another tint is wanted (a drag
    /// goes on) and starts the next bake: bakes never pile up, and the last tint is always baked.
    fn bake_in_background(&mut self, width: f64, height: f64, scale: f32, cx: &mut Context<Self>) {
        self.baking = true;
        let tint = self.tint;
        let fast = self.fast;
        cx.spawn(async move |this, cx| {
            let baked = cx
                .background_executor()
                .spawn(async move { Baked::new(width, height, scale, tint, fast) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.baking = false;
                this.install(baked);
                cx.notify();
            });
        })
        .detach();
    }

    /// The pointer moved to `at` in a window `size` big: the ridges, clouds and stars lean
    /// towards it (the website's `onPointer`).
    pub fn point(
        &mut self,
        at: gpui::Point<Pixels>,
        window: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if motion() == Motion::Still {
            return;
        }
        let w = f64::from(f32::from(window.width)).max(1.);
        let h = f64::from(f32::from(window.height)).max(1.);
        self.target = (
            f64::from(f32::from(at.x)) / w * 2. - 1.,
            f64::from(f32::from(at.y)) / h * 2. - 1.,
        );
        // The 31 ms timer already draws the new target; a frame per mouse event only restarts
        // a scene that stopped (unfocused for over 10 s), which performance mode skips.
        if !self.fast || !self.waking {
            cx.notify();
        }
    }

    fn wake(&mut self, after: Duration, cx: &mut Context<Self>) {
        if self.waking {
            return;
        }
        self.waking = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update(cx, |this, cx| {
                this.waking = false;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Scene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.replaced.drain(..) {
            let _ = window.drop_image(image);
        }
        let viewport = window.viewport_size();
        let (width, height) = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        let scale = window.scale_factor();
        let size_key = key(width, height, scale);
        // The first frame is baked here, and in the default look a new window size too: a
        // picture of another size would be wrong meanwhile. Performance mode keeps the picture
        // shown (its layers stretch) and bakes a resize in the background.
        let needs_sync = self.baked.is_none()
            || (!self.fast && self.baked.as_ref().map(|b| b.key) != Some(size_key));
        if needs_sync {
            let baked = Baked::new(width, height, scale, self.tint, self.fast);
            self.install(baked);
        }
        // Performance mode: the cheap bake runs right here, so a new accent reaches the
        // background in the same frame as the buttons (0 ms, as on the components).
        let stale_look = self
            .baked
            .as_ref()
            .is_some_and(|b| b.tint != self.tint || b.fast != self.fast);
        if self.fast && stale_look {
            let baked = Baked::new(width, height, scale, self.tint, self.fast);
            self.install(baked);
        }
        if !self.baking
            && self
                .baked
                .as_ref()
                .is_some_and(|b| b.key != size_key || b.tint != self.tint || b.fast != self.fast)
        {
            self.bake_in_background(width, height, scale, cx);
        }
        // The plates' backdrop follows the picture shown, the blur and the look. Performance
        // mode's plates are solid, so nothing samples the scene and no backdrop is built.
        if !self.fast {
            let shown = self.baked.as_ref().expect("baked above");
            let backdrop_for = (shown.key, self.blur, false);
            if self.backdrop_for != Some(backdrop_for) {
                if self.backdrop_for.is_none() {
                    // The first one is made here: the plates have nothing to frost before it.
                    crate::glass::set_backdrop(&shown.model, self.tint, self.blur, false);
                    self.backdrop_for = Some(backdrop_for);
                } else if !self.blurring {
                    // A new blur or window size: blurred on a worker, the plates keeping the
                    // last backdrop meanwhile, so dragging Blur never holds a frame. When it
                    // lands, the next frame sees whether yet another is wanted.
                    self.blurring = true;
                    let (model, blur) = (shown.model.clone(), self.blur);
                    cx.spawn(async move |this, cx| {
                        let backdrop = cx
                            .background_executor()
                            .spawn(async move { crate::glass::blur_backdrop(&model, blur) })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            this.blurring = false;
                            crate::glass::put_backdrop(backdrop, this.tint);
                            this.backdrop_for = Some(backdrop_for);
                            // The plates are drawn by the launcher's view, not this one.
                            cx.refresh_windows();
                        });
                    })
                    .detach();
                }
            }
        }

        let now = Instant::now();
        if window.is_window_active() {
            self.unfocused = None;
        } else {
            self.unfocused.get_or_insert(now);
        }
        let run = match motion() {
            Motion::Still => false,
            Motion::InFront => self.unfocused.is_none_or(|since| now - since < UNFOCUSED),
            Motion::Always => true,
        };
        self.clock.set(run, now);
        // The view eases towards the pointer as the website's does (`dt * 3` a frame).
        let dt = self.last.map_or(0., |l| (now - l).as_secs_f64().min(0.1));
        self.last = run.then_some(now);
        let ease = (dt * 3.).min(1.);
        self.view.0 += (self.target.0 - self.view.0) * ease;
        self.view.1 += (self.target.1 - self.view.1) * ease;
        let time = self.clock.at(now).as_secs_f64();
        if run {
            self.wake(TICK, cx);
        }

        let baked = self.baked.as_ref().expect("baked above");
        let m = &baked.model;
        let view = self.view;
        let tx = m.px as f32;
        let halo_strength = (0.75 + 0.25 * (time * 0.45).sin()) as f32;

        // The sky's moving parts (`renderSky`): stars and the odd meteor, in logical pixels.
        let shift = -view.0 * 4.;
        let tint = self.tint;
        let (star_cool, star_warm) = (tinted_u32(STAR_COOL, tint), tinted_u32(STAR_WARM, tint));
        let mut stars: Vec<(Bounds<Pixels>, f32, Hsla)> = Vec::new();
        for s in &m.stars {
            let twinkle = 0.5 + 0.5 * (time * s.speed + s.phase).sin();
            let alpha = s.b * (0.35 + 0.65 * twinkle);
            if alpha < 0.04 {
                continue;
            }
            // Fenrir: three depths drifting left, the nearer (bigger) stars faster.
            let drift = if s.size > 1.5 {
                6.
            } else if s.cool {
                3.
            } else {
                1.5
            };
            let x = (s.x + shift * drift / 3. - time * drift).rem_euclid(m.width + 8.) - 4.;
            let color = |a: f64| -> Hsla {
                let c = if s.cool { star_cool } else { star_warm };
                gpui::rgba(c << 8 | (a * 255.).round() as u32).into()
            };
            let r = s.size / 2.;
            stars.push((rect(x - r, s.y - r, s.size, s.size), r as f32, color(alpha)));
            if s.sparkle && twinkle > 0.65 {
                let arm = (twinkle - 0.65) * 10.;
                stars.push((
                    rect(x - arm, s.y - 0.3, arm * 2., 0.6),
                    0.,
                    color(alpha * 0.45),
                ));
                stars.push((
                    rect(x - 0.3, s.y - arm, 0.6, arm * 2.),
                    0.,
                    color(alpha * 0.45),
                ));
            }
        }
        stars.extend(meteor(time, m.width, m.h as f64 * m.px * 1.4, star_warm));

        let mut runs = m.runs(time, view);
        if tint.is_some() {
            for run in &mut runs {
                run.3 = tinted_u32(run.3, tint);
            }
        }

        // The constellation Fenrir: its lines as small dots, a light running along them one
        // line after another every 14 s, its stars breathing with a glow around each.
        let (wx, wy, ww) = m.wolf;
        let (wx, wy) = (wx - view.0 * 10., wy - view.1 * 4.);
        let at = |i: usize| {
            let (u, v) = WOLF[i];
            (wx + u * ww, wy + v * ww * WOLF_ASPECT)
        };
        let line_colour = tinted_u32(WOLF_LINE, tint);
        let star_colour = tinted_u32(WOLF_STAR, tint);
        let cycle = 14.;
        let trace = (time / cycle).fract() * (WOLF_LINES.len() as f64 + 3.);
        let mut wolf: Vec<(Bounds<Pixels>, f32, Hsla)> = Vec::new();
        for (n, &(a, b)) in WOLF_LINES.iter().enumerate() {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            let length = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            let dots = (length / 4.).ceil().max(1.) as usize;
            // How far the running light has come along this line (0 to 1), and its afterglow.
            let along = clamp(trace - n as f64, 0., 1.);
            let after = clamp(1. - (trace - n as f64 - 1.) / 3., 0., 1.);
            for k in 1..dots {
                let f = k as f64 / dots as f64;
                let lit = if f <= along {
                    0.35 * after.max(0.4)
                } else {
                    0.
                };
                let head = if (f - along).abs() < 0.06 && along < 1. {
                    0.5
                } else {
                    0.
                };
                let a = 0.16 + lit + head;
                let (x, y) = (ax + (bx - ax) * f, ay + (by - ay) * f);
                wolf.push((
                    rect(x - 0.7, y - 0.7, 1.4, 1.4),
                    0.7,
                    alpha(line_colour, a).into(),
                ));
            }
        }
        for (i, _) in WOLF.iter().enumerate() {
            let (x, y) = at(i);
            let breath = 0.75 + 0.25 * (time * 1.3 + i as f64 * 0.9).sin();
            let r = if i == 0 || i == 7 { 2.6 } else { 2. };
            for (scale, a) in [(4.5, 0.08), (2.6, 0.18), (1., 0.95)] {
                let rr = r * scale * if scale > 1. { breath } else { 1. };
                wolf.push((
                    rect(x - rr, y - rr, rr * 2., rr * 2.),
                    rr as f32,
                    alpha(star_colour, a * breath).into(),
                ));
            }
        }
        stars.extend(wolf);

        let mut root = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .bg(gpui::rgb(horizon_theme::glass::PAGE))
            .child(layer(baked.sky.clone(), None))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(halo_strength)
                    .child(layer(baked.halo.0.clone(), Some(baked.halo.1))),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        for (b, r, c) in stars {
                            let b = Bounds::new(b.origin + bounds.origin, b.size);
                            window.paint_quad(fill(b, c).corner_radii(px(r)));
                        }
                        for (x, y, len, c) in runs {
                            let b = Bounds::new(
                                bounds.origin + point(px(x as f32 * tx), px(y as f32 * tx)),
                                size(px(len as f32 * tx), px(tx)),
                            );
                            window.paint_quad(fill(b, gpui::rgb(c)));
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        for (n, (image, cols, rows, top)) in baked.ridges.iter().enumerate() {
            let depth = m.ridges[n].depth;
            let ox = round(-view.0 * depth * 8.) as f32;
            let oy = round(-view.1 * depth * 2.) as f32;
            root = root.child(
                img(image.clone())
                    .absolute()
                    .left(px((ox - MARGIN as f32) * tx))
                    .top(px((*top as f32 + oy) * tx))
                    .w(px(*cols as f32 * tx))
                    .h(px(*rows as f32 * tx)),
            );
        }
        let _ = (&m.flies, FIREFLY);
        root
    }
}

/// A layer of the scene painting `picture` over the whole window, or over `at` (window
/// coordinates).
fn layer(picture: Smooth, at: Option<Bounds<Pixels>>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let place = at.map_or(bounds, |b| Bounds::new(bounds.origin + b.origin, b.size));
            picture.paint(place, window);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Bounds<Pixels> {
    Bounds::new(
        point(px(x as f32), px(y as f32)),
        size(px(w as f32), px(h as f32)),
    )
}

fn alpha(c: u32, a: f64) -> Rgba {
    gpui::rgba(c << 8 | (clamp(a, 0., 1.) * 255.).round() as u32)
}

/// The meteor of the 9-second window `time` falls in, if one is crossing the sky: its trail as
/// small dots fading from the head (the website strokes a 1.5 px line with a gradient).
fn meteor(time: f64, width: f64, sky_height: f64, colour: u32) -> Vec<(Bounds<Pixels>, f32, Hsla)> {
    let window9 = (time / 9.).floor();
    let mut rand = Rng((window9 as i64 * 7919 + 13) as i32);
    let age = time - window9 * 9. - (1. + rand.next() * 5.);
    if !(age > 0. && age < 0.9 && rand.next() < 0.8) {
        return Vec::new();
    }
    let dir = if rand.next() < 0.5 { -1. } else { 1. };
    let travel = width * 0.5 * age;
    let hx = width * (0.15 + rand.next() * 0.7) + dir * 0.87 * travel;
    let hy = sky_height * (0.05 + rand.next() * 0.22) + 0.5 * travel;
    let life = (age / 0.9 * PI).sin();
    if hy >= sky_height * 0.7 {
        return Vec::new();
    }
    let steps = 74;
    (0..steps)
        .map(|i| {
            let f = i as f64 / steps as f64;
            let (x, y) = (hx - dir * 0.87 * 110. * f, hy - 0.5 * 110. * f);
            let c: Hsla = alpha(colour, life * (1. - f)).into();
            (rect(x - 0.75, y - 0.75, 1.5, 1.5), 0.75, c)
        })
        .collect()
}

/// The scene blurred as `.hzl-glass` and `.hzl-float` see it through their backdrop filters
/// (blur, then `saturate(140%)`, and `brightness(0.62)` for the float): one colour per texel at
/// the scene's first frame, without the stars (a 24 px blur leaves nothing of them).
///
/// The accent's tint is not in the blurred texels: `color_blend` keeps the backdrop's luminance
/// and blur is linear, so tinting after the blur gives (up to gamut clipping) what tinting
/// before it did. A new accent is then a cheap [`set_tint`](Self::set_tint), not a new blur.
pub struct Backdrop {
    pub w: usize,
    pub h: usize,
    /// Logical pixels per texel.
    pub px: f64,
    /// The blurred scene before tint, saturation and brightness: one colour per texel.
    glass: Vec<[f32; 3]>,
    float: Vec<[f32; 3]>,
    /// The accent's tint, laid over a blurred colour as it is read.
    tint: Option<[f64; 3]>,
    /// No blur: texels are read as squares, since filtering between them would soften the pixel
    /// art the blur setting is meant to leave sharp (#12062).
    sharp: bool,
}

impl Backdrop {
    pub fn new(m: &Model, blur: f64, fast: bool) -> Backdrop {
        let (w, h) = (m.w as usize, m.h as usize);
        let mut base = vec![[0f64; 3]; w * h];
        for (i, c) in base.iter_mut().enumerate() {
            let (x, y) = (((i % w) as f64 + 0.5) * m.px, ((i / w) as f64 + 0.5) * m.px);
            *c = over(m.sky_rgb(x, y), m.halo(x, y, 0.45));
        }
        let mut put = |x: i32, y: i32, c: u32| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                base[y as usize * w + x as usize] = rgb(c);
            }
        };
        for (x, y, len, c) in m.runs(0., (0., 0.)) {
            for dx in 0..len {
                put(x + dx, y, c);
            }
        }
        for n in 0..m.ridges.len() {
            let (texels, cols, rows, top) = m.ridge_texels(n, 0);
            for row in 0..rows {
                for col in 0..cols {
                    let [r, g, b, a] = texels[(row * cols + col) as usize];
                    if a > 0 {
                        put(
                            col - MARGIN,
                            top + row,
                            (r as u32) << 16 | (g as u32) << 8 | b as u32,
                        );
                    }
                }
            }
        }
        Backdrop::from_texels(&base, w, h, m.px, blur, fast)
    }

    /// The backdrop of any picture: `base` is `w` × `h` colours (0 to 1), `px` logical pixels
    /// each, blurred by `blur` px (a box blur when `fast`).
    pub fn from_texels(
        base: &[[f64; 3]],
        w: usize,
        h: usize,
        px: f64,
        blur: f64,
        fast: bool,
    ) -> Backdrop {
        let blurred = |sigma: f64| -> Vec<[f32; 3]> {
            let texels = if fast {
                box_blur_rgb(base, w, h, sigma / px)
            } else {
                gaussian_blur_rgb(base, w, h, sigma / px)
            };
            texels.into_iter().map(|c| c.map(|v| v as f32)).collect()
        };
        Backdrop {
            w,
            h,
            px,
            glass: blurred(blur),
            float: blurred(if blur <= 0. { 0. } else { blur + 24. }),
            tint: None,
            sharp: blur <= 0.,
        }
    }

    /// Lays `tint` (none for the violet) over the backdrop from now on; true if it changed.
    pub fn set_tint(&mut self, tint: Option<u32>) -> bool {
        let tint = tint.map(rgb);
        let changed = self.tint != tint;
        self.tint = tint;
        changed
    }

    /// The blurred colour at a point in logical pixels (bilinear between texel centres, or the
    /// texel under it with no blur), tinted,
    /// saturated and dimmed as the filters do.
    pub fn at(&self, float: bool, x: f64, y: f64) -> [f32; 3] {
        let grid = if float { &self.float } else { &self.glass };
        if self.sharp {
            let x = clamp((x / self.px).floor(), 0., (self.w - 1) as f64) as usize;
            let y = clamp((y / self.px).floor(), 0., (self.h - 1) as f64) as usize;
            return self.finish(grid[y * self.w + x], float);
        }
        let fx = clamp(x / self.px - 0.5, 0., (self.w - 1) as f64);
        let fy = clamp(y / self.px - 0.5, 0., (self.h - 1) as f64);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
        let px = |x: usize, y: usize| grid[y * self.w + x];
        let l = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
        let blurred = l(
            l(px(x0, y0), px(x1, y0), tx),
            l(px(x0, y1), px(x1, y1), tx),
            ty,
        );
        self.finish(blurred, float)
    }

    /// A backdrop colour tinted, saturated and dimmed as the filters do.
    fn finish(&self, blurred: [f32; 3], float: bool) -> [f32; 3] {
        let mut c = blurred.map(f64::from);
        if let Some(t) = self.tint {
            c = color_blend(c, t);
        }
        let brightness = if float { 0.62 } else { 1. };
        saturate(c, 1.4).map(|v| (clamp(v, 0., 1.) * brightness) as f32)
    }
}

/// CSS's `color` blend of `source` over `backdrop` (0 to 1, sRGB): the source's hue and chroma at
/// the backdrop's luminance (`SetLum(Cs, Lum(Cb))` in Compositing and Blending Level 1).
fn color_blend(backdrop: [f64; 3], source: [f64; 3]) -> [f64; 3] {
    let lum = |c: [f64; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let d = lum(backdrop) - lum(source);
    let c = source.map(|v| v + d);
    let l = lum(c);
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let c = if n < 0. {
        c.map(|v| l + (v - l) * l / (l - n))
    } else {
        c
    };
    if x > 1. {
        c.map(|v| l + (v - l) * (1. - l) / (x - l))
    } else {
        c
    }
}

/// `c` under the tint, if any.
fn tinted_u32(c: u32, tint: Option<u32>) -> u32 {
    let Some(t) = tint else {
        return c;
    };
    let [r, g, b] = color_blend(rgb(c), rgb(t)).map(|v| byte(v) as u32);
    r << 16 | g << 8 | b
}

/// A Gaussian blur of standard deviation `sigma` texels, its edges held (CSS blurs a backdrop
/// with its edge pixels repeated).
fn gaussian_blur_rgb(src: &[[f64; 3]], w: usize, h: usize, sigma: f64) -> Vec<[f64; 3]> {
    if sigma <= 0. {
        return src.to_vec();
    }
    let radius = (sigma * 3.).ceil() as i64;
    let kernel: Vec<f64> = (-radius..=radius)
        .map(|i| (-(i * i) as f64 / (2. * sigma * sigma)).exp())
        .collect();
    let sum: f64 = kernel.iter().sum();
    let pass = |src: &[[f64; 3]], horizontal: bool| -> Vec<[f64; 3]> {
        let mut out = vec![[0.; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.; 3];
                for (k, wgt) in kernel.iter().enumerate() {
                    let d = k as i64 - radius;
                    let (sx, sy) = if horizontal {
                        ((x as i64 + d).clamp(0, w as i64 - 1) as usize, y)
                    } else {
                        (x, (y as i64 + d).clamp(0, h as i64 - 1) as usize)
                    };
                    let c = src[sy * w + sx];
                    for i in 0..3 {
                        acc[i] += c[i] * wgt;
                    }
                }
                out[y * w + x] = acc.map(|v| v / sum);
            }
        }
        out
    };
    pass(&pass(src, true), false)
}

/// A Gaussian blur of standard deviation `sigma` texels, as three box blurs (their widths add
/// up to the Gaussian's variance; the shape is within a few percent of it), its edges held as
/// CSS holds a backdrop's. A pass costs the same few operations a texel whatever `sigma` is:
/// the Gaussian kernel it replaces cost `6 * sigma` taps a texel and pass.
fn box_blur_rgb(src: &[[f64; 3]], w: usize, h: usize, sigma: f64) -> Vec<[f64; 3]> {
    if sigma <= 0. {
        return src.to_vec();
    }
    let mut a = src.to_vec();
    let mut b = vec![[0.; 3]; w * h];
    for r in box_radii(sigma) {
        box_pass(&a, &mut b, w, h, r, true);
        box_pass(&b, &mut a, w, h, r, false);
    }
    a
}

/// The radii of three boxes (a box of radius `r` is `2r + 1` wide) whose variances add up to
/// `sigma`'s: Kutskir's "boxes for gauss".
fn box_radii(sigma: f64) -> [usize; 3] {
    let n = 3.;
    let ideal = (12. * sigma * sigma / n + 1.).sqrt();
    let mut lower = ideal.floor() as i64;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let l = lower as f64;
    // How many of the three take the lower width.
    let m = ((12. * sigma * sigma - n * l * l - 4. * n * l - 3. * n) / (-4. * l - 4.)).round();
    std::array::from_fn(|i| {
        let width = if (i as f64) < m { lower } else { upper };
        ((width - 1) / 2) as usize
    })
}

/// One box blur of radius `r` along the rows (`horizontal`) or the columns, edges held.
fn box_pass(
    src: &[[f64; 3]],
    out: &mut [[f64; 3]],
    w: usize,
    h: usize,
    r: usize,
    horizontal: bool,
) {
    let (lines, len, stride, step) = if horizontal {
        (h, w, w, 1)
    } else {
        (w, h, 1, w)
    };
    let r = r as i64;
    let scale = 1. / (2 * r + 1) as f64;
    for line in 0..lines {
        let base = line * stride;
        let at = |i: i64| src[base + i.clamp(0, len as i64 - 1) as usize * step];
        let mut sum = [0.; 3];
        for k in -r..=r {
            let c = at(k);
            for ch in 0..3 {
                sum[ch] += c[ch];
            }
        }
        for i in 0..len as i64 {
            out[base + i as usize * step] = sum.map(|v| v * scale);
            let (add, sub) = (at(i + 1 + r), at(i - r));
            for ch in 0..3 {
                sum[ch] += add[ch] - sub[ch];
            }
        }
    }
}

/// CSS `saturate(s)` (Filter Effects' matrix).
fn saturate([r, g, b]: [f64; 3], s: f64) -> [f64; 3] {
    [
        (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The website's own code (horizon-scene.tsx's `rng`, `buildScene`, `renderPixels`, run in
    /// Node at 1280 × 772) gave these: the first draws of seed 7, the scene's measures, each cloud's
    /// row, size and mask sum, and an FNV-1a hash of its whole pixel buffer at 0 s and 5.3 s.
    #[test]
    fn the_scene_matches_the_website_pixel_for_pixel() {
        let mut r = Rng(7);
        let draws: Vec<f64> = (0..3).map(|_| r.next()).collect();
        assert_eq!(
            draws,
            [0.011704753153026104, 0.06195825757458806, 0.97690763277933]
        );
        let m = Model::new(1280., 772.);
        assert_eq!(
            (m.px, m.w, m.h, m.horizon, m.sun),
            (4., 320, 193, 161, (230, 147, 25))
        );
        assert_eq!(m.stars.len(), 159);
        assert_eq!(
            (m.stars[0].x, m.stars[0].y),
            (14.982084035873413, 5.233893274599216)
        );
        let clouds: Vec<_> = m
            .clouds
            .iter()
            .map(|c| (c.y, c.w, c.h, c.mask.iter().map(|&v| v as u32).sum::<u32>()))
            .collect();
        assert_eq!(
            clouds,
            [
                (134, 60, 15, 437),
                (126, 39, 9, 250),
                (124, 32, 7, 202),
                (133, 42, 3, 245),
                (144, 48, 6, 353),
                (138, 54, 4, 270),
                (151, 61, 4, 308),
                (139, 36, 6, 225)
            ]
        );
        assert_eq!(fnv(&composite(&m, 0.)), 0xa8f0b1c50b378d7a);
        assert_eq!(fnv(&composite(&m, 5.3)), 0x6c05b4e8bdbbd1fc);
    }

    /// The pixel layer as the website's buffer holds it (`-1` empty), built from what this module
    /// draws: the runs, the ridges' images, and the fireflies mixed in as `renderPixels` does.
    fn composite(m: &Model, time: f64) -> Vec<i64> {
        let (w, h) = (m.w as usize, m.h as usize);
        let mut buf = vec![-1i64; w * h];
        for (x, y, len, c) in m.runs(time, (0., 0.)) {
            for dx in 0..len {
                buf[y as usize * w + (x + dx) as usize] = c as i64;
            }
        }
        for n in 0..m.ridges.len() {
            let (texels, cols, rows, top) = m.ridge_texels(n, 0);
            for row in 0..rows {
                for col in MARGIN..MARGIN + m.w {
                    let [r, g, b, a] = texels[(row * cols + col) as usize];
                    let y = top + row;
                    if a > 0 && y >= 0 && y < m.h {
                        buf[y as usize * w + (col - MARGIN) as usize] =
                            ((r as i64) << 16) | ((g as i64) << 8) | b as i64;
                    }
                }
            }
        }
        for f in &m.flies {
            let a = (time * f.blink + f.phase).sin().max(0.).powi(3);
            if a < 0.05 {
                continue;
            }
            let x = round(f.x + (time * 0.35 + f.phase).sin() * 5.) as i32;
            let y = round(f.y + (time * 0.5 + f.phase * 1.7).sin() * 2.5) as i32;
            if x < 1 || x >= m.w - 1 || y < 1 || y >= m.h - 1 {
                continue;
            }
            let i = y as usize * w + x as usize;
            if buf[i] < 0 {
                continue;
            }
            buf[i] = mix(buf[i] as u32, FIREFLY, a) as i64;
            for j in [i - 1, i + 1, i - w, i + w] {
                if buf[j] >= 0 {
                    buf[j] = mix(buf[j] as u32, FIREFLY, a * 0.25) as i64;
                }
            }
        }
        buf
    }

    fn fnv(values: &[i64]) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for &v in values {
            let mut x = (v + 1) as u32;
            for _ in 0..4 {
                h ^= (x & 0xff) as u64;
                h = h.wrapping_mul(0x100000001b3);
                x >>= 8;
            }
        }
        h
    }

    #[test]
    fn the_accent_tint_keeps_luminance_and_takes_the_hue_like_css() {
        // Compositing and Blending's SetLum: grey at 0.5 under pure red is (1, 2/7, 2/7).
        let c = color_blend([0.5; 3], [1., 0., 0.]);
        assert!((c[0] - 1.).abs() < 1e-9 && (c[1] - 2. / 7.).abs() < 1e-9 && c[1] == c[2]);
        // Luminance is kept, darks stay dark and a grey tint makes the scene grey.
        let lum = |c: [f64; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        let night = rgb(SKY[1]);
        let teal = rgb(horizon_theme::glass::mix_oklab(0x0f766e, 0x767676, 0.58));
        assert!((lum(color_blend(night, teal)) - lum(night)).abs() < 1e-9);
        let grey = color_blend(rgb(SUN[0]), [0.4; 3]);
        assert!(grey[0] == grey[1] && grey[1] == grey[2]);
        // No tint for the violet: the scene is the website's.
        assert_eq!(tinted_u32(HALO, None), HALO);
    }

    #[test]
    fn mix_cuts_channels_like_javascript() {
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x7f7f7f);
        assert_eq!(mix(0x102030, 0x102030, 0.3), 0x102030);
    }

    #[test]
    fn the_land_sits_at_the_bottom_with_the_sun_right_of_centre() {
        let m = Model::new(1280., 772.);
        assert_eq!(m.px, 4.);
        assert!(m.sun.0 > m.w / 2);
        assert!(m.horizon > m.h / 2 && m.horizon < m.h);
        // Every column of the nearest ridge reaches the bottom.
        let (texels, cols, rows, _) = m.ridge_texels(2, 0);
        assert!((0..cols).all(|c| texels[((rows - 1) * cols + c) as usize][3] == 255));
    }

    /// Why the backdrop can be tinted after its blur: with no gamut clipping, `color` blend is
    /// linear in the backdrop, so blur (an average) and tint commute.
    #[test]
    fn tinting_commutes_with_blurring_when_nothing_clips() {
        let (a, b, t) = ([0.4, 0.3, 0.5], [0.5, 0.4, 0.3], [0.2, 0.5, 0.3]);
        let mean = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.);
        let tint_then_blur = {
            let (x, y) = (color_blend(a, t), color_blend(b, t));
            [0, 1, 2].map(|i| (x[i] + y[i]) / 2.)
        };
        let blur_then_tint = color_blend(mean, t);
        for i in 0..3 {
            assert!((tint_then_blur[i] - blur_then_tint[i]).abs() < 1e-9);
        }
    }

    /// #12062: with the blur at 0 px, a plate shows the scene's texels as squares, not filtered
    /// into each other; with a blur, it still reads between texel centres.
    #[test]
    fn no_blur_reads_texels_as_squares() {
        let backdrop = |sharp| Backdrop {
            w: 2,
            h: 1,
            px: 4.,
            glass: vec![[0.; 3], [1.; 3]],
            float: vec![[0.; 3], [1.; 3]],
            tint: None,
            sharp,
        };
        let (black, white) = ([0f32; 3], [1f32; 3]);
        // Just left of the edge between the two texels.
        assert_eq!(backdrop(true).at(false, 3.9, 2.), black);
        assert_eq!(backdrop(true).at(false, 4.1, 2.), white);
        let soft = backdrop(false).at(false, 3.9, 2.);
        assert!(soft[0] > 0.3 && soft[0] < 0.7, "{soft:?}");
        // Model::new with blur 0 makes a sharp backdrop.
        assert!(Backdrop::new(&Model::new(320., 200.), 0., false).sharp);
        assert!(!Backdrop::new(&Model::new(320., 200.), 24., false).sharp);
    }
}

#[cfg(test)]
mod fenrir_preview {
    use super::*;

    /// `FENRIR_PREVIEW=out.png cargo test -p horizon-launcher-scenery fenrir_preview -- --ignored`:
    /// the still sky, its glow and the constellation, to look at.
    #[test]
    #[ignore]
    fn preview() {
        let Ok(out) = std::env::var("FENRIR_PREVIEW") else {
            return;
        };
        let (w, h) = (1280usize, 800usize);
        let m = Model::new(w as f64, h as f64);
        let mut img = image::RgbImage::new(w as u32, h as u32);
        for y in 0..h {
            for x in 0..w {
                let (xf, yf) = (x as f64 + 0.5, y as f64 + 0.5);
                let c = over(m.sky_rgb(xf, yf), m.halo(xf, yf, 0.5));
                img.put_pixel(x as u32, y as u32, image::Rgb(c.map(|v| byte(v))));
            }
        }
        let mut dot = |x: f64, y: f64, r: f64, c: [u8; 3]| {
            for dy in -(r.ceil() as i32)..=r.ceil() as i32 {
                for dx in -(r.ceil() as i32)..=r.ceil() as i32 {
                    let (px_, py) = (x as i32 + dx, y as i32 + dy);
                    if (dx * dx + dy * dy) as f64 <= r * r
                        && px_ >= 0
                        && py >= 0
                        && (px_ as usize) < w
                        && (py as usize) < h
                    {
                        img.put_pixel(px_ as u32, py as u32, image::Rgb(c));
                    }
                }
            }
        };
        for s in &m.stars {
            let v = (s.b * 255.) as u8;
            dot(s.x, s.y, s.size / 2., [v, v, v]);
        }
        let (wx, wy, ww) = m.wolf;
        let at = |i: usize| (wx + WOLF[i].0 * ww, wy + WOLF[i].1 * ww * WOLF_ASPECT);
        for &(a, b) in &WOLF_LINES {
            let ((ax, ay), (bx, by)) = (at(a), at(b));
            for k in 0..60 {
                let f = k as f64 / 60.;
                dot(ax + (bx - ax) * f, ay + (by - ay) * f, 0.7, [90, 150, 190]);
            }
        }
        for i in 0..WOLF.len() {
            let (x, y) = at(i);
            dot(x, y, 2.5, [200, 235, 255]);
        }
        img.save(out).unwrap();
    }
}
