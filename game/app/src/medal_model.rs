//! The Comet Medal in the stages (`ObjectData/TicoCoin.arc`, its model `TicoCoin.bdl`) with the
//! Archipelago logo in place of the comet star in relief.
//!
//! Done in place on the player's own copy of the archive, nothing of it is shipped. The star is
//! the model's `TicoCoinTico_v` shape: its vertices are replaced by the logo's six coloured
//! petals (a flat relief on each face, `medal_model.bin`), written over the vertex data only that
//! shape uses, and its display list is written again. The material tints everything yellow
//! through a colour it adds (its first TEV colour register); that colour's red, green and blue are
//! set to nothing, in the material table and in the model's precompiled material lists (`MDL3`),
//! so the petals show their own colours. Anything unexpected stops it before a byte is changed, and
//! the game keeps its medal.

use std::collections::HashSet;

pub const ARCHIVE: &str = "ObjectData/TicoCoin.arc";
const MODEL: &str = "TicoCoin.bdl";
const MATERIAL: &[u8] = b"TicoCoinTico_v";

/// The logo's mesh: counts, vertices (x, y in 1/16384 of the logo's half size), the colour of each,
/// the colours, and the triangles (counter-clockwise).
const MESH: &[u8] = include_bytes!("medal_model.bin");

/// How large the logo is (the star's own half width is 78), and how far from the middle of the
/// medal its faces are (the star's tips are at 28.4).
const HALF_SIZE: f32 = 72.0;
const FACE_Z: f32 = 27.5;

fn be16(b: &[u8], at: usize) -> Result<usize, String> {
    b.get(at..at + 2).map(|v| u16::from_be_bytes([v[0], v[1]]) as usize).ok_or_else(|| "model too short".to_string())
}

fn be32(b: &[u8], at: usize) -> Result<usize, String> {
    b.get(at..at + 4).map(|v| u32::from_be_bytes(v.try_into().unwrap()) as usize).ok_or_else(|| "model too short".to_string())
}

fn put16(b: &mut [u8], at: usize, v: u16) -> Result<(), String> {
    b.get_mut(at..at + 2).ok_or("model too short")?.copy_from_slice(&v.to_be_bytes());
    Ok(())
}

/// A string of a J3D name table (`count, pad, (hash, offset)*, strings`) at `table`.
fn name(b: &[u8], table: usize, index: usize) -> Result<&[u8], String> {
    let offset = be16(b, table + 4 + index * 4 + 2)?;
    b.get(table + offset..).and_then(|s| s.split(|&c| c == 0).next()).ok_or_else(|| "bad name".to_string())
}

/// What `patch` finds in the model: where each chunk is.
struct Chunks {
    mat3: usize,
    vtx1: usize,
    shp1: usize,
    inf1: usize,
    mdl3: Option<(usize, usize)>,
}

fn chunks(m: &[u8]) -> Result<Chunks, String> {
    if m.get(..8) != Some(b"J3D2bdl4") {
        return Err("the model is not a J3D2 bdl4".into());
    }
    let count = be32(m, 12)?;
    let mut at = 0x20;
    let (mut mat3, mut vtx1, mut shp1, mut inf1, mut mdl3) = (None, None, None, None, None);
    for _ in 0..count {
        let magic = m.get(at..at + 4).ok_or("model too short")?;
        let size = be32(m, at + 4)?;
        match magic {
            b"MAT3" => mat3 = Some(at),
            b"VTX1" => vtx1 = Some(at),
            b"SHP1" => shp1 = Some(at),
            b"INF1" => inf1 = Some(at),
            b"MDL3" => mdl3 = Some((at, at + size)),
            _ => {}
        }
        if size < 8 {
            return Err("a chunk of the model has no size".into());
        }
        at += size;
    }
    Ok(Chunks { mat3: mat3.ok_or("no MAT3")?, vtx1: vtx1.ok_or("no VTX1")?, shp1: shp1.ok_or("no SHP1")?, inf1: inf1.ok_or("no INF1")?, mdl3 })
}

