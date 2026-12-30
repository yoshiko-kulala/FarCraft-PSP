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

const R: i32 = 4;
const SIDE: usize = (R as usize * 2) + 1;
const CELLS: usize = SIDE * SIDE * SIDE;
const ORIGIN: i32 = R + 1;

#[derive(Default)]
pub struct Pool {
    key: Option<(Terrain, Cell)>,
    origin: Cell,
    near_floor: bool,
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
                self.flood(&blocks, [x, y - 1, z]);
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
        self.flood(&blocks, center);
    }

    #[inline(never)]
    fn flood(&mut self, blocks: &impl Blocks, center: Cell) {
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
            let p = [k % SIDE, (k / SIDE) % SIDE, k / (SIDE * SIDE)].map(|i| i as i32 - R);
            for axis in 0..3 {
                for step in [-1, 1] {
                    let mut q = p;
                    q[axis] += step;
                    let inside = q[axis].abs() <= R;
                    let idx = if inside {
                        let stride = [1, SIDE, SIDE * SIDE][axis];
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
                    let id = blocks.block(x, y, z);
                    if liquid(id) {
                        if inside {
                            seen[idx / 32] |= 1 << (idx % 32);
                            queue[len] = idx as u16;
                            len += 1;
                        }
                    } else if id != 0 && id != crate::motion::OPEN && p[axis] * step >= 0 {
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
                if matches!(f.dir, 1 | 4) {
                    core::mem::swap(&mut u, &mut v);
                }
                points[i] = Near {
                    xyz,
                    color,
                    uv: [u as f32 / 16., (row + 8 * (1 - v)) as f32 / 128.],
                };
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
    fn full_pool_never_overruns_queue_or_reads_beyond_one_apron() {
        struct Sea;
        impl Blocks for Sea {
            fn block(&self, x: i32, y: i32, z: i32) -> u8 {
                let d = x.abs().max((y - 44).abs()).max(z.abs());
                assert!(d <= R + 1);
                if d <= R {
                    WATER
                } else {
                    3
                }
            }
        }
        let mut p = Pool::default();
        p.flood(&Sea, [0, 44, 0]);
        assert_eq!(p.faces.len(), 6 * SIDE * SIDE);
        p.faces.sort_unstable();
        p.faces.dedup();
        assert_eq!(p.faces.len(), 6 * SIDE * SIDE);
    }
}
