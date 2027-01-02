//! Reproducible scenes for the geometry engine. Keeps the exact submitted byte layout.
use alloc::{vec, vec::Vec};
pub const SCENES: [&str; 7] = [
    "triangle", "islands", "grid", "flat", "ridge", "caves", "checker",
];
pub const MODES: [&str; 15] = [
    "baseline", "rgb565", "i8", "i16", "indexed", "strip", "small", "reuse", "overlap", "rgba",
    "clut4", "clut8", "swizzle", "vram", "flush",
];
/// Four seconds of ordinary free-flight controls. Climb past the roof,
/// approach both shafts and descend to the collection boxes.
pub fn tower_pass(elapsed: u32) -> crate::input::Input {
    use crate::input::{Input, L, R};
    Input {
        x: 0,
        y: if elapsed < 155 { -64 } else { 0 },
        keys: match elapsed {
            0..30 => R,
            70..202 => L,
            _ => 0,
        },
    }
}

/// Aim at a full basalt chest. Hold UP for three physics steps, then
/// try to collect again after the line has restarted with a full bag.
pub fn tower_unload(elapsed: u32) -> crate::input::Input {
    use crate::input::{Input, UP};
    Input {
        keys: if matches!(elapsed, 63..81 | 153..159) {
            UP
        } else {
            0
        },
        ..Input::default()
    }
}

/// Walk off a sandbar, sink, then hold R and back up onto the same beach.
/// The inputs are indexed by simulation time, not by the number of swaps.
pub fn wade(tick: u32) -> crate::input::Input {
    crate::input::Input {
        x: 0,
        y: match tick {
            24..104 => -127,
            // Crossing the lip on the return costs a few extra ticks in water.
            150..239 => 127,
            _ => 0,
        },
        keys: if (132..230).contains(&tick) {
            crate::input::R
        } else {
            0
        },
    }
}

/// From the completed workshop on island 8111. The first 30 ticks
/// leave time to release START after loading. Both legs use only a pad.
pub fn shore(tick: u32, returning: bool) -> crate::input::Input {
    use crate::input::{Input, CIRCLE, CROSS, R};
    Input {
        x: 0,
        y: if !returning && (103..260).contains(&tick) {
            -127
        } else {
            0
        },
        keys: match (returning, tick) {
            (false, 30..70) | (true, 30..110) => CIRCLE,
            (false, 77..96) => CROSS,
            (false, 302..307) | (true, 139..144) => R,
            _ => 0,
        },
    }
}

/// Reuse the two real saves of the equipped survivor on island 8111.
/// Each leg starts after the load menu releases START.
pub fn camp_recovery(tick: u32, returning: bool) -> crate::input::Input {
    use crate::input::{Input, CIRCLE, DOWN, R};
    let Some(t) = tick.checked_sub(30) else {
        return Input::default();
    };
    Input {
        x: 0,
        y: match (returning, t) {
            (false, 0..160) | (true, 0..38) => 127,
            (true, 85..436) => -127,
            _ => 0,
        },
        keys: match (returning, t) {
            (false, 0) => DOWN,
            (true, 40..80) => CIRCLE,
            (true, 436..600) => R,
            _ => 0,
        },
    }
}

