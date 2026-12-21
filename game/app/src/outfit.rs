//! The colours of Mario's and Luigi's outfits (the options `mario_color` and `luigi_color`).
//!
//! The red of Mario's shirt and cap and the green of Luigi's are in the textures of their models, so the colour is changed where
//! the renderer takes a texture from the game: a texture whose bytes are those of a texture of the outfit (they are known by
//! the key the HD texture pack uses, worked out at the start from the game's own files) is repainted with the hue of its
//! red (Mario) or green (Luigi) pixels turned to the colour chosen. The blue overalls, the skin, the white gloves and the face are
//! not touched: only pixels of the outfit's own hue that are strongly coloured change.

use sb4_hw::gx::texture::Replacements;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Mario,
    Luigi,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Color {
    /// A hue in degrees, with the saturation and the value of the original scaled.
    Hue { hue: f32, saturation: f32, value: f32 },
    Black,
    White,
}

fn color_named(name: &str) -> Option<Color> {
    Some(match name {
        "red" => Color::Hue { hue: 0.0, saturation: 1.0, value: 1.0 },
        "orange" => Color::Hue { hue: 24.0, saturation: 1.0, value: 1.0 },
        "yellow" => Color::Hue { hue: 52.0, saturation: 0.95, value: 1.1 },
        "green" => Color::Hue { hue: 125.0, saturation: 1.0, value: 0.9 },
        "blue" => Color::Hue { hue: 218.0, saturation: 1.0, value: 1.05 },
        "purple" => Color::Hue { hue: 275.0, saturation: 0.9, value: 1.0 },
        "pink" => Color::Hue { hue: 322.0, saturation: 0.6, value: 1.15 },
        "black" => Color::Black,
        "white" => Color::White,
        _ => return None,
    })
}

/// The colour each of the two wears (`None`: their own).
static CHOSEN: Mutex<[Option<Color>; 2]> = Mutex::new([None, None]);
static OUTFITS: OnceLock<Arc<Outfits>> = OnceLock::new();

