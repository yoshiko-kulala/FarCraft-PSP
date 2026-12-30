//! Interior faces at a submerged camera. Ordinary terrain exposes only cells
//! next to air. Cache the missing contacts of the local connected pool.
use super::{clip, Mat, Near, MAX_VERTICES};
use crate::{
    edit::Cell,
    fluid::{hot, liquid},
    meshing::Face,
    play::{Game, Local},
    simulation::Blocks,
    terrain::{Terrain, HEIGHT},
    voxel,
};
use alloc::vec::Vec;
use core::array::from_fn;

const R: i32 = 8;
const VERTICAL: i32 = 4;
const SIDE: usize = (R as usize * 2) + 1;
const LEVELS: usize = (VERTICAL as usize * 2) + 1;
const CELLS: usize = SIDE * LEVELS * SIDE;
const ORIGIN: i32 = R + 1;

#[derive(Default)]
pub struct Pool {
    key: Option<(Terrain, Cell)>,
    origin: Cell,
    near_floor: bool,
    open_water: bool,
    // Kind at the eye and top of a bounded, contiguous column of that fluid.
    column: Option<(u8, i32)>,
    faces: Vec<Face>,
}

impl Pool {
    // A solid ceiling can be just 19 cm from the eye. The projection and
    // the local wall clipper must both keep oblique rays at that distance.
    const NEAR: f32 = 0.10;
    pub fn projection_near(&self) -> f32 {
        if self.faces.is_empty() {
            0.30
        } else {
            Self::NEAR
        }
    }

    /// Top and bottom ABGR for the screen layer. Use sub-cell eye height
    /// even if no new cells were sampled. Cap attenuation at four metres.
    pub fn tint(&self, eye_y: f32) -> Option<[u32; 2]> {
        let (kind, top) = self.column?;
        let depth = (top as f32 - eye_y).clamp(0., 4.);
        let extra = (depth * 13.) as u32;
        let pair = if hot(kind) {
            [0x760c58ef, 0x981128bb]
        } else {
            [0x36c39412, 0x68713f06]
        };
        Some(pair.map(|c| c + (extra << 24)))
    }

    /// Run before the frame drains dirty sections. A camera turn changes
    /// the projection but not which sides are exposed to the pool.
    pub fn refresh(&mut self, g: &Game, base: [i32; 2], eye: [f32; 3]) {
        let offset = [base[0] * 16, 0, base[1] * 16];
        let center: Cell = from_fn(|i| offset[i] + libm::floorf(eye[i]) as i32);
        // The rider view can rebase without changing its absolute cell.
        self.origin[0] = center[0] - offset[0] - ORIGIN;
        self.origin[2] = center[2] - offset[2] - ORIGIN;
        let key = (g.terrain, center);
        let near_floor = eye[1] - center[1] as f32 <= 0.30;
        if self.key == Some(key)
            && g.pending.is_empty()
            && (self.column.is_some() || self.near_floor == near_floor)
        {
            return;
        }
        self.key = Some(key);
        self.near_floor = near_floor;
        self.origin[1] = center[1] - ORIGIN;
        self.faces.clear();
        self.column = None;
        if !(1..=HEIGHT).contains(&center[1]) {
            return;
        }
        let blocks = Local {
            terrain: g.terrain,
            tile: &g.tile,
            edits: &g.edits,
            origin: g.origin,
        };
        let [x, y, z] = center;
        let kind = if y < HEIGHT { blocks.block(x, y, z) } else { 0 };
        if !liquid(kind) {
            // At the first dry frame the near plane can still cut through
            // the top face. Keep the submerged walls behind that opening
            // until the eye clears the surface. No tint above the water.
            if kind == 0 && near_floor && y > 1 && liquid(blocks.block(x, y - 1, z)) {
                self.origin[1] -= 1;
                self.collect(&blocks, [x, y - 1, z]);
            }
            return;
        }
        let mut top = y + 1;
        while top < HEIGHT && top <= y + 4 {
            let above = blocks.block(x, top, z);
            if !liquid(above) || hot(above) != hot(kind) {
                break;
            }
            top += 1;
        }
        self.column = Some((kind, top));
        self.collect(&blocks, center);
    }

