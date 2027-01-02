//! A sky column and a local, six-connected flood. Time affects sky only.
use crate::{
    edit::{Cell, Edits},
    render::Vertex,
    stream::{key, Key},
    terrain::{Column, Terrain, Tile, HEIGHT},
};
use alloc::vec::Vec;
pub const DAY: u32 = 60 * 600;
pub const PEARL: u8 = 15;
pub fn sky(tick: u32) -> u8 {
    let quarter = DAY / 4;
    let d = (tick % DAY).min(DAY - tick % DAY);
    (15 - (d.saturating_sub(quarter / 2) * 13 / quarter).min(13)) as u8
}
fn cover(t: Terrain, e: &Edits, x: i32, z: i32) -> i32 {
    let c = t.column(x, z);
    let mut top = c.crest();
    for a in e.region(key(x, z)) {
        if a.cell[0] == x && a.cell[2] == z && a.material != 0 {
            top = top.max(a.cell[1]);
        }
    }
    column_top(c, e, x, z, top)
}
fn column_top(c: Column, e: &Edits, x: i32, z: i32, mut top: i32) -> i32 {
    while top > 0 && e.get([x, top, z]).unwrap_or_else(|| c.block(top)) == 0 {
        top -= 1;
    }
    top
}
// The local tile already holds the natural heights. Accumulate the highest
// non-air override once and descend through any holes in the original roof.
fn ceilings<const MERGE: bool>(t: Terrain, e: &Edits, k: Key, tile: &Tile) -> [u8; 324] {
    const TOUCHED: u8 = 128;
    const {
        assert!(HEIGHT <= TOUCHED as i32);
    }
    let [a, b] = k.map(|x| x * 16);
    let mut tops = [0u8; 324];
    for z in -1..=16 {
        for x in -1..=16 {
            tops[((z + 1) * 18 + x + 1) as usize] = tile.col(x, z).crest() as u8;
        }
    }
    if !e.0.is_empty() {
        for u in -1..=1 {
            for w in -1..=1 {
                for change in e.region([k[0] + u, k[1] + w]) {
                    let [x, y, z] = change.cell;
                    if (-1..=16).contains(&(x - a)) && (-1..=16).contains(&(z - b)) {
                        let height = &mut tops[((z - b + 1) * 18 + x - a + 1) as usize];
                        if MERGE {
                            let solid = if change.material == 0 { 0 } else { y as u8 };
                            *height = TOUCHED | (*height & !TOUCHED).max(solid);
                        } else {
                            *height = 255;
                        }
                    }
                }
            }
        }
        for (i, h) in tops.iter_mut().enumerate() {
            if *h & TOUCHED == 0 {
                continue;
            }
            let x = (i % 18) as i32 - 1;
            let z = (i / 18) as i32 - 1;
            if MERGE {
                let c = tile.col(x, z);
                *h = column_top(c, e, a + x, b + z, (*h & !TOUCHED) as i32) as u8;
            } else {
                *h = cover(t, e, a + x, b + z) as u8;
            }
        }
    }
    tops
}

// Apply a shoulder to bright RGB565 reds after the flood. Keep at least
// the original material contribution to red. All warm sources use
// the same light field, including PEARL in the experimental world.
#[cfg(feature = "warm-tone")]
fn warm_red(base: u32, lamp: u32) -> u32 {
    let value = base + lamp;
    if value <= 24 {
        value
    } else {
        base.max(24 + ((value - 24 + 2) >> 2))
    }
}

// Preserve the original channel ratios to within one RGB565 step. Red
// alone can otherwise fall below green on a warm white surface.
#[cfg(feature = "warm-hue")]
fn scale_highlight(original: u32, toned: u32, green: u32, blue: u32) -> (u32, u32) {
    if toned < original {
        (green * toned / original, blue * toned / original)
    } else {
        (green, blue)
    }
}

// A 16-cell section and a halo wider than the maximum reach. A cell is
// enqueued once, starting from *all* lamps, so brighter paths win.
#[derive(Default)]
pub struct Field {
    values: Vec<u8>,
    todo: Vec<u16>,
    columns: Vec<Option<Column>>,
    #[cfg(feature = "lamp-retain")]
    origin: Option<(Terrain, Key)>,
    base: Cell,
}
// All active emitters start at 15, keeping the multi-source queue FIFO.
// The same predicate must cover the grid, slow path and source removal.
impl Terrain {
    pub(crate) fn emits(self, material: u8) -> bool {
        #[cfg(feature = "lava-light")]
        if self.lava_light && crate::fluid::hot(material) {
            return true;
        }
        material == PEARL
    }
}