/// The shape the star is, by the material of the node above it in the scene graph.
fn star(m: &[u8], c: &Chunks) -> Result<(usize, usize), String> {
    let names = c.mat3 + be32(m, c.mat3 + 0x14)?;
    let mut at = c.inf1 + be32(m, c.inf1 + 0x14)?;
    let mut material = None;
    loop {
        let (kind, index) = (be16(m, at)?, be16(m, at + 2)?);
        at += 4;
        match kind {
            0 => return Err("no star in the model".into()),
            0x11 => material = Some(index),
            0x12 if material.is_some_and(|mat| name(m, names, mat).map_or(false, |n| n == MATERIAL)) => return Ok((index, material.unwrap())),
            _ => {}
        }
    }
}

/// Which entries of each vertex array the shapes use: `[shape][attribute: position, normal, colour, texture]`.
fn used(m: &[u8], c: &Chunks) -> Result<Vec<[HashSet<usize>; 4]>, String> {
    let sh = c.shp1;
    let count = be16(m, sh + 8)?;
    let (init, attribs, lists, draws) = (be32(m, sh + 0x0c)?, be32(m, sh + 0x18)?, be32(m, sh + 0x20)?, be32(m, sh + 0x28)?);
    let mut all = Vec::new();
    for s in 0..count {
        let at = sh + init + s * 0x28;
        let (groups, attrib, first) = (be16(m, at + 2)?, be16(m, at + 4)?, be16(m, at + 8)?);
        let mut layout = Vec::new();
        let mut p = sh + attribs + attrib;
        loop {
            let (kind, how) = (be32(m, p)?, be32(m, p + 4)?);
            p += 8;
            if kind == 0xff {
                break;
            }
            layout.push((kind, how));
        }
        if layout.iter().map(|l| l.0).collect::<Vec<_>>() != [9, 10, 11, 13] || layout.iter().any(|l| l.1 != 3) {
            return Err("a shape of the model has other vertex data than expected".into());
        }
        let mut sets: [HashSet<usize>; 4] = Default::default();
        for g in 0..groups {
            let (size, offset) = (be32(m, sh + draws + (first + g) * 8)?, be32(m, sh + draws + (first + g) * 8 + 4)?);
            let (mut p, end) = (sh + lists + offset, sh + lists + offset + size);
            while p < end && m[p] != 0 {
                let (cmd, n) = (m[p], be16(m, p + 1)?);
                p += 3;
                if ![0x80, 0x90, 0x98, 0xa0].contains(&cmd) {
                    return Err(format!("a drawing command of the model is {cmd:#x}"));
                }
                for _ in 0..n {
                    for set in &mut sets {
                        set.insert(be16(m, p)?);
                        p += 2;
                    }
                }
            }
        }
        all.push(sets);
    }
    Ok(all)
}