    fn collect(&mut self, blocks: &Local<'_>, center: Cell) {
        // A pool can cross the collision tile. Evaluate each external
        // terrain column at most once during this traversal.
        let mut apron = [None; (SIDE + 2) * (SIDE + 2)];
        self.flood(
            |p @ [x, y, z]| {
                let (a, b) = (x - blocks.origin[0], z - blocks.origin[1]);
                if (-1..=16).contains(&a) && (-1..=16).contains(&b) {
                    return blocks.block(x, y, z);
                }
                let k = (x - center[0] + ORIGIN) as usize
                    + (z - center[2] + ORIGIN) as usize * (SIDE + 2);
                blocks.edits.get(p).unwrap_or_else(|| {
                    apron[k]
                        .get_or_insert_with(|| blocks.terrain.column(x, z))
                        .block(y)
                })
            },
            center,
        );
        self.open_water = self.faces.iter().any(|f| liquid(f.material));
        if self.open_water {
            self.merge_runs();
        }
    }

    // Adjacent floor tiles and the vertical outline of a wide pool
    // can share a strip. Split the run at every change of material.
    fn merge_runs(&mut self) {
        self.faces.sort_unstable_by_key(|f| {
            let [x, y, z] = f.origin;
            let (fixed, along) = if f.dir >= 4 { (z, x) } else { (x, z) };
            (f.dir, y, fixed, f.material, along)
        });
        let mut n = 0;
        for i in 0..self.faces.len() {
            let f = self.faces[i];
            if n != 0 {
                let prev = &mut self.faces[n - 1];
                let mut next = prev.origin;
                let len = if f.dir < 2 {
                    &mut prev.height
                } else {
                    &mut prev.width
                };
                next[if f.dir >= 4 { 0 } else { 2 }] += *len;
                if prev.dir == f.dir && prev.material == f.material && next == f.origin && *len < 4
                {
                    *len += 1;
                    continue;
                }
            }
            self.faces[n] = f;
            n += 1;
        }
        self.faces.truncate(n);
    }

    #[inline(never)]
    fn flood(&mut self, mut sample: impl FnMut(Cell) -> u8, center: Cell) {
        // Only connected fluid cells are queued. A solid cell can contribute
        // multiple different sides, each reached from its unique liquid neighbour.
        let mut queue = [0u16; CELLS];
        let mut seen = [0u32; CELLS.div_ceil(32)];
        let start = CELLS / 2;
        seen[start / 32] |= 1 << (start % 32);
        queue[0] = start as u16;
        let (mut read, mut len) = (0, 1);
        while read < len {
            let k = queue[read] as usize;
            read += 1;
            let p = [
                (k % SIDE) as i32 - R,
                ((k / SIDE) % LEVELS) as i32 - VERTICAL,
                (k / (SIDE * LEVELS)) as i32 - R,
            ];
            for axis in 0..3 {
                for step in [-1, 1] {
                    let mut q = p;
                    q[axis] += step;
                    let inside = q[axis].abs() <= if axis == 1 { VERTICAL } else { R };
                    let idx = if inside {
                        let stride = [1, SIDE, SIDE * LEVELS][axis];
                        let n = if step < 0 { k - stride } else { k + stride };
                        if seen[n / 32] & (1 << (n % 32)) != 0 {
                            continue;
                        }
                        n
                    } else {
                        0
                    };
                    let [x, y, z] = from_fn(|i| center[i] + q[i]);
                    if !(0..HEIGHT).contains(&y) {
                        continue;
                    }
                    let id = sample([x, y, z]);
                    if inside && liquid(id) {
                        seen[idx / 32] |= 1 << (idx % 32);
                        queue[len] = idx as u16;
                        len += 1;
                    } else if id != 0
                        && id != crate::motion::OPEN
                        && !hot(id)
                        && p[axis] * step >= 0
                    {
                        // A ray leaving the local volume through more water
                        // must see deep water, never the far side of the island.
                        // Air openings and exposed banks remain unchanged.
                        self.faces.push(Face {
                            origin: q.map(|v| (v + ORIGIN) as u8),
                            dir: axis as u8 * 2 + u8::from(step < 0),
                            width: 1,
                            height: 1,
                            material: id,
                        });
                    }
                }
            }
        }
    }

