//! The Comet Medal, with the Archipelago logo in place of the game's star: the picture of the
//! stage's own medal indicator (the ring under the counters, which shows the medal once it is
//! touched), and (`medal_model`) the medal in the stages.
//!
//! The picture is `timg/MyIconCometMedal.tpl` (40x40, RGB5A3) in `LayoutData/CometMedalCounter.arc`.
//! Nothing of the game is shipped: the archive is read from the player's own files, the picture's
//! pixels are replaced, and the result is written beside the settings as a one-file mod, which the
//! disc's file table then gets in place of the original (the disc's files are never changed). If
//! anything is not as expected (another version of the game, a file missing), the game's picture
//! is kept and the log says why.

use std::path::{Path, PathBuf};

/// The logo, 22x22 in RGBA, one byte each (made from `crates/look/assets/archipelago-logo.png`).
const LOGO: &[u8; LOGO_SIZE * LOGO_SIZE * 4] = include_bytes!("medal_icon.bin");
const LOGO_SIZE: usize = 22;
/// The picture's pixels: 40x40 in RGB5A3's tiles of 4x4, two bytes each.
const PIXELS: usize = 40 * 40 * 2;

const ARCHIVE: &str = "LayoutData/CometMedalCounter.arc";
const PICTURE_FILE: &str = "MyIconCometMedal.tpl";

/// The mod's folder, made (again) from the game's files in `disc`, under `work`; `None` with
/// the reason in the log when it cannot be.
pub fn prepare(disc: &Path, work: &Path) -> Option<PathBuf> {
    match build(disc, work) {
        Ok(dir) => Some(dir),
        Err(why) => {
            eprintln!("[medal icon] the game's picture is kept: {why}");
            None
        }
    }
}

fn build(disc: &Path, work: &Path) -> Result<PathBuf, String> {
    let dir = work.join("medal-icon");
    let _ = std::fs::remove_dir_all(&dir);
    let files = dir.join("AP");
    std::fs::create_dir_all(&files).map_err(|e| format!("{}: {e}", files.display()))?;
    std::fs::create_dir_all(dir.join("riivolution")).map_err(|e| e.to_string())?;
    let mut lines = String::new();
    // The picture of the stage's own indicator (the ring that fills when the medal is touched): the
    // medal with the logo, put on its pane by the game's own call (`archipelago.rs`); the layout's
    // archive is left as it is, the counters keep the game's picture.
    match picture_from(disc) {
        Ok(pixels) => {
            let _ = PICTURE.set(pixels);
        }
        Err(why) => eprintln!("[medal icon] the game's picture is kept: {why}"),
    }
    // The medal in the stages.
    match patched(disc, crate::medal_model::ARCHIVE, crate::medal_model::patch) {
        Ok(bytes) => {
            std::fs::write(files.join("TicoCoin.arc"), &bytes).map_err(|e| e.to_string())?;
            // The game's own medal, packed the same way (so of the same size): put in the mod's place when the seed leaves the medals vanilla.
            if let Ok(original) = patched(disc, crate::medal_model::ARCHIVE, |_| Ok(())) {
                if original.len() == bytes.len() && std::fs::write(dir.join("TicoCoin.original.arc"), &original).is_ok() {
                    let _ = MODEL_FILES.set((files.join("TicoCoin.arc"), dir.join("TicoCoin.original.arc"), bytes));
                }
            }
            lines.push_str(&format!("    <file external=\"TicoCoin.arc\" disc=\"/{}\" />\n", crate::medal_model::ARCHIVE));
        }
        Err(why) => eprintln!("[medal model] the game's medal is kept: {why}"),
    }
    if lines.is_empty() {
        return Err("nothing to replace".into());
    }
    let xml = format!(
        "<wiidisc version=\"1\" root=\"/AP\">\n  <options><section name=\"Archipelago\"><option name=\"Medal\"><choice name=\"On\"><patch id=\"medal\" /></choice></option></section></options>\n  <patch id=\"medal\">\n{lines}  </patch>\n</wiidisc>\n"
    );
    std::fs::write(dir.join("riivolution/archipelago-medal.xml"), xml).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// The mod's medal model, the game's own (in a file next to it) and the mod's bytes.
static MODEL_FILES: std::sync::OnceLock<(PathBuf, PathBuf, Vec<u8>)> = std::sync::OnceLock::new();

/// The medal of the stages: with the Archipelago logo (`custom`) or the game's own. The mod's file is written again with the one wanted,
/// which is of the same size; the stages that load afterwards have it. Does nothing when the mod's medal was not made.
pub fn set_model(custom: bool) {
    let Some((target, original, bytes)) = MODEL_FILES.get() else { return };
    let result = if custom { std::fs::write(target, bytes) } else { std::fs::copy(original, target).map(|_| ()) };
    if let Err(e) = result {
        eprintln!("[medal model] the medal of the stages could not be changed: {e}");
    }
}

/// The medal's picture with the logo, 40x40 RGB5A3 (3200 bytes), once made.
static PICTURE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// The medal's picture with the logo in it, if it could be made.
pub fn picture() -> Option<&'static [u8]> {
    PICTURE.get().map(Vec::as_slice)
}

