//! Tideglass archipelago. Integer lattice sampling is identical on host and PSP.
use crate::chunk::Section;
pub const SEA: i32 = 22;
pub const HEIGHT: i32 = 96;
pub const WATER: u8 = 5;
pub const LIMIT: i32 = 100_000_000;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Terrain {
    pub seed: u32,
    pub islands: bool,
    /// Lighting is a session rule. It is never stored in the world file.
    #[cfg(feature = "lava-light")]
    pub lava_light: bool,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Biome {
    Ocean,
    River,
    Beach,
    Highland,
    Desert,
    Forest,
    Meadow,
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Column {
    pub ground: u8,
    pub top: u8,
    pub river: bool,
    // Inclusive interval below the surface. Empty if lower > upper.
    pub cave: [u8; 2],
    pub vault: [u8; 2],
    pub vein: u8,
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
        if (y >= self.cave[0] && y <= self.cave[1])
            || (self.vault[0] != 0 && (self.vault[0]..=self.vault[1]).contains(&y))
        {
            return 0;
        }
        if self.vein != 0 && self.vein >> 1 == y {
            return 13 + (self.vein & 1);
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

#[inline]
fn river(s: u32, axis: i32, z: i32) -> i32 {
    noise::<7>(s ^ 51, axis, z) * 3 / 5 + noise::<5>(s ^ 96, axis, z) / 12
}

// The base and its +5 m light probe can straddle a river interval.
#[inline]
fn patch_river(s: u32, x: i32, z: i32, axis: i32) -> impl Fn(i32) -> i32 {
    let split = axis + 224;
    let left = axis + river(s, axis, z);
    let right = if x + 69 < split {
        left
    } else {
        axis + 448 + river(s, axis + 448, z)
    };
    move |x| if x < split { left } else { right }
}

// One 64 m patch and its light probe (+5,+3) touch at most 6x6 hash
// lattice points at the finest scale. Keep the original interpolation order.
struct Layer<const S: u32> {
    origin: [i32; 2],
    values: [[u8; 6]; 6],
}
impl<const S: u32> Layer<S> {
    fn new(seed: u32, x: i32, z: i32) -> Self {
        let origin = [x >> S, z >> S];
        let mut values = [[0; 6]; 6];
        for j in 0..=((z + 67) >> S) - origin[1] + 1 {
            for i in 0..=((x + 69) >> S) - origin[0] + 1 {
                values[j as usize][i as usize] =
                    (hash(seed, origin[0] + i, origin[1] + j) >> 24) as u8;
            }
        }
        Self { origin, values }
    }
    #[inline(always)]
    fn at(&self, x: i32, z: i32) -> i32 {
        let mask = (1 << S) - 1;
        let u = smooth((x & mask) << (8 - S));
        let v = smooth((z & mask) << (8 - S));
        let i = ((x >> S) - self.origin[0]) as usize;
        let j = ((z >> S) - self.origin[1]) as usize;
        let mix = |row: &[u8; 6]| blend(row[i] as i32, row[i + 1] as i32, u);
        blend(mix(&self.values[j]), mix(&self.values[j + 1]), v) - 128
    }
}

// The first blend is independent of the output row. Cache the
// integer result, including its floor, for both x and x+5. Only the
// second (vertical) blend belongs in the 9 by 9 sample loop.
#[cfg(any(test, feature = "splice-columns"))]
struct Columns<const S: u32> {
    first: i32,
    rows: [[[u8; 9]; 2]; 6],
}

#[cfg(any(test, feature = "splice-columns"))]
impl<const S: u32> Columns<S> {
    fn new(seed: u32, x: i32, z: i32, step: i32) -> Self {
        let grid = Layer::<S>::new(seed, x, z);
        let first = grid.origin[1];
        let count = (((z + 67) >> S) - first + 2) as usize;
        let mut rows = [[[0; 9]; 2]; 6];
        for k in 0..=64 / step {
            for (probe, dx) in [0, 5].into_iter().enumerate() {
                let a = x + k * step + dx;
                let i = ((a >> S) - grid.origin[0]) as usize;
                let u = smooth((a & ((1 << S) - 1)) << (8 - S));
                for (out, row) in rows[..count].iter_mut().zip(&grid.values) {
                    out[probe][k as usize] = blend(row[i] as i32, row[i + 1] as i32, u) as u8;
                }
            }
        }
        Self { first, rows }
    }

    #[inline]
    fn row(&self, z: i32, probe: usize) -> impl Fn(usize) -> i32 + '_ {
        let v = smooth((z & ((1 << S) - 1)) << (8 - S));
        let j = ((z >> S) - self.first) as usize;
        let (a, b) = (&self.rows[j][probe], &self.rows[j + 1][probe]);
        move |i| blend(a[i] as i32, b[i] as i32, v) - 128
    }
}

impl Terrain {
    /// Lighting samples are only needed above sea level. Keep an eager
    /// version for comparing both paths with identical noise interpolation.
    pub(crate) fn patch_samples<const SKIP_SUBMERGED: bool>(
        self,
        [a, b]: [i32; 2],
        step: i32,
        mut visit: impl FnMut(usize, Column, Option<Column>),
    ) {
        let (x, z) = (a * 64, b * 64);
        let s = self.seed;
        let wide = Layer::<7>::new(s ^ 749, x, z);
        let ridge = Layer::<6>::new(s ^ 113, x, z);
        let rolls = Layer::<5>::new(s ^ 451, x, z);
        let grain = Layer::<4>::new(s ^ 784, x, z);
        let (wide, ridge, rolls, grain) = (&wide, &ridge, &rolls, &grain);
        let axis = (x + 224).div_euclid(448) * 448;
        for j in 0..=64 / step {
            let z = z + j * step;
            let row = |z| {
                let offset = patch_river(s, x, z, axis);
                move |x| {
                    self.profile(
                        x,
                        z,
                        [
                            wide.at(x, z),
                            ridge.at(x, z),
                            rolls.at(x, z),
                            grain.at(x, z),
                        ],
                        offset(x),
                    )
                }
            };
            let base = row(z);
            let shade = row(z + 3);
            for i in 0..=64 / step {
                let x = x + i * step;
                let c = base(x);
                let probe = (!SKIP_SUBMERGED || c.ground as i32 > SEA).then(|| shade(x + 5));
                visit((j * 9 + i) as usize, c, probe);
            }
        }
    }

    #[cfg(any(test, feature = "splice-columns"))]
    pub(crate) fn patch_columns(
        self,
        key: [i32; 2],
        step: i32,
        visit: impl FnMut(usize, Column, Option<Column>),
    ) {
        self.patch_rect(key, step, [0; 4], visit);
    }

    // Each trim corresponds to a complete edge read from a resident patch.
    // Keep the original grid origin for river intervals and both light probes.
    #[cfg(any(test, feature = "splice-columns"))]
    #[inline(always)]
    pub(crate) fn patch_rect(
        self,
        [a, b]: [i32; 2],
        step: i32,
        [west, east, north, south]: [i32; 4],
        mut visit: impl FnMut(usize, Column, Option<Column>),
    ) {
        let (x, z) = (a * 64, b * 64);
        let s = self.seed;
        let wide = Columns::<7>::new(s ^ 749, x, z, step);
        let ridge = Columns::<6>::new(s ^ 113, x, z, step);
        let rolls = Columns::<5>::new(s ^ 451, x, z, step);
        let grain = Columns::<4>::new(s ^ 784, x, z, step);
        let axis = (x + 224).div_euclid(448) * 448;
        let row = |z, probe| {
            let offset = patch_river(s, x, z, axis);
            let w = wide.row(z, probe);
            let r = ridge.row(z, probe);
            let hills = rolls.row(z, probe);
            let g = grain.row(z, probe);
            move |i, x| self.profile(x, z, [w(i), r(i), hills(i), g(i)], offset(x))
        };
        for j in north..=64 / step - south {
            let z = z + j * step;
            let base = row(z, 0);
            let shade = row(z + 3, 1);
            for i in west..=64 / step - east {
                let x = x + i * step;
                let c = base(i as usize, x);
                let probe = (c.ground as i32 > SEA).then(|| shade(i as usize, x + 5));
                visit((j * 9 + i) as usize, c, probe);
            }
        }
    }

    pub const fn classic(seed: u32) -> Self {
        Self {
            seed,
            islands: false,
            #[cfg(feature = "lava-light")]
            lava_light: false,
        }
    }
    pub const fn islands(seed: u32) -> Self {
        Self {
            seed,
            islands: true,
            #[cfg(feature = "lava-light")]
            lava_light: true,
        }
    }
    pub fn biome(self, x: i32, z: i32) -> Biome {
        let c = self.ground(x, z);
        match c.ground as i32 {
            _ if c.river => Biome::River,
            y if y < SEA => Biome::Ocean,
            0..=24 => Biome::Beach,
            48.. => Biome::Highland,
            _ if c.top == 4 => Biome::Desert,
            _ if noise::<5>(self.seed ^ 394, x, z) > 20 => Biome::Forest,
            _ => Biome::Meadow,
        }
    }
    pub fn ground(self, x: i32, z: i32) -> Column {
        let s = self.seed;
        let continent = noise::<7>(s ^ 749, x, z);
        let ridge = noise::<6>(s ^ 113, x, z);
        let rolls = noise::<5>(s ^ 451, x, z);
        let detail = noise::<4>(s ^ 784, x, z);
        let axis = (x + 224).div_euclid(448) * 448;
        self.profile(
            x,
            z,
            [continent, ridge, rolls, detail],
            axis + river(s, axis, z),
        )
    }
    #[inline]
    fn profile(
        self,
        x: i32,
        z: i32,
        [continent, ridge, rolls, detail]: [i32; 4],
        river: i32,
    ) -> Column {
        let s = self.seed;
        let massif = ((ridge + continent / 2 - 22).max(0) * 3 / 8).min(43);
        let relief = 6 + massif / 2;
        let land = 29 + continent / 6 + massif + ((rolls * relief + detail * 4) >> 8);
        let distance = (x - river).abs();
        let bed = SEA - 2 + (distance - 3).max(0) / 2;
        let mut y = land.min(bed).clamp(3, 84);
        let arid = self.islands && rolls > 43 && (25..48).contains(&y);
        // Twin fluted ridges. One anchor per 32 m, with a margin on all four sides.
        let mut spire = false;
        if arid {
            let h = hash(s ^ 672, x >> 5, z >> 5);
            let dx = ((x & 31) - 10 - (h & 7) as i32).abs();
            let dz = ((z & 31) - 10 - ((h >> 3) & 7) as i32).abs();
            let d = (dx - 4).abs() + dz;
            if d < 4 {
                y += ((4 - d) * 3 + if dx < 4 { 0 } else { 2 }).min(11);
                spire = true;
            }
        }
        let top = match y {
            _ if spire => 12,
            _ if arid => 4,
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
        let v = hash(self.seed ^ 911, gx, gz);
        let (tx, tz) = (
            gx * 8 + 2 + (v & 3) as i32,
            gz * 8 + 2 + ((v >> 2) & 3) as i32,
        );
        let (dx, dz) = ((x - tx).abs(), (z - tz).abs());
        if dx.max(dz) > 2
            || dx + dz > 3
            || noise::<5>(self.seed ^ 394, tx, tz) < (v >> 26) as i32 - 18
        {
            return;
        }
        let base = self.ground(tx, tz);
        if self.islands && base.top == 4 && base.ground > SEA as u8 {
            // A fan palm with four lobes, sharing the same trunk material.
            if dx * dz == 0 {
                c.crown = base.ground + 5 - (dx + dz) as u8 / 2;
                c.leaves = 11;
                if dx + dz == 0 {
                    c.trunk = c.crown - 1;
                }
            }
            return;
        }
        if !matches!(base.top, 1 | 8) {
            return;
        }
        let h = base.ground + 5 + ((v >> 8) & 3) as u8;
        if dx + dz == 0 {
            c.trunk = h - 2;
        }
        if self.islands && (v & 256) != 0 {
            c.crown = h + 2 - (dx + dz) as u8;
            c.reach = if dx + dz == 0 { 4 } else { 2 };
            c.leaves = 7;
            return;
        }
        c.crown = h - dx.max(dz) as u8;
        c.reach = if dx.max(dz) < 2 { 3 } else { 1 };
        c.leaves = if (v >> 14) & 3 == 0 { 11 } else { 7 };
    }
    pub fn column(self, x: i32, z: i32) -> Column {
        let mut c = self.ground(x, z);
        let r = noise::<5>(self.seed ^ 775, x, z).abs();
        if r < 26 {
            let y = 19 + noise::<5>(self.seed ^ 107, x, z) / 11;
            let h = 2 + (26 - r) / 9;
            if y - h + 2 < c.ground as i32 {
                c.cave = [(y - h) as u8, ((y + h) as u8).min(c.ground - 2)];
            }
        }
        if self.islands && c.ground > 8 {
            let level = noise::<4>(self.seed ^ 833, x, z);
            if level > 25 {
                c.vault = [
                    (6 - level / 27) as u8,
                    ((7 + level / 16) as u8).min(c.ground - 2),
                ];
            }
            let gem = hash(self.seed ^ 185, x >> 1, z >> 1);
            if gem & 7 == 0 {
                let y = 2 + ((gem >> 4) & 31) as u8;
                if y + 3 < c.ground {
                    c.vein = 2 * y + ((gem >> 10) & 1) as u8;
                }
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
    // The player collision tile owns a one-cell apron. An axial shift
    // by one chunk reuses two columns or rows, including all cave and
    // tree metadata. Move the overlap before overwriting the old tile.
    #[cfg(any(test, feature = "slide-tile"))]
    pub(crate) fn slide(&mut self, t: Terrain, old: [i32; 2], [x, z]: [i32; 2]) {
        let dx = x - old[0];
        let dz = z - old[1];
        match (dx, dz) {
            (16 | -16, 0) => {
                let (from, to, first) = if dx > 0 { (16, 0, 2) } else { (0, 16, 0) };
                for (i, row) in self.columns.chunks_exact_mut(18).enumerate() {
                    row.copy_within(from..from + 2, to);
                    for j in first..first + 16 {
                        row[j] = t.column(x + j as i32 - 1, z + i as i32 - 1);
                    }
                }
            }
            (0, 16 | -16) => {
                let (from, to, first) = if dz > 0 {
                    (16 * 18, 0, 2)
                } else {
                    (0, 16 * 18, 0)
                };
                self.columns.copy_within(from..from + 2 * 18, to);
                for i in first..first + 16 {
                    for j in 0..18 {
                        self.columns[i * 18 + j] = t.column(x + j as i32 - 1, z + i as i32 - 1);
                    }
                }
            }
            _ => self.generate(t, x, z),
        }
    }
    pub fn col(&self, x: i32, z: i32) -> Column {
        self.columns[((z + 1) * 18 + x + 1) as usize]
    }
    /// First possible air below or immediately above the bottom section.
    /// Below sea level the natural terrain is filled by rock or water,
    /// except for the two inclusive cave intervals. Include the halo.
    pub(crate) fn first_open_layer(&self) -> usize {
        const {
            assert!(SEA >= 16);
        }
        let mut floor = 17u8;
        for c in &self.columns {
            if c.cave[0] <= c.cave[1] {
                floor = floor.min(c.cave[0]);
            }
            if c.vault[0] != 0 {
                floor = floor.min(c.vault[0]);
            }
        }
        floor as usize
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
fn shifted_collision_tile_matches_all_columns_on_turns_jumps_and_returns() {
    for terrain in [
        Terrain::classic(7),
        Terrain::islands(7),
        Terrain::islands(54321),
    ] {
        let mut actual = Tile::default();
        let mut expected = Tile::default();
        let mut origin = [0, 0];
        actual.generate(terrain, 0, 0);
        for next in [
            [16, 0],
            [0, 0],
            [-16, 0],
            [-16, -16],
            [-16, 0],
            [-32, 16],
            [LIMIT - 16, -LIMIT],
            [LIMIT - 32, -LIMIT],
            [LIMIT - 32, -LIMIT + 16],
            [-LIMIT, LIMIT - 16],
            [-LIMIT + 16, LIMIT - 16],
            [-LIMIT + 16, LIMIT - 32],
            [0, 0],
            [0, 0],
        ] {
            actual.slide(terrain, origin, next);
            expected.generate(terrain, next[0], next[1]);
            assert_eq!(
                actual.columns, expected.columns,
                "{terrain:?} {origin:?} -> {next:?}"
            );
            origin = next;
        }
    }
}
#[test]
fn boundaries_reproducible() {
    for seed in [1, 17, u32::MAX] {
        for t in [Terrain::classic(seed), Terrain::islands(seed)] {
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
}
#[test]
fn floors_trees_and_diversity() {
    let mut seen = 0;
    for seed in [7, 73, 971] {
        let t = Terrain::classic(seed);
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
        let t = Terrain::classic(seed);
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
        tile.generate(Terrain::classic(seed), -16, 48);
        for y in (0..96).step_by(16) {
            tile.fill(&mut a, y);
            b.fill(|x, dy, z| tile.col(x, z).block(y + dy));
            assert_eq!(a.0, b.0);
        }
    }
}

#[test]
fn island_strata() {
    let mut flags = 0u32;
    for seed in [7, 73, 971] {
        let t = Terrain::islands(seed);
        for z in (-384..384).step_by(5) {
            for x in (-384..384).step_by(3) {
                let c = t.column(x, z);
                flags |= 1 << t.biome(x, z) as u32;
                if c.top == 12 {
                    flags |= 128;
                }
                if c.vault[0] > 0 && c.vault[1] + 1 < c.cave[0] {
                    flags |= 256;
                }
                if c.vein != 0 {
                    flags |= 1 << c.block((c.vein >> 1) as i32);
                }
                assert!(c.crest() < HEIGHT && c.block(0) != 0 && c.block(c.ground as i32) != 0);
            }
        }
    }
    for bit in [0, 1, 2, 3, 4, 5, 6, 7, 8, 13, 14] {
        assert_ne!(flags & (1 << bit), 0, "missing {bit}");
    }
}

#[test]
fn patch_grid_matches_individual_queries() {
    for t in [Terrain::classic(7), Terrain::islands(971)] {
        for step in [8, 16] {
            for x in [-1562495, -11, -4, -1, 0, 1, 3, 10, 1562496] {
                for z in -9..9 {
                    t.patch_samples::<false>([x, z], step, |i, a, b| {
                        let u = x * 64 + i as i32 % 9 * step;
                        let v = z * 64 + i as i32 / 9 * step;
                        assert_eq!(a, t.ground(u, v));
                        assert_eq!(b, Some(t.ground(u + 5, v + 3)));
                    });
                    let mut count = 0;
                    t.patch_columns([x, z], step, |i, a, b| {
                        let i = i as i32;
                        assert_eq!(i, count / (64 / step + 1) * 9 + count % (64 / step + 1));
                        count += 1;
                        let u = x * 64 + i % 9 * step;
                        let v = z * 64 + i / 9 * step;
                        let expected = t.ground(u, v);
                        assert_eq!(a, expected);
                        assert_eq!(
                            b,
                            (expected.ground as i32 > SEA).then(|| t.ground(u + 5, v + 3))
                        );
                    });
                    assert_eq!(count, (64 / step + 1).pow(2));
                    t.patch_samples::<true>([x, z], step, |i, a, b| {
                        let u = x * 64 + i as i32 % 9 * step;
                        let v = z * 64 + i as i32 / 9 * step;
                        assert_eq!(a, t.ground(u, v));
                        assert_eq!(b, (a.ground as i32 > SEA).then(|| t.ground(u + 5, v + 3)));
                    });
                }
            }
        }
    }
}