    /// Append in camera space to the near-clipping buffer before writeback.
    /// All cached faces are CPU data. No display list points into the cache.
    pub fn submit(&self, out: &mut Vec<Near>, view: &Mat) -> usize {
        let mut visible = 0;
        for f in &self.faces {
            // Five half-space cuts can expand a quad into at most nine corners.
            if out.len() + 21 > MAX_VERTICES {
                break;
            }
            let mut points = [Near::default(); 10];
            let corners = f.corners();
            let (row, _) = voxel::surface(f.material, f.dir);
            let color = voxel::shade(f.material, f.dir);
            let mut all = 31u32;
            for (i, j) in [0, 1, 3, 2].into_iter().enumerate() {
                let [x, y, z] = from_fn(|a| (self.origin[a] + corners[j][a] as i32) as f32);
                let xyz =
                    from_fn(|a| view[0][a] * x + view[1][a] * y + view[2][a] * z + view[3][a]);
                let (mut u, mut v) = ((j & 1) as u8, (j >> 1) as u8);
                if matches!(f.dir, 1 | 4) || (f.dir == 2 && f.width > 1) {
                    core::mem::swap(&mut u, &mut v);
                }
                let depth = (ORIGIN + 1 - corners[j][1] as i32).clamp(0, 5) as u32;
                let water = 0xffbf9051 - depth * 0x00120f0b;
                let (color, uv) = if liquid(f.material) {
                    // A constant bright texel in the water band.
                    (water, [1.5 / 128., 65.5 / 128.])
                } else {
                    (
                        if self.open_water {
                            attenuate(color, water, xyz)
                        } else {
                            color
                        },
                        [
                            u as f32 * f.width.max(f.height) as f32 / 16.,
                            (row + 8 * (1 - v)) as f32 / 128.,
                        ],
                    )
                };
                points[i] = Near { xyz, color, uv };
                for (bit, d) in points[i].distances(Self::NEAR).iter().enumerate() {
                    if *d >= 0. {
                        all &= !(1 << bit);
                    }
                }
            }
            if all != 0 {
                continue;
            }
            let before = out.len();
            clip::<false>(points, out, Self::NEAR);
            visible += usize::from(out.len() != before);
        }
        visible
    }
}