fn picture_from(disc: &Path) -> Result<Vec<u8>, String> {
    let source = disc.join("files").join(ARCHIVE);
    let packed = std::fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let rarc = if packed.starts_with(b"Yaz0") { yaz0_decode(&packed)? } else { packed };
    let at = find_file(&rarc, PICTURE_FILE, Some(64 + PIXELS))?;
    check_picture(&rarc[at..at + 64 + PIXELS])?;
    Ok(with_logo(&rarc[at + 64..at + 64 + PIXELS]))
}

/// The game's archive `rel` (under `files`), unpacked, changed by `edit` (in place, its size is
/// kept) and packed again (stored, not compressed: larger, and read as any other).
fn patched(disc: &Path, rel: &str, edit: impl FnOnce(&mut Vec<u8>) -> Result<(), String>) -> Result<Vec<u8>, String> {
    let source = disc.join("files").join(rel);
    let packed = std::fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut rarc = if packed.starts_with(b"Yaz0") { yaz0_decode(&packed)? } else { packed };
    edit(&mut rarc)?;
    Ok(yaz0_stored(&rarc))
}

fn check_picture(tpl: &[u8]) -> Result<(), String> {
    let image = u32::from_be_bytes(tpl.get(0x0c..0x10).ok_or("short picture")?.try_into().unwrap()) as usize;
    let head = tpl.get(image..image + 12).ok_or("short picture")?;
    let (height, width, format) = (u16::from_be_bytes([head[0], head[1]]), u16::from_be_bytes([head[2], head[3]]), u32::from_be_bytes(head[4..8].try_into().unwrap()));
    let pixels = u32::from_be_bytes(head[8..12].try_into().unwrap()) as usize;
    if (height, width, format, pixels) != (40, 40, 5, 64) {
        return Err(format!("the picture is {width}x{height}, format {format}: not the one expected"));
    }
    Ok(())
}

/// The game's medal (its rim and white face) with the star taken out of the middle and the logo
/// put there: the picture's pixels in, the new ones out.
fn with_logo(tiles: &[u8]) -> Vec<u8> {
    let mut image = [[[0u8; 4]; 40]; 40];
    for (i, px) in tiles.chunks_exact(2).enumerate() {
        let (tile, within) = (i / 16, i % 16);
        let (x, y) = ((tile % 10) * 4 + within % 4, (tile / 10) * 4 + within / 4);
        let v = u16::from_be_bytes([px[0], px[1]]);
        image[y][x] = if v & 0x8000 != 0 {
            let c = |shift: u32| (((v >> shift) & 31) * 255 / 31) as u8;
            [c(10), c(5), c(0), 255]
        } else {
            let c = |shift: u32| (((v >> shift) & 15) * 17) as u8;
            [c(8), c(4), c(0), (((v >> 12) & 7) * 255 / 7) as u8]
        };
    }
    // The star's place: the face's white at the top to its grey at the bottom.
    let (cx, cy, radius) = (19.5f32, 20.5f32, 12.0f32);
    for (y, row) in image.iter_mut().enumerate() {
        for (x, px) in row.iter_mut().enumerate() {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d <= radius + 0.5 {
                let t = ((y as f32 - 10.0) / 21.0).clamp(0.0, 1.0);
                let face = [255.0 - 57.0 * t, 255.0 - 48.0 * t, 255.0 - 41.0 * t];
                // The face's edge blends in over the last half pixel.
                let keep = (radius + 0.5 - d).clamp(0.0, 1.0);
                for k in 0..3 {
                    px[k] = (f32::from(px[k]) * (1.0 - keep) + face[k] * keep).round() as u8;
                }
                px[3] = 255;
            }
        }
    }
    // The logo over it, in the middle.
    let origin = (20 - LOGO_SIZE / 2, 20 - LOGO_SIZE / 2);
    for ly in 0..LOGO_SIZE {
        for lx in 0..LOGO_SIZE {
            let at = (ly * LOGO_SIZE + lx) * 4;
            let alpha = f32::from(LOGO[at + 3]) / 255.0;
            let px = &mut image[origin.1 + ly][origin.0 + lx];
            for k in 0..3 {
                px[k] = (f32::from(LOGO[at + k]) * alpha + f32::from(px[k]) * (1.0 - alpha)).round() as u8;
            }
        }
    }
    let mut out = vec![0u8; PIXELS];
    for (i, px) in out.chunks_exact_mut(2).enumerate() {
        let (tile, within) = (i / 16, i % 16);
        let p = image[(tile / 10) * 4 + within / 4][(tile % 10) * 4 + within % 4];
        let v: u16 = if p[3] >= 241 {
            0x8000 | (u16::from(p[0]) * 31 + 127) / 255 << 10 | (u16::from(p[1]) * 31 + 127) / 255 << 5 | (u16::from(p[2]) * 31 + 127) / 255
        } else {
            ((u16::from(p[3]) * 7 + 127) / 255) << 12 | (u16::from(p[0]) * 15 + 127) / 255 << 8 | (u16::from(p[1]) * 15 + 127) / 255 << 4 | (u16::from(p[2]) * 15 + 127) / 255
        };
        px.copy_from_slice(&v.to_be_bytes());
    }
    out
}