pub fn lamps(t: Terrain, e: &Edits, [a, b]: Key, mut visit: impl FnMut(Cell)) {
    if e.0.is_empty() {
        return;
    }
    for x in a - 1..=a + 1 {
        for z in b - 1..=b + 1 {
            for v in e.region([x, z]) {
                if t.emits(v.material) {
                    visit(v.cell);
                }
            }
        }
    }
}
// A chunk samples light at local coordinates -1..=16 on every axis.
// Only paths through the changed cell can change a previously lit vertex.
pub(crate) fn affected([x, y, z]: Cell, radius: i32, mut visit: impl FnMut(Key, u8)) {
    let vertical = |r| (y - r..=y + r).fold(0, |mask, h| mask | crate::edit::sections(h));
    let full = vertical(radius);
    let halo = radius + 1;
    for a in (x - halo).div_euclid(16)..=(x + halo).div_euclid(16) {
        for b in (z - halo).div_euclid(16)..=(z + halo).div_euclid(16) {
            if cfg!(feature = "lava-bounds") {
                let gap = |n: i32, k: i32| (16 * k - 1 - n).max(n - 16 * k - 16).max(0);
                let remaining = radius - gap(x, a) - gap(z, b);
                if remaining < 0 {
                    continue;
                }
                if remaining < radius {
                    visit([a, b], vertical(remaining));
                    continue;
                }
            }
            visit([a, b], full);
        }
    }
}

#[cfg(feature = "lava-bounds")]
#[test]
fn light_bounds_match_enumerating_every_reachable_cell() {
    use crate::edit;
    // Both signs, every position within a section and all possible
    // distances to the closest emitter. Include world caps and corners.
    for x in -16..0 {
        for z in 0..16 {
            for y in [1, 15, 16, 21, 79, 82, HEIGHT - 1] {
                for r in 0i32..=7 {
                    let mut expected = [0u8; 9];
                    let slot = |[a, b]: Key| ((a + 2) * 3 + b + 1) as usize;
                    for dx in -r..=r {
                        let width = r - dx.abs();
                        for dz in -width..=width {
                            let h = width - dz.abs();
                            for dy in -h..=h {
                                edit::affected([x + dx, y + dy, z + dz], |k| {
                                    expected[slot(k)] |= edit::sections(y + dy);
                                });
                            }
                        }
                    }
                    let mut actual = [0u8; 9];
                    affected([x, y, z], r, |k, mask| {
                        assert_eq!(actual[slot(k)], 0);
                        actual[slot(k)] = mask;
                    });
                    assert_eq!(actual, expected, "{x} {y} {z} radius {r}");
                }
            }
        }
    }
}