pub fn patch(rarc: &mut Vec<u8>) -> Result<(), String> {
    let (start, length) = crate::medal_icon::find_entry(rarc, MODEL, None)?;
    let m = &mut rarc[start..start + length];
    let c = chunks(m)?;
    let (shape, material) = star(m, &c)?;
    let sets = used(m, &c)?;

    // The vertex arrays' formats and places.
    let vtx = c.vtx1;
    let formats = vtx + be32(m, vtx + 8)?;
    let mut format = std::collections::HashMap::new();
    let mut p = formats;
    loop {
        let kind = be32(m, p)?;
        if kind == 0xff {
            break;
        }
        format.insert(kind, (be32(m, p + 4)?, be32(m, p + 8)?, m[p + 12]));
        p += 16;
    }
    let expected = [(9, (1, 3, 6)), (10, (0, 3, 14)), (11, (1, 5, 0)), (13, (1, 3, 13))];
    if expected.iter().any(|(k, f)| format.get(k) != Some(f)) {
        return Err("the model's vertex formats are not the expected ones".into());
    }
    let array = |slot: usize| be32(m, vtx + 0x0c + slot * 4).map(|o| vtx + o);
    let (pos_at, nrm_at, clr_at, tex_at) = (array(0)?, array(1)?, array(3)?, array(5)?);
    if [pos_at, nrm_at, clr_at, tex_at].iter().any(|&a| a == vtx) {
        return Err("an array of the model is missing".into());
    }

    // What only the star uses (what other shapes draw with is not touched).
    let exclusive = |attribute: usize| -> Vec<usize> {
        let others: HashSet<usize> = sets.iter().enumerate().filter(|(s, _)| *s != shape).flat_map(|(_, set)| set[attribute].iter().copied()).collect();
        let mut mine: Vec<usize> = sets[shape][attribute].iter().copied().filter(|i| !others.contains(i)).collect();
        mine.sort_unstable();
        mine
    };
    let (own_pos, own_nrm, own_clr, own_tex) = (exclusive(0), exclusive(1), exclusive(2), exclusive(3));

    // The mesh.
    let (n_verts, n_tris, n_colors) = (be16(MESH, 0)?, be16(MESH, 2)?, MESH[4] as usize);
    let verts_at = 5;
    let which_at = verts_at + n_verts * 4;
    let colors_at = which_at + n_verts;
    let tris_at = colors_at + n_colors * 4;
    if MESH.len() != tris_at + n_tris * 6 {
        return Err("the logo's mesh is not the size it says".into());
    }
    if own_pos.len() < n_verts * 2 || own_nrm.len() < 2 || own_clr.len() < n_colors || own_tex.is_empty() {
        return Err("the star has less vertex data of its own than the logo needs".into());
    }
    // The star's list: one group, large enough for the logo's two faces.
    let sh = c.shp1;
    let (init, lists, draws) = (be32(m, sh + 0x0c)?, be32(m, sh + 0x20)?, be32(m, sh + 0x28)?);
    let at = sh + init + shape * 0x28;
    if be16(m, at + 2)? != 1 {
        return Err("the star is not drawn in one group".into());
    }
    let first = be16(m, at + 8)?;
    let (size, offset) = (be32(m, sh + draws + first * 8)?, be32(m, sh + draws + first * 8 + 4)?);
    let list_at = sh + lists + offset;
    let vertices = n_tris * 3 * 2;
    if 3 + vertices * 8 > size || list_at + size > m.len() {
        return Err("the star's drawing list is too small for the logo".into());
    }

    // The middle of the star, from its own vertices, before they are written over.
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for &i in &own_pos {
        let y = i16::from_be_bytes([m[pos_at + i * 6 + 2], m[pos_at + i * 6 + 3]]) as f32 / 64.0;
        low = low.min(y);
        high = high.max(y);
    }
    let middle = (low + high) / 2.0;
    if !(100.0..400.0).contains(&middle) {
        return Err(format!("the star is not where expected ({middle})"));
    }

    // The tint: the material's first TEV colour register, set to no red, green or blue. In the
    // material table, and in the precompiled lists where the game's own loader may use them.
    let mats = c.mat3;
    let (init_at, colors_tab) = (mats + be32(m, mats + 0x0c)?, mats + be32(m, mats + 0x50)?);
    let remap = be16(m, mats + be32(m, mats + 0x10)? + material * 2)?;
    let entry = be16(m, init_at + remap * 0x14c + 0xdc)?;
    if entry == 0xffff {
        return Err("the star's material has no tint colour".into());
    }
    let tint_at = colors_tab + entry * 8;
    let tint: Vec<i16> = (0..4).map(|k| i16::from_be_bytes([m[tint_at + k * 2], m[tint_at + k * 2 + 1]])).collect();
    // Only the tint the star was made with: anything else is another version of the model.
    if tint != [-17, -61, -122, -162] {
        return Err(format!("the star's tint is not the expected one ({tint:?})"));
    }
    let register = |value: i16| (value as u16 & 0x7ff) as u32;
    let (alpha, red, green, blue) = (register(tint[3]), register(tint[0]), register(tint[1]), register(tint[2]));
    let mut patched_lists = 0;
    if let Some((from, to)) = c.mdl3 {
        for reg in [0xe0u32, 0xe2, 0xe4, 0xe6] {
            let (old_ra, old_bg) = ((reg << 24) | (alpha << 12) | red, ((reg + 1) << 24) | (green << 12) | blue);
            let (new_ra, new_bg) = ((reg << 24) | (alpha << 12), (reg + 1) << 24);
            let mut p = from;
            while p + 5 <= to {
                if m[p] == 0x61 {
                    let word = u32::from_be_bytes(m[p + 1..p + 5].try_into().unwrap());
                    if word == old_ra || word == old_bg {
                        let new = if word == old_ra { new_ra } else { new_bg };
                        m[p + 1..p + 5].copy_from_slice(&new.to_be_bytes());
                        patched_lists += 1;
                    }
                }
                p += 1;
            }
        }
    }
    m[tint_at..tint_at + 6].fill(0);
    eprintln!("[medal model] the star's tint taken away (material table, and {patched_lists} writes in the precompiled lists)");

    // The vertices: the two faces' positions, the two normals, the colours, one texture
    // coordinate (the lightest of the medal's texture, top middle).
    let put_pos = |m: &mut [u8], index: usize, x: f32, y: f32, z: f32| {
        for (k, v) in [x, y, z].into_iter().enumerate() {
            m[pos_at + index * 6 + k * 2..pos_at + index * 6 + k * 2 + 2].copy_from_slice(&((v * 64.0).round() as i16).to_be_bytes());
        }
    };
    for v in 0..n_verts {
        let x = f32::from(i16::from_be_bytes([MESH[verts_at + v * 4], MESH[verts_at + v * 4 + 1]])) / 16384.0 * HALF_SIZE;
        let y = f32::from(i16::from_be_bytes([MESH[verts_at + v * 4 + 2], MESH[verts_at + v * 4 + 3]])) / 16384.0 * HALF_SIZE;
        put_pos(m, own_pos[v], x, middle + y, FACE_Z);
        // The back is seen from behind: its x the other way round.
        put_pos(m, own_pos[n_verts + v], -x, middle + y, -FACE_Z);
    }
    for (k, z) in [16384i16, -16384].into_iter().enumerate() {
        let at = nrm_at + own_nrm[k] * 6;
        m[at..at + 2].copy_from_slice(&0i16.to_be_bytes());
        m[at + 2..at + 4].copy_from_slice(&0i16.to_be_bytes());
        m[at + 4..at + 6].copy_from_slice(&z.to_be_bytes());
    }
    for k in 0..n_colors {
        let at = clr_at + own_clr[k] * 4;
        m[at..at + 4].copy_from_slice(&MESH[colors_at + k * 4..colors_at + k * 4 + 4]);
    }
    let tex = tex_at + own_tex[0] * 4;
    m[tex..tex + 2].copy_from_slice(&4096i16.to_be_bytes());
    m[tex + 2..tex + 4].copy_from_slice(&0i16.to_be_bytes());

    // The list: one run of triangles, the front's then the back's; each face's winding is the one
    // the star's own faces have there.
    let mut p = list_at;
    m[p] = 0x90;
    put16(m, p + 1, vertices as u16)?;
    p += 3;
    for face in 0..2 {
        for t in 0..n_tris {
            let corner = |k: usize| be16(MESH, tris_at + t * 6 + k * 2);
            for k in [0, 2, 1] {
                let vertex = corner(k)?;
                let (pos, normal) = (own_pos[face * n_verts + vertex], own_nrm[face]);
                let colour = own_clr[MESH[which_at + vertex] as usize];
                for index in [pos, normal, colour, own_tex[0]] {
                    put16(m, p, index as u16)?;
                    p += 2;
                }
            }
        }
    }
    m[p..list_at + size].fill(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mesh_is_whole() {
        let (v, t, c) = (u16::from_be_bytes([super::MESH[0], super::MESH[1]]) as usize, u16::from_be_bytes([super::MESH[2], super::MESH[3]]) as usize, super::MESH[4] as usize);
        assert_eq!(super::MESH.len(), 5 + v * 5 + c * 4 + t * 6);
    }
}