/// Where the file called `name` starts in the (decompressed) RARC archive `r`; with `size`, only
/// if it is that long.
pub(crate) fn find_file(r: &[u8], name: &str, size: Option<usize>) -> Result<usize, String> {
    Ok(find_entry(r, name, size)?.0)
}

/// Where the file called `name` starts in the archive, and how long it is.
pub(crate) fn find_entry(r: &[u8], name: &str, size: Option<usize>) -> Result<(usize, usize), String> {
    let be32 = |at: usize| r.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize).ok_or("archive too short");
    let be16 = |at: usize| r.get(at..at + 2).map(|b| u16::from_be_bytes(b.try_into().unwrap()) as usize).ok_or("archive too short");
    if r.get(..4) != Some(b"RARC") {
        return Err("not an RARC archive".into());
    }
    let data = 0x20 + be32(0x0c)?;
    let (files_at, files, strings) = (0x20 + be32(0x2c)?, be32(0x28)?, 0x20 + be32(0x34)?);
    for i in 0..files {
        let entry = files_at + i * 20;
        let name_at = strings + be16(entry + 6)?;
        let found = r.get(name_at..).and_then(|s| s.split(|&b| b == 0).next()).ok_or("bad name")?;
        if found != name.as_bytes() {
            continue;
        }
        let (offset, length) = (be32(entry + 8)?, be32(entry + 12)?);
        if size.is_some_and(|size| size != length) {
            return Err(format!("{name} is {length} bytes, not {}", size.unwrap_or(0)));
        }
        let start = data + offset;
        if r.get(start..start + length).is_none() {
            return Err(format!("{name} is outside the archive"));
        }
        return Ok((start, length));
    }
    Err(format!("{name} is not in the archive"))
}

fn yaz0_decode(s: &[u8]) -> Result<Vec<u8>, String> {
    let size = u32::from_be_bytes(s.get(4..8).ok_or("short")?.try_into().unwrap()) as usize;
    let mut out = Vec::with_capacity(size);
    let mut p = 16;
    while out.len() < size {
        let code = *s.get(p).ok_or("Yaz0 ends early")?;
        p += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if code & (0x80 >> bit) != 0 {
                out.push(*s.get(p).ok_or("Yaz0 ends early")?);
                p += 1;
            } else {
                let (a, b) = (*s.get(p).ok_or("Yaz0 ends early")?, *s.get(p + 1).ok_or("Yaz0 ends early")?);
                p += 2;
                let dist = ((usize::from(a & 15) << 8) | usize::from(b)) + 1;
                let len = if a >> 4 == 0 {
                    p += 1;
                    usize::from(*s.get(p - 1).ok_or("Yaz0 ends early")?) + 18
                } else {
                    usize::from(a >> 4) + 2
                };
                if dist > out.len() {
                    return Err("Yaz0 looks back past its start".into());
                }
                for _ in 0..len {
                    out.push(out[out.len() - dist]);
                }
            }
        }
    }
    out.truncate(size);
    Ok(out)
}

/// Yaz0 with nothing compressed (every byte a literal): larger, and read by the game as any other.
fn yaz0_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + data.len() + data.len() / 8 + 1);
    out.extend_from_slice(b"Yaz0");
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0; 8]);
    for group in data.chunks(8) {
        out.push(0xff);
        out.extend_from_slice(group);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_yaz0_reads_back() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 251) as u8).collect();
        assert_eq!(yaz0_decode(&yaz0_stored(&data)).unwrap(), data);
    }

    #[test]
    fn the_logo_is_the_size_it_says() {
        assert_eq!(LOGO.len(), 22 * 22 * 4);
    }
}