impl Field {
    fn index(&self, [x, y, z]: Cell) -> Option<usize> {
        let [a, b, c] = self.base;
        let (u, v, w) = (x - a, y - b, z - c);
        (((u | v | w) as u32) < 32).then(|| (u + 32 * w + 1024 * v) as usize)
    }
    // Return the source itself for a missing neighbour. Its light is
    // already nonzero and it cannot be enqueued a second time.
    fn adjacent(p: usize) -> [usize; 6] {
        [
            p - usize::from(p & 31 != 0),
            p + usize::from(p & 31 != 31),
            p - (usize::from(p >= 1024) << 10),
            p + (usize::from(p < 31 * 1024) << 10),
            p - (usize::from(p & 992 != 0) << 5),
            p + (usize::from(p & 992 != 992) << 5),
        ]
    }
    fn fill(&mut self, t: Terrain, e: &Edits, k: Key, y: i32) {
        self.propagate::<{ cfg!(feature = "lamp-columns") }, { cfg!(feature = "lamp-grid") }>(
            t, e, k, y,
        );
    }
    fn propagate<const CACHE: bool, const GRID: bool>(
        &mut self,
        t: Terrain,
        e: &Edits,
        [a, b]: Key,
        y: i32,
    ) {
        self.base = [a * 16 - 8, y - 8, b * 16 - 8];
        self.values.clear();
        self.todo.clear();
        lamps(t, e, [a, b], |cell| {
            if let Some(i) = self.index(cell) {
                if self.values.is_empty() {
                    self.values.resize(32768, 0);
                }
                self.values[i] = 15;
                self.todo.push(i as u16);
            }
        });
        if CACHE && !self.todo.is_empty() {
            // Only natural columns survive between sections. All overrides,
            // light levels and flood obstacles are rebuilt even on a hit.
            #[cfg(feature = "lamp-retain")]
            let reuse = self.origin.replace((t, [a, b])) == Some((t, [a, b]));
            #[cfg(not(feature = "lamp-retain"))]
            let reuse = false;
            if !reuse {
                self.columns.clear();
                self.columns.resize(32 * 32, None);
            }
        }
        // The low nibble is always the final light level. Nonzero flags
        // above it distinguish transparent edits from opaque obstacles.
        const OPEN: u8 = 16;
        const CLOSED: u8 = 32;
        if GRID && !self.todo.is_empty() {
            for x in a - 1..=a + 1 {
                for z in b - 1..=b + 1 {
                    let changes = e.region([x, z]);
                    let first = changes.partition_point(|v| v.cell[1] < self.base[1]);
                    for c in &changes[first..] {
                        if c.cell[1] >= self.base[1] + 32 {
                            break;
                        }
                        if let Some(j) = self.index(c.cell) {
                            self.values[j] = match c.material {
                                m if t.emits(m) => 15,
                                0 | 5 | 62 => OPEN,
                                _ => CLOSED,
                            };
                        }
                    }
                }
            }
        }
        let mut i = 0;
        while i < self.todo.len() {
            let p = self.todo[i] as usize;
            i += 1;
            let v = self.values[p].saturating_sub(2);
            if v == 0 {
                continue;
            }
            let [x, y, z] = self.base;
            let (x, y, z) = (
                x + (p & 31) as i32,
                y + (p >> 10) as i32,
                z + ((p >> 5) & 31) as i32,
            );
            let adjacent = Self::adjacent(p);
            for (side, cell) in [
                [x - 1, y, z],
                [x + 1, y, z],
                [x, y - 1, z],
                [x, y + 1, z],
                [x, y, z - 1],
                [x, y, z + 1],
            ]
            .into_iter()
            .enumerate()
            {
                let j = if cfg!(feature = "lamp-stride") {
                    adjacent[side]
                } else if let Some(j) = self.index(cell) {
                    j
                } else {
                    continue;
                };
                if self.values[j] != 0 {
                    if GRID && self.values[j] == OPEN {
                        self.values[j] = v;
                        self.todo.push(j as u16);
                    }
                    continue;
                }
                let [a, b, c] = cell;
                if b >= HEIGHT || b < 1 {
                    continue;
                }
                let edited = if GRID { None } else { e.get(cell) };
                let block = edited.unwrap_or_else(|| {
                    if CACHE {
                        self.columns[j & 1023]
                            .get_or_insert_with(|| t.column(a, c))
                            .block(b)
                    } else {
                        t.block(a, b, c)
                    }
                });
                if matches!(block, 0 | 5 | 62) {
                    self.values[j] = v;
                    self.todo.push(j as u16);
                } else if GRID {
                    self.values[j] = CLOSED;
                }
            }
        }
    }
    pub fn amount(&mut self, t: Terrain, e: &Edits, cell: Cell, tick: u32) -> u8 {
        let [x, y, z] = cell;
        let direct = if y >= cover(t, e, x, z) { sky(tick) } else { 0 };
        if direct == 15 {
            return 15;
        }
        self.fill(t, e, key(x, z), y.div_euclid(16) * 16);
        direct.max(
            self.index(cell)
                .and_then(|i| self.values.get(i))
                .map(|v| v & 15)
                .unwrap_or(0),
        )
    }
    pub fn shade(&mut self, t: Terrain, e: &Edits, k: Key, y: i32, tile: &Tile, v: &mut [Vertex]) {
        if v.is_empty() {
            return;
        }
        self.fill(t, e, k, y);
        let [a, b] = k.map(|x| x * 16);
        let tops = ceilings::<{ cfg!(feature = "lamp-roofs") }>(t, e, k, tile);
        for vert in v {
            let [x, y, z] = vert.xyz.map(|q| q as i32);
            let p = ((z + 1) * 18 + x + 1) as usize;
            let ceiling = tops[p].min(tops[p - 1]).min(tops[p - 18]).min(tops[p - 19]) as i32;
            let ambient = if y + 1 < ceiling { 6 } else { 16 };
            let mut lamp = 0;
            if !self.values.is_empty() {
                let j = self.index([x + a, y, z + b]).unwrap();
                for i in [j, j - 1, j - 32, j - 33] {
                    lamp = lamp
                        .max(self.values[i] & 15)
                        .max(self.values[i - 1024] & 15);
                }
            }
            if ambient == 16 && lamp == 0 {
                continue;
            }
            let c = vert.color as u32;
            let gain = ambient.max(lamp as u32);
            let light = lamp as u32;
            let base = (c & 31) * gain / 16;
            let red = (base + light).min(31);
            let green = (((c >> 5) & 63) * gain / 16 + light).min(63);
            let blue = ((c >> 11) * gain / 16 + light / 4).min(31);
            #[cfg(feature = "warm-tone")]
            let (red, green, blue) = if t.lava_light {
                let toned = warm_red(base, light);
                #[cfg(feature = "warm-hue")]
                let (green, blue) = scale_highlight(red, toned, green, blue);
                (toned, green, blue)
            } else {
                (red, green, blue)
            };
            vert.color = (red | (green << 5) | (blue << 11)) as u16;
        }
    }
}
#[cfg(feature = "warm-tone")]
#[test]
fn bright_reds_keep_material_contrast_without_changing_the_light_field() {
    // Both skylight gains and every possible RGB565 red and lamp level.
    for ambient in [6, 16] {
        for surface in 0..32 {
            let mut previous = 0;
            for light in 0..=15 {
                let base = surface * ambient.max(light) / 16;
                let red = warm_red(base, light);
                assert!((base..=(base + light).min(31)).contains(&red));
                assert!(red >= previous);
                if base + light <= 24 || light == 0 {
                    assert_eq!(red, base + light);
                }
                if base != 31 {
                    assert!(red < 31);
                }
                previous = red;
            }
        }
    }
    let mut t = Terrain::islands(7);
    let mut tile = Tile::default();
    tile.generate(t, 0, 0);
    let mut field = Field::default();
    let mut e = Edits::default();
    let shade = |field: &mut Field, t, edits: &Edits| {
        let mut vertex = Vertex {
            uv: [0; 2],
            color: 0x8414,
            xyz: [0, 90, 3],
            pad: 0,
        };
        field.shade(
            t,
            edits,
            [0, 0],
            80,
            &tile,
            core::slice::from_mut(&mut vertex),
        );
        vertex.color
    };
    for source in [PEARL, crate::fluid::LAVA, crate::fluid::MOLTEN] {
        assert!(e.set(t, [-1, 90, 3], source));
        t.lava_light = false;
        let classic = shade(&mut field, t, &e);
        t.lava_light = true;
        let level = |f: &mut Field| f.amount(t, &e, [0, 90, 3], DAY / 2);
        assert_eq!(level(&mut field), 13);
        let toned = shade(&mut field, t, &e);
        assert_eq!(toned & 31, warm_red(20, 15) as u16);
        assert_eq!(level(&mut field), 13);
        if source == PEARL {
            assert_eq!(classic & 31, 31);
            #[cfg(not(feature = "warm-hue"))]
            assert_eq!(toned & !31, classic & !31);
            #[cfg(feature = "warm-hue")]
            assert_eq!((toned >> 5 & 63, toned >> 11), (47 * 27 / 31, 19 * 27 / 31));
        } else {
            assert_eq!(classic, 0x8414);
        }
        assert!(e.set(t, [-1, 90, 3], 0));
        assert_eq!(shade(&mut field, t, &e), 0x8414);
    }
}

