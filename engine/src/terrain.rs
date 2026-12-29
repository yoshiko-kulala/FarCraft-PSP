//! Tideglass archipelago. Integer lattice sampling is identical on host and PSP.
use crate::chunk::Section;
pub const SEA: i32 = 22;
pub const HEIGHT: i32 = 96;
pub const WATER: u8 = 5;
pub const LIMIT: i32 = 100_000_000;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Terrain(pub u32);

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Column {
    pub ground: u8,
    pub top: u8,
    pub river: bool,
    // Inclusive interval below the surface. Empty if lower > upper.
    pub cave: [u8; 2],
    pub trunk: u8,
    pub crown: u8,
    pub reach: u8,
    pub leaves: u8,
}
impl Column {
    pub fn surface(self) -> i32 {
        (self.ground as i32).max(SEA)
    }
    pub fn crest(self) -> i32 {
        self.surface().max(self.crown as i32)
    }
    pub fn visible(self) -> u8 {
        if self.crown > self.ground {
            self.leaves
        } else if (self.ground as i32) < SEA {
            WATER
        } else {
            self.top
        }
    }
    pub fn block(self, y: i32) -> u8 {
        if y < 0 {
            return 3;
        }
        if y >= HEIGHT {
            return 0;
        }
        let y = y as u8;
        if y > self.ground {
            if y <= SEA as u8 {
                return WATER;
            }
            if y <= self.trunk {
                return 6;
            }
            if y <= self.crown && self.crown - y <= self.reach {
                return self.leaves;
            }
            return 0;
        }
        if y == self.ground {
            return self.top;
        }
        if y >= self.cave[0] && y <= self.cave[1] {
            return 0;
        }
        if y + 3 > self.ground && self.ground < 48 {
            2
        } else if (y / 5) % 4 == 1 {
            12
        } else {
            3
        }
    }
}
pub fn hash(seed: u32, x: i32, z: i32) -> u32 {
    let v = seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (z as u32).wrapping_mul(0x68bc21eb);
    let v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    let v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    v ^ (v >> 16)
}
fn blend(a: i32, b: i32, t: i32) -> i32 {
    a + (((b - a) * t) >> 8)
}
fn smooth(t: i32) -> i32 {
    (t * t * (768 - 2 * t)) >> 16
}
// Values in [-128,127]. Arithmetic shift floors negative coordinates.
#[inline]
fn noise<const S: u32>(seed: u32, x: i32, z: i32) -> i32 {
    let mask = (1 << S) - 1;
    let (u, v) = (smooth((x & mask) << (8 - S)), smooth((z & mask) << (8 - S)));
    let (x, z) = (x >> S, z >> S);
    let sample = |i, j| (hash(seed, i, j) >> 24) as i32;
    blend(
        blend(sample(x, z), sample(x + 1, z), u),
        blend(sample(x, z + 1), sample(x + 1, z + 1), u),
        v,
    ) - 128
}
impl Terrain {
    pub fn ground(self, x: i32, z: i32) -> Column {
        let s = self.0;
        let continent = noise::<7>(s ^ 749, x, z);
        let ridge = noise::<6>(s ^ 113, x, z);
        let rolls = noise::<5>(s ^ 451, x, z);
        let detail = noise::<4>(s ^ 784, x, z);
        let massif = ((ridge + continent / 2 - 22).max(0) * 3 / 8).min(43);
        let relief = 6 + massif / 2;
        let land = 29 + continent / 6 + massif + ((rolls * relief + detail * 4) >> 8);
        // A meandering channel, a broad valley and sea-level outlets.
        let basin = (x + 224).div_euclid(448);
        let axis = basin * 448;
        let center = noise::<7>(s ^ 51, axis, z) * 3 / 5 + noise::<5>(s ^ 96, axis, z) / 12;
        let distance = (x - axis - center).abs();
        let bed = SEA - 2 + (distance - 3).max(0) / 2;
        let y = land.min(bed).clamp(3, 84);
        let top = match y {
            0..=24 => 4,
            25..=39 if detail < -48 => 8,
            25..=47 => 1,
            48..=56 => 3,
            _ => 9,
        };
        Column {
            ground: y as u8,
            top,
            river: distance <= 6 && bed < land,
            cave: [1, 0],
            ..Column::default()
        }
    }
    fn tree(self, x: i32, z: i32, c: &mut Column) {
        // A crown fits within one 8x8 cell. Its anchor does not depend on load order.
        let (gx, gz) = (x >> 3, z >> 3);
        let v = hash(self.0 ^ 911, gx, gz);
        let (tx, tz) = (
            gx * 8 + 2 + (v & 3) as i32,
            gz * 8 + 2 + ((v >> 2) & 3) as i32,
        );
        let (dx, dz) = ((x - tx).abs(), (z - tz).abs());
        if dx.max(dz) > 2 || dx + dz > 3 || noise::<5>(self.0 ^ 394, tx, tz) < (v >> 26) as i32 - 18
        {
            return;
        }
        let base = self.ground(tx, tz);
        if !matches!(base.top, 1 | 8) {
            return;
        }
        let h = base.ground + 5 + ((v >> 8) & 3) as u8;
        if dx + dz == 0 {
            c.trunk = h - 2;
        }
        c.crown = h - dx.max(dz) as u8;
        c.reach = if dx.max(dz) < 2 { 3 } else { 1 };
        c.leaves = if (v >> 14) & 3 == 0 { 11 } else { 7 };
    }
    pub fn column(self, x: i32, z: i32) -> Column {
        let mut c = self.ground(x, z);
        let r = noise::<5>(self.0 ^ 775, x, z).abs();
        if r < 26 {
            let y = 19 + noise::<5>(self.0 ^ 107, x, z) / 11;
            let h = 2 + (26 - r) / 9;
            if y - h + 2 < c.ground as i32 {
                c.cave = [(y - h) as u8, ((y + h) as u8).min(c.ground - 2)];
            }
        }
        self.tree(x, z, &mut c);
        c
    }
    pub fn block(self, x: i32, y: i32, z: i32) -> u8 {
        self.column(x, z).block(y)
    }
}