/// Puts the colours of the outfits into effect (the names of the options; anything else, `default` included, is their own colour).
pub fn set_colors(mario: &str, luigi: &str) {
    let now = [color_named(mario), color_named(luigi)];
    let mut chosen = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
    if *chosen != now {
        *chosen = now;
        if let Some(outfits) = OUTFITS.get() {
            outfits.generation.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// With the keys of the worlds: the speech bubble the game keeps for the score attack (`MyStateScoreAttackMark`, a picture of the
/// layout of the state icons) is painted as a padlock, which the zoomed-out world map shows on the worlds that are shut.
static PADLOCK: AtomicBool = AtomicBool::new(false);

/// Turns the padlock on (the worlds are opened by their keys) or off.
pub fn set_padlock(on: bool) {
    if PADLOCK.swap(on, Ordering::AcqRel) != on {
        if let Some(outfits) = OUTFITS.get() {
            outfits.generation.fetch_add(1, Ordering::AcqRel);
        }
    }
}

/// How much of the pixel at (`u`, `v`), 0 to 1 across the picture, the padlock covers: `Some(brightness)` where it is painted.
fn padlock_at(u: f32, v: f32) -> Option<f32> {
    let in_circle = |cx: f32, cy: f32, r: f32| (u - cx).powi(2) + (v - cy).powi(2) <= r * r;
    let in_triangle = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        let side = |p: (f32, f32), q: (f32, f32)| (q.0 - p.0) * (v - p.1) - (q.1 - p.1) * (u - p.0);
        let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    // the bubble: a black rim, then white
    let rim = in_circle(0.5, 0.46, 0.47) || in_triangle((0.55, 0.80), (0.92, 0.99), (0.44, 0.92));
    if !rim {
        return None;
    }
    let inside = in_circle(0.5, 0.46, 0.40) || in_triangle((0.58, 0.82), (0.83, 0.95), (0.50, 0.88));
    if !inside {
        return Some(0.0);
    }
    // the padlock, black: its body, its shackle and the keyhole (white)
    let body = (0.31..=0.69).contains(&u) && (0.47..=0.74).contains(&v);
    let ring = (0.5 - u).powi(2) + (0.47 - v).powi(2);
    let shackle = v <= 0.47 && ring <= 0.17f32.powi(2) && ring >= 0.095f32.powi(2) || (0.47..=0.50).contains(&v) && ((u - 0.5).abs() >= 0.095 && (u - 0.5).abs() <= 0.17);
    if body {
        let hole = in_circle(0.5, 0.57, 0.045) || ((u - 0.5).abs() <= 0.022 && (0.57..=0.67).contains(&v));
        return Some(if hole { 1.0 } else { 0.0 });
    }
    if shackle {
        return Some(0.0);
    }
    Some(1.0)
}

/// Paints the padlock into one level (`w` by `h`, RGBA): brightness and opacity, as the layout's picture is stored.
fn paint_padlock(w: u32, h: u32, pixels: &mut [u8]) {
    const N: u32 = 4;
    for y in 0..h {
        for x in 0..w {
            let (mut alpha, mut bright) = (0.0f32, 0.0f32);
            for sy in 0..N {
                for sx in 0..N {
                    let u = (x as f32 + (sx as f32 + 0.5) / N as f32) / w as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / N as f32) / h as f32;
                    if let Some(b) = padlock_at(u, v) {
                        alpha += 1.0;
                        bright += b;
                    }
                }
            }
            let at = ((y * w + x) * 4) as usize;
            let Some(out) = pixels.get_mut(at..at + 4) else { return };
            let covered = alpha.max(1.0);
            let gray = (bright / covered * 255.0).round() as u8;
            out.copy_from_slice(&[gray, gray, gray, (alpha / (N * N) as f32 * 255.0).round() as u8]);
        }
    }
}

/// The files of the game that hold the textures of the outfits, and who wears them.
const ARCHIVES: &[(&str, Who)] = &[
    ("Mario", Who::Mario),
    ("MarioCap", Who::Mario),
    ("HopperMario", Who::Mario),
    ("FileSelectDataMario", Who::Mario),
    ("Luigi", Who::Luigi),
    ("LuigiCap", Who::Luigi),
    ("HopperLuigi", Who::Luigi),
    ("LuigiNPC", Who::Luigi),
    ("LuigiNPCLow", Who::Luigi),
    ("LuigiNPCMiddle", Who::Luigi),
    ("FileSelectDataLuigi", Who::Luigi),
];

/// Whether a texture of those files is the outfit (not the face, the eyes, the hands, the hair).
fn is_outfit(name: &str) -> bool {
    name.contains("Body") || name.contains("Cap") || (name.starts_with("FileSelectData") && !name.contains("Eye"))
}

/// The textures that stand in for the game's, and the ones of the button prompts that were already.
pub struct Outfits {
    inner: Arc<dyn Replacements>,
    keys: RwLock<HashMap<u64, Who>>,
    /// The key of the picture painted as the padlock.
    lock: RwLock<Option<u64>>,
    generation: AtomicU64,
}

/// Puts the outfits' repainting in front of `inner` (the repainting of the button prompts): their keys are worked out on a thread of
/// its own from the game's files in `files`.
pub fn install(inner: Arc<dyn Replacements>, files: PathBuf) -> Arc<dyn Replacements> {
    let outfits = Arc::new(Outfits { inner, keys: RwLock::new(HashMap::new()), lock: RwLock::new(None), generation: AtomicU64::new(1) });
    let _ = OUTFITS.set(outfits.clone());
    let on_thread = outfits.clone();
    let spawned = std::thread::Builder::new().name("outfits".into()).spawn(move || {
        let game = sb4_look::gamefiles::GameDir::locate(&files);
        let Some(game) = game else { return };
        let mut keys = HashMap::new();
        for (archive, who) in ARCHIVES {
            let Ok(bytes) = std::fs::read(game.files.join("ObjectData").join(format!("{archive}.arc"))) else { continue };
            for texture in sb4_assets::textures::textures_in(archive, bytes) {
                if !is_outfit(&texture.name) {
                    continue;
                }
                let palette = texture.palette.as_ref().map(|p| (p.format, p.entries.as_slice()));
                keys.insert(sb4_hd::texture_key(texture.format, texture.width, texture.height, texture.base_level(), palette), *who);
            }
        }
        let lock = sb4_look::assets::open_archive(&game, "LayoutData/MapGalaxyState.arc").and_then(|a| {
            let file = a.find_suffix("MyStateScoreAttackMark.tpl")?;
            sb4_formats::tpl::key(a.bytes(file))
        });
        *on_thread.lock.write().unwrap_or_else(|e| e.into_inner()) = lock;
        eprintln!("[outfit] {} textures of the outfits of Mario and Luigi, padlock picture {lock:?}", keys.len());
        *on_thread.keys.write().unwrap_or_else(|e| e.into_inner()) = keys;
        on_thread.generation.fetch_add(1, Ordering::AcqRel);
    });
    if spawned.is_err() {
        eprintln!("[outfit] could not start the thread that reads the outfits");
    }
    outfits
}

impl Outfits {
    fn is_padlock(&self, key: u64) -> bool {
        PADLOCK.load(Ordering::Acquire) && *self.lock.read().unwrap_or_else(|e| e.into_inner()) == Some(key)
    }

    /// Who wears the texture and the colour they were given, if it is one that is repainted now.
    fn painting(&self, key: u64) -> Option<(Who, Color)> {
        let who = *self.keys.read().unwrap_or_else(|e| e.into_inner()).get(&key)?;
        let color = CHOSEN.lock().unwrap_or_else(|e| e.into_inner())[who as usize]?;
        Some((who, color))
    }
}

impl Replacements for Outfits {
    fn generation(&self) -> u64 {
        self.inner.generation().wrapping_mul(0x9E37_79B9).wrapping_add(self.generation.load(Ordering::Acquire))
    }

    fn replaces(&self, key: u64) -> bool {
        self.inner.replaces(key) || self.painting(key).is_some() || self.is_padlock(key)
    }

    fn repaint(&self, key: u64, width: u32, height: u32, levels: u32, rgba: &mut [u8]) {
        if self.is_padlock(key) {
            let mut offset = 0usize;
            for level in 0..levels.max(1) {
                let (w, h) = ((width >> level).max(1), (height >> level).max(1));
                let size = (w * h * 4) as usize;
                let Some(pixels) = rgba.get_mut(offset..offset + size) else { return };
                paint_padlock(w, h, pixels);
                offset += size;
            }
            return;
        }
        match self.painting(key) {
            Some((who, color)) => recolor(who, color, rgba),
            None => self.inner.repaint(key, width, height, levels, rgba),
        }
    }
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Repaints the pixels of the outfit's hue (red for Mario, green for Luigi) that are strongly coloured: skin (orange and pale) and
/// everything else keep their colour.
fn recolor(who: Who, color: Color, rgba: &mut [u8]) {
    let centre = match who {
        Who::Mario => 0.0f32,
        Who::Luigi => 125.0,
    };
    for px in rgba.chunks_exact_mut(4) {
        let (h, s, v) = rgb_to_hsv(px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0);
        let mut distance = (h - centre).abs();
        if distance > 180.0 {
            distance = 360.0 - distance;
        }
        let weight = (1.0 - smoothstep(12.0, 26.0, distance)) * smoothstep(0.45, 0.70, s) * smoothstep(0.04, 0.12, v);
        if weight <= 0.0 {
            continue;
        }
        let (nh, ns, nv) = match color {
            Color::Hue { hue, saturation, value } => (hue, (s * saturation).min(1.0), (v * value).min(1.0)),
            Color::Black => (h, s * 0.08, v * 0.3),
            Color::White => (h, s * 0.06, 0.55 + 0.45 * v),
        };
        let (r, g, b) = hsv_to_rgb(nh, ns, nv);
        for (channel, new) in px.iter_mut().zip([r, g, b]) {
            *channel = (*channel as f32 * (1.0 - weight) + new * 255.0 * weight).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(who: Who, color: &str, rgb: [u8; 3]) -> [u8; 3] {
        let mut px = [rgb[0], rgb[1], rgb[2], 255];
        recolor(who, color_named(color).unwrap(), &mut px);
        assert_eq!(px[3], 255);
        [px[0], px[1], px[2]]
    }

    #[test]
    fn red_of_the_shirt_becomes_the_colour() {
        let blue = pixel(Who::Mario, "blue", [200, 20, 20]);
        assert!(blue[2] > blue[0] && blue[2] > blue[1], "{blue:?}");
        let green = pixel(Who::Mario, "green", [200, 20, 20]);
        assert!(green[1] > green[0] && green[1] > green[2], "{green:?}");
    }

    #[test]
    fn skin_overalls_and_white_stay() {
        assert_eq!(pixel(Who::Mario, "blue", [250, 190, 150]), [250, 190, 150]);
        assert_eq!(pixel(Who::Mario, "green", [20, 40, 160]), [20, 40, 160]);
        assert_eq!(pixel(Who::Mario, "black", [240, 240, 240]), [240, 240, 240]);
    }

    #[test]
    fn luigis_green_is_what_changes_for_luigi() {
        let red = pixel(Who::Luigi, "red", [20, 150, 30]);
        assert!(red[0] > red[1] && red[0] > red[2], "{red:?}");
        assert_eq!(pixel(Who::Luigi, "red", [200, 20, 20]), [200, 20, 20]);
    }

    #[test]
    fn black_and_white_lose_their_colour() {
        let black = pixel(Who::Mario, "black", [200, 20, 20]);
        assert!(black.iter().all(|c| *c < 80), "{black:?}");
        let white = pixel(Who::Mario, "white", [200, 20, 20]);
        assert!(white.iter().all(|c| *c > 200), "{white:?}");
    }

    #[test]
    fn padlock_is_drawn() {
        let mut pixels = vec![0u8; 32 * 32 * 4];
        paint_padlock(32, 32, &mut pixels);
        let at = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!(at(0, 0)[3], 0, "outside the bubble");
        assert_eq!(at(12, 22)[0..2], [0, 0], "the body is dark");
        assert!(at(12, 22)[3] == 255);
        assert_eq!(at(16, 18)[0], 255, "the keyhole is light");
        assert_eq!(at(7, 6)[0], 255, "the bubble is white");
    }

    #[test]
    fn names_of_the_options() {
        assert!(color_named("default").is_none() && color_named("").is_none());
        assert!(color_named("pink").is_some());
    }
}