// A longer path through water absorbs the bed's colour. Measure
// distance in camera space so rebasing and turning do not move the band.
// Leave a small amount of texture even at the limit of the traversal.
fn attenuate(color: u32, water: u32, [x, y, z]: [f32; 3]) -> u32 {
    let d2 = x * x + y * y + z * z;
    if d2 <= 4. {
        return color;
    }
    let t = ((d2 - 4.) * 6.).min(256.) as u32;
    let mix = |mask: u32| (((color & mask) * (256 - t) + (water & mask) * t) >> 8) & mask;
    0xff000000u32 | mix(0xff00ff) | mix(0xff00)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        camera,
        fluid::{LAVA, MOLTEN, STREAM, WATER},
    };
    fn tank() -> (Game, [i32; 2], [f32; 3]) {
        let mut g = Game::new(Terrain::islands(7));
        for y in 81..=82 {
            for [dx, _, dz] in crate::inventory::DIRECTIONS {
                assert!(g.replace([-1 + dx, y, -1 + dz], 3, 0));
            }
            assert!(g.replace([-1, y, -1], WATER, 0));
        }
        assert!(g.replace([-1, 80, -1], 3, 0));
        (g, [-1, -1], [15.5, 82.59, 15.5])
    }
    #[test]
    fn tint_tracks_the_eye_edits_and_surface_even_without_a_wall() {
        let (mut g, base, mut eye) = tank();
        let mut pool = Pool::default();
        eye[1] = 81.1;
        pool.refresh(&g, base, eye);
        let deep = pool.tint(eye[1]).unwrap();
        assert_eq!(pool.column, Some((WATER, 83)));
        g.pending.clear();
        eye[1] = 81.9;
        pool.refresh(&g, base, eye);
        let raised = pool.tint(eye[1]).unwrap();
        assert!(raised[0] >> 24 < deep[0] >> 24);
        assert!(raised[1] >> 24 < deep[1] >> 24);
        assert!(g.replace([-1, 82, -1], STREAM, 0));
        pool.refresh(&g, base, eye);
        assert_eq!(pool.tint(eye[1]), Some(raised));
        assert!(g.replace([-1, 82, -1], MOLTEN, 0));
        pool.refresh(&g, base, eye);
        assert_eq!(pool.column, Some((WATER, 82)));
        eye[1] = 82.1;
        pool.refresh(&g, base, eye);
        let lava = pool.tint(eye[1]).unwrap();
        assert!(lava[0] & 255 > (lava[0] >> 16) & 255);
        assert!(raised[0] & 255 < (raised[0] >> 16) & 255);
        g.pending.clear();
        eye[1] = 83.;
        pool.refresh(&g, base, eye);
        assert_eq!(pool.tint(eye[1]), None);
        for y in 89..HEIGHT {
            assert!(g.replace([8, y, 8], LAVA, 0));
        }
        for y in [89., 90., 95.9] {
            pool.refresh(&g, [0, 0], [8.5, y, 8.5]);
            assert!(pool.faces.is_empty());
            assert_eq!(pool.column, Some((LAVA, (y as i32 + 5).min(HEIGHT))));
            assert!(pool.tint(y).is_some());
        }
        pool.refresh(&g, [0, 0], [8.5, HEIGHT as f32, 8.5]);
        assert_eq!(pool.tint(HEIGHT as f32), None);
    }

    #[test]
    fn waterline_keeps_the_inside_wall_but_clears_the_tint() {
        let (mut g, base, mut eye) = tank();
        let mut pool = Pool::default();
        pool.refresh(&g, base, eye);
        g.pending.clear();
        for y in [83., 83.05, 83.29, 83.8, 83.02] {
            eye[1] = y;
            pool.refresh(&g, base, eye);
            assert_eq!(pool.tint(y), None);
            if y > 83.5 {
                assert!(pool.faces.is_empty());
                continue;
            }
            assert_eq!(pool.faces.len(), 9);
            for (origin, z) in [(base, 15.5), ([-1, 0], -0.5)] {
                eye[2] = z;
                pool.refresh(&g, origin, eye);
                let mut near = Vec::new();
                assert!(pool.submit(&mut near, &camera::view(eye, 0., 0.)) > 0);
                assert!(near.iter().all(|p| p.xyz[1] <= 83. - y + 0.0001));
            }
            eye[2] = 15.5;
        }
        assert!(g.replace([-1, 82, -1], 0, 0));
        pool.refresh(&g, base, eye);
        assert!(pool.faces.is_empty());
    }

    #[test]
    fn inside_pool_sees_four_walls_and_a_floor_across_negative_edges() {
        let (mut g, base, eye) = tank();
        let mut p = Pool::default();
        p.refresh(&g, base, eye);
        assert_eq!(p.faces.len(), 9);
        assert!(p.faces.iter().all(|f| f.material == 3));
        g.pending.clear();
        for yaw in [0., 1.57, 3.14, -1.57] {
            p.refresh(&g, base, eye);
            let mut v = Vec::new();
            assert!(p.submit(&mut v, &camera::view(eye, yaw, -0.1)) > 0);
            assert!(!v.is_empty() && v.len() % 3 == 0);
            assert!(v
                .iter()
                .all(|a| a.distances(p.projection_near()).iter().all(|d| *d >= -1e-4)));
            assert!(v.iter().all(|a| a.xyz[2] < -p.projection_near() + 1e-5));
        }
        let mut v = alloc::vec![Near::default();MAX_VERTICES-3];
        assert_eq!(p.submit(&mut v, &camera::view(eye, 0., 0.)), 0);
        assert_eq!(v.len(), MAX_VERTICES - 3);
        // Same eye, edited wall and fluid. Never add a face against air.
        assert!(g.replace([0, 82, -1], 0, 0));
        p.refresh(&g, base, eye);
        assert_eq!(p.faces.len(), 8);
        for kind in [STREAM, LAVA, MOLTEN, WATER] {
            assert!(g.replace([-1, 82, -1], kind, 0));
            p.refresh(&g, base, eye);
            assert_eq!(p.faces.len(), 8);
        }
        assert!(g.replace([-1, 82, -1], 0, 0));
        p.refresh(&g, base, eye);
        assert!(p.faces.is_empty());
        assert_eq!(p.projection_near(), 0.30);
        assert_eq!(p.submit(&mut Vec::new(), &camera::view(eye, 0., 0.)), 0);
    }
    #[test]
    fn wall_is_visible_even_at_collision_distance_and_after_rebasing() {
        let (mut g, base, mut eye) = tank();
        eye[2] = 15.0 + crate::simulation::RADIUS + 0.001;
        let mut p = Pool::default();
        for (anchor, z) in [(base, eye[2]), ([-1, 0], eye[2] - 16.)] {
            eye[2] = z;
            p.refresh(&g, anchor, eye);
            g.pending.clear();
            let mut v = Vec::new();
            p.submit(&mut v, &camera::view(eye, 0., 0.));
            // The front wall has constant depth. A side wall must not be
            // mistaken for the two triangles that cover the crosshair.
            let front = v
                .chunks_exact(3)
                .filter(|tri| tri.iter().all(|a| (a.xyz[2] + 0.286).abs() < 0.0001));
            assert!(front.count() >= 2);
        }
    }
    #[test]
    fn open_water_attenuation_depends_on_range_and_preserves_float_origin() {
        let rock = 0xffb8a47a;
        let water = 0xff753511;
        assert_eq!(attenuate(rock, water, [0., 0., -2.]), rock);
        assert_eq!(attenuate(rock, water, [0., 8., 0.]), water);
        let mid = attenuate(rock, water, [3., 0., -4.]);
        assert_eq!(attenuate(rock, water, [0., 0., -5.]), mid);
        for k in [0, 8, 16] {
            let channel = |v: u32| (v >> k) & 255u32;
            assert!(channel(water) < channel(mid) && channel(mid) < channel(rock));
        }
    }

    #[test]
    fn shallow_sea_does_not_end_after_four_blocks() {
        // The player swims north across the negative Z chunk boundary.
        let g = Game::new(Terrain::islands(7));
        let mut p = Pool::default();
        let eye = [3.5, 22.59, 10.1];
        p.refresh(&g, [2, -2], eye);
        let mut out = Vec::new();
        p.submit(&mut out, &camera::view(eye, 0., 0.));
        // A horizontal ray must hit the distant water, and a ray
        // reaching the seabed six metres out must see the actual sand.
        for (slope, bed) in [(0., false), (-1.59 / 6., true)] {
            let mut depth = f32::INFINITY;
            for t in out.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|v| v.xyz);
                let edge = |u: [f32; 3], v: [f32; 3]| {
                    u[0] * (v[1] + slope * v[2]) - v[0] * (u[1] + slope * u[2])
                };
                let weights = [edge(b, c), edge(c, a), edge(a, b)];
                let area = weights.iter().sum::<f32>();
                if area.abs() > 1e-5 && weights.iter().all(|w| *w / area >= -1e-5) {
                    let z = -(a[2] * weights[0] + b[2] * weights[1] + c[2] * weights[2]) / area;
                    depth = depth.min(z);
                }
            }
            if bed {
                assert!((depth - 6.).abs() < 0.001, "floor depth {depth}");
            } else {
                assert!((8.0..=9.01).contains(&depth), "open water depth {depth}");
            }
        }
    }

    #[test]
    fn merged_strips_cover_the_exact_cells_in_all_six_directions() {
        let mut p = Pool::default();
        for dir in 0..6 {
            for row in 1..=3 {
                for i in (1..=17).rev().filter(|&v| v != 9) {
                    p.faces.push(Face {
                        origin: if dir >= 4 { [i, row, 2] } else { [2, row, i] },
                        dir,
                        width: 1,
                        height: 1,
                        material: if i <= 6 { WATER } else { 4 },
                    });
                }
            }
        }
        let mut expected = p.faces.clone();
        p.merge_runs();
        assert!(p.faces.len() < expected.len());
        let mut actual = Vec::new();
        for f in &p.faces {
            let axis = (f.dir / 2) as usize;
            for i in 0..f.width {
                for j in 0..f.height {
                    let mut unit = Face {
                        width: 1,
                        height: 1,
                        ..*f
                    };
                    unit.origin[(axis + 1) % 3] += i;
                    unit.origin[(axis + 2) % 3] += j;
                    actual.push(unit);
                }
            }
        }
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(expected, actual);
    }

    #[test]
    fn full_pool_never_overruns_queue_or_reads_beyond_one_apron() {
        struct Sea;
        impl Blocks for Sea {
            fn block(&self, x: i32, y: i32, z: i32) -> u8 {
                let d = x.abs().max(z.abs());
                assert!(d <= R + 1 && (y - 44).abs() <= VERTICAL + 1);
                if d <= R && (y - 44).abs() <= VERTICAL {
                    WATER
                } else {
                    3
                }
            }
        }
        let mut p = Pool::default();
        p.flood(|[x, y, z]| Sea.block(x, y, z), [0, 44, 0]);
        assert_eq!(p.faces.len(), 2 * SIDE * SIDE + 4 * LEVELS * SIDE);
        p.faces.sort_unstable();
        p.faces.dedup();
        assert_eq!(p.faces.len(), 2 * SIDE * SIDE + 4 * LEVELS * SIDE);
    }
}