#[test]
fn roof_occlusion_and_seam_removal() {
    let t = Terrain::islands(7);
    let mut e = Edits::default();
    let mut light = Field::default();
    let target = [16, 90, 0];
    assert_eq!(light.amount(t, &e, target, 0), 15);
    assert_eq!(light.amount(t, &e, target, DAY / 2), 2);
    assert!(e.set(t, [16, 92, 0], 3));
    assert_eq!(light.amount(t, &e, target, 0), 0);
    assert!(e.set(t, [14, 90, 0], PEARL));
    assert_eq!(light.amount(t, &e, target, 0), 11);
    assert!(e.set(t, [15, 90, 0], 3));
    assert_eq!(light.amount(t, &e, target, 0), 7);
    assert!(e.set(t, [14, 90, 0], 0));
    assert_eq!(light.amount(t, &e, target, 0), 0);
    assert!(e.set(t, [16, 92, 0], 0));
    assert_eq!(light.amount(t, &e, target, 0), 15);
}

#[test]
fn lava_and_molten_streams_share_the_seven_step_flood() {
    use crate::fluid::{LAVA, MOLTEN};
    let t = Terrain::islands(7);
    let mut edits = Edits::default();
    let mut light = Field::default();
    let level = |v| if cfg!(feature = "lava-light") { v } else { 0 };
    for x in -1..=7 {
        assert!(edits.set(t, [x, 84, -1], 3));
    }
    // The sample crosses a chunk boundary and a vertical section boundary.
    for material in [LAVA, MOLTEN] {
        assert!(edits.set(t, [-1, 79, -1], material));
        for x in -1..=6 {
            assert_eq!(
                light.amount(t, &edits, [x, 80, -1], 0),
                level(15u8.saturating_sub(2 * (x + 2) as u8))
            );
        }
        assert!(edits.set(t, [-1, 79, -1], 12));
        assert_eq!(light.amount(t, &edits, [0, 80, -1], 0), 0);
    }
}