pub const N: i16 = 12;
pub fn voxel(scene: &str, [x, y, z]: [i16; 3]) -> bool {
    if [x, y, z].iter().any(|v| !(0..N).contains(v)) {
        return false;
    }
    let hash = (x as i32 * 1217 ^ z as i32 * 697 ^ y as i32 * 3011) as u32;
    match scene {
        "islands" => (x + y + z) % 2 == 0 && hash.wrapping_mul(2654435761) >> 29 < 2,
        "grid" => (x | y | z) & 1 == 0,
        "flat" => y < 4,
        "ridge" => y < 2 + (x * x + 7 * z + x * z) % 10,
        "caves" => y < 10 && (hash ^ (hash >> 3)) % 11 < 7,
        "checker" => (x + y + z) % 2 == 0,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub corners: [[i16; 3]; 4],
    pub color: u32,
}
pub fn plane(mut origin: [i16; 3], dir: usize, w: i16, h: i16, color: u32) -> Quad {
    let d = dir / 2;
    let (u, v) = ((d + 1) % 3, (d + 2) % 3);
    origin[d] += (dir & 1) as i16;
    let mut p = [origin; 4];
    p[1][u] += w;
    p[2][v] += h;
    p[3][u] += w;
    p[3][v] += h;
    if dir % 2 == 0 {
        p.swap(1, 2);
    }
    Quad { corners: p, color }
}

pub fn faces(scene: &str) -> Vec<Quad> {
    let mut out = Vec::new();
    for y in 0..N {
        for z in 0..N {
            for x in 0..N {
                let p = [x, y, z];
                if !voxel(scene, p) {
                    continue;
                }
                for dir in 0..6 {
                    let mut q = p;
                    q[dir / 2] += if dir % 2 == 1 { 1 } else { -1 };
                    if !voxel(scene, q) {
                        let color = [
                            0xff856848, 0xff6483bb, 0xff443331, 0xff7edd95, 0xff977456, 0xff6593cd,
                        ][dir];
                        out.push(plane(p, dir, 1, 1, color));
                    }
                }
            }
        }
    }
    out
}

pub struct Batch {
    // The GE requires aligned pointers. Use words including explicit stride padding.
    pub words: Vec<u32>,
    pub indices: Vec<u16>,
    pub faces: usize,
    pub stride: usize,
    pub scale: f32,
}
impl Batch {
    pub fn vertices(&self) -> usize {
        self.words.len() * 4 / self.stride
    }
    pub fn count(&self) -> usize {
        if self.indices.is_empty() {
            self.vertices()
        } else {
            self.indices.len()
        }
    }
    pub fn calls(&self, mode: &str) -> usize {
        self.count().div_ceil(step(mode))
    }
}
pub fn step(mode: &str) -> usize {
    if mode == "small" {
        36
    } else {
        65532
    }
}
pub fn textured(mode: &str) -> bool {
    matches!(mode, "rgba" | "clut4" | "clut8" | "swizzle" | "vram")
}

pub fn encode(scene: &str, mode: &str) -> Batch {
    let mut quads = faces(scene);
    let tri = scene == "triangle";
    if tri {
        quads.push(Quad {
            corners: [[0, 0, 6], [12, 0, 6], [6, 12, 6], [0; 3]],
            color: 0xff56beff,
        });
    }
    let (stride, scale) = match mode {
        "i8" => (8, 128.),
        "i16" => (12, 32768.),
        _ if textured(mode) => (20, 1.),
        _ => (16, 1.),
    };
    let mut words = Vec::with_capacity(quads.len() * 6 * stride / 4);
    let mut indices = Vec::with_capacity(if mode == "indexed" {
        6 * quads.len()
    } else {
        0
    });
    for (i, q) in quads.iter().enumerate() {
        const LIST: [usize; 6] = [0, 1, 2, 2, 1, 3];
        let order: &[usize] = if tri {
            &LIST[..3]
        } else if mode == "indexed" {
            &[0, 1, 2, 3]
        } else if mode == "strip" {
            &[0, 0, 1, 2, 3, 3]
        } else {
            &LIST
        };
        if mode == "indexed" {
            for &k in &LIST[..if tri { 3 } else { 6 }] {
                indices.push((4 * i + k) as u16)
            }
        }
        for &k in order {
            let [x, y, z] = q.corners[k];
            if textured(mode) {
                words.push((k as u32 & 1) * 32768 | ((k as u32 >> 1) * 32768) << 16);
            }
            words.push(q.color);
            match mode {
                "i8" => words.push(x as u32 | (y as u32) << 8 | (z as u32) << 16),
                "i16" => words.extend([x as u32 | (y as u32) << 16, z as u32]),
                _ => words.extend([x, y, z].map(|v| (v as f32).to_bits())),
            }
        }
    }
    Batch {
        words,
        indices,
        faces: quads.len(),
        stride,
        scale,
    }
}

// 32 x 32 procedural rock grain, identical palette for every storage format.
pub fn texture(mode: &str) -> ([u32; 16], Vec<u8>) {
    let palette = core::array::from_fn(|i| 0xff000000 | (180 + i as u32 * 5) * 0x010101);
    let pitch = match mode {
        "clut4" => 16,
        "clut8" => 32,
        _ => 128,
    };
    let mut data = vec![0u8; 32 * pitch];
    for y in 0..32 {
        for x in 0..32 {
            let i = (x * 13 ^ y * 37 ^ (x * y >> 2)) % 16;
            match mode {
                "clut4" => data[y * pitch + x / 2] |= (i as u8) << ((x & 1) * 4),
                "clut8" => data[y * pitch + x] = i as u8,
                _ => {
                    let off = if mode == "swizzle" {
                        (y / 8 * 8 + x / 4) * 128 + y % 8 * 16 + x % 4 * 4
                    } else {
                        y * pitch + x * 4
                    };
                    data[off..off + 4].copy_from_slice(&palette[i].to_le_bytes());
                }
            }
        }
    }
    (palette, data)
}

#[test]
fn workloads_and_layouts() {
    assert_eq!(faces("flat").len(), 480);
    assert_eq!(faces("checker").len(), 5184);
    assert_eq!(faces("grid").len(), 1296);
    for s in SCENES {
        for m in MODES {
            let b = encode(s, m);
            assert!((1..=65535).contains(&b.count()));
            assert!(b.calls(m) <= 864);
            assert_eq!(b.count(), if s == "triangle" { 3 } else { 6 * b.faces });
            assert!(b.indices.iter().all(|&i| (i as usize) < b.vertices()));
        }
    }
}
#[test]
fn texels_match() {
    let (pal, raw) = texture("rgba");
    let (_, t4) = texture("clut4");
    let (_, t8) = texture("clut8");
    let (_, sw) = texture("swizzle");
    for i in 0..1024 {
        let j = (t4[i / 2] >> ((i % 2) * 4)) & 15;
        assert_eq!(j, t8[i]);
        assert_eq!(raw[4 * i..4 * i + 4], pal[j as usize].to_le_bytes());
        let off = 4 * ((i / 256) * 256 + (i % 32) / 4 * 32 + (i / 32 % 8) * 4 + i % 4);
        assert_eq!(raw[4 * i..4 * i + 4], sw[off..off + 4]);
    }
}

pub fn arch(method: crate::meshing::Method) -> Batch {
    let s = crate::world::fixed();
    let mut words = Vec::new();
    crate::meshing::mesh(&s, method, |face| {
        let points = face.corners();
        let c = crate::voxel::shade(face.material, face.dir);
        for i in [0, 1, 2, 2, 1, 3] {
            let [x, y, z] = points[i];
            words.extend([c, u32::from_le_bytes([x, y, z, 0])]);
        }
    });
    Batch {
        faces: words.len() / 12,
        words,
        stride: 8,
        scale: 128.,
        indices: Vec::new(),
    }
}

/// Two remote rows of construction 3.2 km away and a 16 x 4 panel
/// 160 m to the north. Sorted like a decoded save, outside all near radii.
pub fn archive() -> crate::edit::Edits {
    use crate::edit::{Change, Edits, MAX_EDITS};
    let mut changes = Vec::with_capacity(MAX_EDITS);
    for a in -1015..1015 {
        for z in [-3200, 3200] {
            for x in a * 16..a * 16 + 16 {
                changes.push(Change {
                    cell: [x, 94, z],
                    material: 10,
                });
            }
            if a == 0 && z < 0 {
                for y in 60..64 {
                    for x in 0..16 {
                        changes.push(Change {
                            cell: [x, y, -160],
                            material: 10,
                        });
                    }
                }
            }
        }
    }
    Edits(changes)
}

/// A roofed workshop above terrain. Reuse the building replay's aim and
/// place lights on both sides of its line of sight.
pub fn workshop(g: &mut crate::play::Game) {
    use crate::{light::PEARL, simulation::Mode};
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 81., 10.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.72;
    g.sun_offset = crate::light::DAY / 2;
    for x in 0..16 {
        for z in 0..16 {
            for y in [78, 86] {
                assert!(g.modify([x, y, z], 3));
            }
            if x % 4 == 1 && z % 4 == 1 {
                assert!(g.modify([x, 85, z], PEARL));
            }
        }
    }
    for x in [2, 5, 11, 14] {
        for z in [2, 6, 10, 14] {
            for y in 79..=85 {
                let m = if y == 81 { PEARL } else { 6 };
                assert!(g.modify([x, y, z], m));
            }
        }
    }
    g.pending.clear();
}

#[test]
fn workshop_lamp_count_and_build_actions() {
    use crate::{input::Input, light::PEARL, play::Game, terrain::Terrain};
    let mut g = Game::new(Terrain::islands(7));
    workshop(&mut g);
    assert_eq!(g.edits.0.len(), 640);
    assert_eq!(g.edits.0.iter().filter(|e| e.material == PEARL).count(), 32);
    for t in 0..119 {
        g.tick(Input::build(t));
    }
    assert!(g.edit_count >= 2);
}

/// Creative mode, one real controller press per quarter second.
/// Alternate adding and recovering a PEARL above the same floor tile.
pub fn relamp(g: &mut crate::play::Game) {
    workshop(g);
    g.bag.bar[0] = crate::light::PEARL;
}

pub fn lamp_input(tick: u32) -> crate::input::Input {
    use crate::input::{Input, DOWN, L, R};
    let keys = match tick % 30 {
        _ if tick == 0 => DOWN,
        4 => R,
        19 => L,
        _ => 0,
    };
    Input {
        keys,
        ..Default::default()
    }
}

#[test]
fn forty_edits_on_the_same_lamp() {
    use crate::{light::PEARL, play::Game, terrain::Terrain};
    let mut g = Game::new(Terrain::islands(7));
    relamp(&mut g);
    let before = g.edits.clone();
    let mut cell = None;
    for tick in 0..600 {
        g.tick(lamp_input(tick));
        if tick % 30 == 4 {
            assert_eq!(g.edits.0.len(), 641);
            let p = g
                .edits
                .0
                .iter()
                .find(|v| before.get(v.cell) != Some(v.material))
                .unwrap()
                .cell;
            assert_eq!(g.block(p), PEARL);
            assert_eq!(*cell.get_or_insert(p), p);
        }
        if tick % 30 == 19 {
            assert_eq!(g.edits, before);
        }
    }
    assert_eq!(g.edit_count, 40);
}