#[derive(Clone)]
pub struct Tile {
    columns: [Column; 18 * 18],
}
impl Default for Tile {
    fn default() -> Self {
        Self {
            columns: [Column::default(); 18 * 18],
        }
    }
}
impl Tile {
    pub fn generate(&mut self, t: Terrain, x: i32, z: i32) {
        for (i, c) in self.columns.iter_mut().enumerate() {
            *c = t.column(x + (i % 18) as i32 - 1, z + (i / 18) as i32 - 1);
        }
    }
    pub fn col(&self, x: i32, z: i32) -> Column {
        self.columns[((z + 1) * 18 + x + 1) as usize]
    }
    pub fn fill(&self, s: &mut Section, y: i32) {
        // A plane is contiguous, including the 1-cell apron. Avoid division
        // and row-index reconstruction for each voxel on the Allegrex CPU.
        for (dy, plane) in s.0.chunks_exact_mut(18 * 18).enumerate() {
            let h = y + dy as i32 - 1;
            for (v, col) in plane.iter_mut().zip(&self.columns) {
                *v = col.block(h);
            }
        }
    }
    pub fn max_height(&self) -> i32 {
        self.columns.iter().map(|c| c.crest()).max().unwrap()
    }
}

#[test]
fn boundaries_reproducible() {
    for seed in [1, 17, u32::MAX] {
        let t = Terrain(seed);
        let mut a = Tile::default();
        let mut b = Tile::default();
        for (x, z) in [(-16, -32), (LIMIT - 32, -LIMIT), (-944, 0)] {
            a.generate(t, x, z);
            for (dx, dz) in [(16, 0), (0, 16)] {
                b.generate(t, x + dx, z + dz);
                for i in 0..16 {
                    for e in 15..=16 {
                        let (u, v) = if dx == 0 { (i, e) } else { (e, i) };
                        assert_eq!(a.col(u, v), b.col(u - dx, v - dz));
                        assert_eq!(a.col(u, v), t.column(x + u, z + v));
                    }
                }
            }
        }
    }
}

#[test]
fn floors_trees_and_diversity() {
    let mut seen = 0;
    for seed in [7, 73, 971] {
        let t = Terrain(seed);
        for z in (-512..512).step_by(7) {
            for x in (-512..512).step_by(5) {
                let c = t.column(x, z);
                assert!(c.crest() < HEIGHT && c.block(0) != 0 && c.block(c.ground as i32) != 0);
                if c.trunk != 0 {
                    assert_eq!(c.block(c.ground as i32 + 1), 6);
                }
                if c.cave[0] <= c.cave[1] {
                    assert!(c.cave[1] + 1 < c.ground);
                    assert_eq!(c.block(c.cave[0] as i32), 0);
                    seen |= 1 << 16;
                }
                seen |= 1 << c.visible();
                if c.river {
                    seen |= 1 << 17;
                }
            }
        }
    }
    for bit in [1, 3, 4, 5, 7, 8, 9, 11, 16, 17] {
        assert_ne!(seen & (1 << bit), 0, "missing {bit}");
    }
}

#[test]
fn connected_canopies_and_basin_seams() {
    for seed in [7, 73, 971] {
        let t = Terrain(seed);
        for z in -384..384 {
            for x in [-224, 224] {
                let a = t.ground(x, z);
                let b = t.ground(x - 1, z);
                assert!(a.ground.abs_diff(b.ground) <= 6);
            }
        }
        for z in -64..64 {
            for x in -64..64 {
                let c = t.column(x, z);
                if c.crown <= c.ground || c.trunk > 0 {
                    continue;
                }
                let neighbors =
                    [(0, 1), (0, -1), (1, 0), (-1, 0)].map(|(u, v)| t.column(x + u, z + v));
                // A higher crown reaches this column, or it connects to a hillside.
                assert!(
                    neighbors
                        .iter()
                        .any(|n| n.crest() > c.crest() && n.block(c.crest()) != 0)
                        || neighbors
                            .iter()
                            .any(|n| n.crown == c.crown && n.block(c.crest()) != 0)
                );
            }
        }
    }
}

#[test]
fn plane_fill_matches_all_apron_samples() {
    let mut a = Section::default();
    let mut b = Section::default();
    let mut tile = Tile::default();
    for seed in [7, 73, 971] {
        tile.generate(Terrain(seed), -16, 48);
        for y in (0..96).step_by(16) {
            tile.fill(&mut a, y);
            b.fill(|x, dy, z| tile.col(x, z).block(y + dy));
            assert_eq!(a.0, b.0);
        }
    }
}