#[test]
fn cached_lighting_matches_every_cell_across_seams_and_seed_changes() {
    let mut direct = Field::default();
    let mut cached = Field::default();
    for t in [
        Terrain::islands(7),
        Terrain::classic(7),
        Terrain::islands(130),
    ] {
        let mut edits = Edits::default();
        for x in -8..8 {
            for z in -8..8 {
                for y in [1, 16, 31, 47, 88] {
                    let cell = [x, y, z];
                    let m = match (x * 13 + z * 5 + y) & 15 {
                        0 => PEARL,
                        1 => 3,
                        2 => 5,
                        3 => 62,
                        4 => 0,
                        5 => crate::fluid::LAVA,
                        6 => crate::fluid::MOLTEN,
                        _ => continue,
                    };
                    edits.set(t, cell, m);
                }
            }
        }
        for k in [[-1, -1], [-1, 0], [0, 0], [0, -1], [2, 0]] {
            for y in (0..HEIGHT).step_by(16) {
                direct.propagate::<false, false>(t, &edits, k, y);
                cached.propagate::<true, false>(t, &edits, k, y);
                assert_eq!(cached.values, direct.values);
                assert_eq!(cached.todo, direct.todo);
                assert_eq!(cached.base, direct.base);
                cached.propagate::<true, true>(t, &edits, k, y);
                assert!(cached
                    .values
                    .iter()
                    .map(|v| v & 15)
                    .eq(direct.values.iter().copied()));
                assert_eq!(cached.todo, direct.todo);
            }
        }
    }
    assert_eq!(cached.columns.capacity(), 1024);
}

#[test]
fn merged_roofs_match_removing_crests_trees_and_tall_builds() {
    let mut tile = Tile::default();
    for t in [
        Terrain::classic(7),
        Terrain::islands(7),
        Terrain::islands(8111),
    ] {
        for k in [[0, 0], [-1, -1], [-1, 2], [7, -4]] {
            let [a, b] = k.map(|x| x * 16);
            tile.generate(t, a, b);
            let mut edits = Edits::default();
            for x in -2..=17 {
                for z in -2..=17 {
                    let col = t.column(x + a, z + b);
                    let n = (x + 3 * z).rem_euclid(6);
                    for y in col.crest() - n..=col.crest() {
                        edits.set(t, [x + a, y, z + b], 0);
                    }
                    if n % 2 == 0 {
                        edits.set(t, [x + a, 70 + n, z + b], 3);
                        edits.set(t, [x + a, 95, z + b], PEARL);
                    }
                    if n > 3 {
                        edits.set(t, [x + a, 95, z + b], 0);
                    }
                }
            }
            assert_eq!(
                ceilings::<true>(t, &edits, k, &tile),
                ceilings::<false>(t, &edits, k, &tile)
            );
        }
    }
}

#[test]
fn flood_steps_never_wrap_on_the_halo() {
    let field = Field::default();
    for p in 0usize..32768 {
        let x = (p & 31) as i32;
        let z = (p >> 5 & 31) as i32;
        let y = (p >> 10) as i32;
        let cells = [
            [x - 1, y, z],
            [x + 1, y, z],
            [x, y - 1, z],
            [x, y + 1, z],
            [x, y, z - 1],
            [x, y, z + 1],
        ];
        assert_eq!(
            Field::adjacent(p),
            cells.map(|cell| field.index(cell).unwrap_or(p))
        );
    }
}

#[test]
fn retained_columns_do_not_keep_lamps_or_edit_overrides() {
    let mut cache = Field::default();
    let mut reference = Field::default();
    for (t, k) in [
        (Terrain::islands(7), [-1, 0]),
        (Terrain::islands(130), [-1, 0]),
        (Terrain::classic(130), [-1, 0]),
        (Terrain::classic(130), [0, 0]),
    ] {
        let mut edits = Edits::default();
        let x = k[0] * 16 + 7;
        for m in [PEARL, 3, 5, 0, PEARL, 0] {
            edits.set(t, [x, 31, 1], PEARL);
            edits.set(t, [x, 32, 1], m);
            for y in [16, 32, 80] {
                cache.propagate::<true, true>(t, &edits, k, y);
                reference.propagate::<false, false>(t, &edits, k, y);
                assert_eq!(cache.todo, reference.todo);
                assert!(cache
                    .values
                    .iter()
                    .map(|v| v & 15)
                    .eq(reference.values.iter().copied()));
            }
        }
    }
}
