//! Scroll only a uniformly fed stream. Keep the original greedy rectangle
//! when its cells disagree or the upstream pressure is missing.
use super::Vertex;
use crate::{
    dynamics::{above, plus, Node, Sim},
    edit::Cell,
    fluid::{hot, strength, MOLTEN},
    inventory::DIRECTIONS,
    stream::Key,
};

// Two extra submissions per replacement at most. Each private copy uses
// 32 bytes in this frame's command list, never the resident mesh.
pub const LIMIT: usize = 16;

/// Rule out small regions without any molten nodes before walking their
/// vertices. In dense regions skip the precheck, never truncate the search.
pub fn candidate(region: &crate::dynamics::Region) -> bool {
    region.nodes.len() > 64 || region.nodes.values().any(|node| node.kind == MOLTEN)
}

pub enum Span<'a> {
    Resident(&'a [Vertex]),
    Moving([Vertex; 4]),
}

fn inlet(sim: &Sim, p: Cell, node: Node) -> Option<u8> {
    // A delayed removal can leave an old face in the node.
    let [dx, _, dz] = *DIRECTIONS.get(node.face as usize)?;
    let supply = sim.node(plus(p, [-dx, 0, -dz]))?;
    (hot(supply.kind) && strength(supply) == node.level + 1).then_some(node.face)
}

#[cfg(feature = "molten-falls")]
fn heading(sim: &Sim, p: Cell, node: Node) -> Option<u8> {
    let incoming = inlet(sim, p, node)?;
    // At a corner the incoming face points into the bank. Take the
    // unique downstream step only if that cell is actually fed from p.
    let mut outlet = None;
    if node.level > 1 {
        for (face, d) in DIRECTIONS.into_iter().enumerate() {
            let q = plus(p, d);
            if sim.node(q).is_some_and(|n| {
                n.kind == MOLTEN && n.level == node.level - 1 && n.face == face as u8
            }) && !sim.node(above(q)).is_some_and(|n| hot(n.kind))
            {
                if outlet.is_some() {
                    return None;
                }
                outlet = Some(face as u8);
            }
        }
    }
    Some(outlet.unwrap_or(incoming))
}

#[cfg(feature = "molten-falls")]
fn falling(sim: &Sim, [x, z]: Key, phase: i32, quad: &[Vertex; 4]) -> Option<[Vertex; 4]> {
    let [a, low, b] = quad[0].xyz;
    let [c, top, d] = quad[3].xyz;
    // Only single-column sides. The first edge follows the vertex
    // winding of Face::corners, so it also tells us the owning cell.
    let [i, j, _] = quad[1].xyz;
    let (ix, iz) = match (c - a, d - b) {
        (0, 1) => (a - i8::from(j != low), b),
        (1, 0) => (a, b - i8::from(i != a)),
        _ => return None,
    };
    let mut p = [
        16 * x + i32::from(ix),
        i32::from(low),
        16 * z + i32::from(iz),
    ];
    let first = sim.node(p)?;
    if first.kind != MOLTEN || !(1..=4).contains(&first.level) {
        return None;
    }
    // Verify the full visible side and trace its head even when the
    // mesh ends at a section boundary. Bound the work for deep shafts.
    let mut fed = false;
    for rise in 0..8 {
        let next = above(p);
        let supply = sim.node(next);
        if supply
            .is_some_and(|n| n.kind == MOLTEN && n.level == first.level && n.face == first.face)
        {
            p = next;
            continue;
        }
        if next[1] < i32::from(top) {
            return None;
        }
        fed = if let Some(n) = supply.filter(|n| hot(n.kind)) {
            n.kind == crate::fluid::LAVA && strength(n) == first.level
        } else {
            // A lone horizontal cell on a bank has no downward flow.
            let below = crate::dynamics::below(p);
            (rise > 0
                || sim.node(below).is_some_and(|n| {
                    n.kind == MOLTEN && n.level == first.level && n.face == first.face
                }))
                && inlet(sim, p, first).is_some()
        };
        break;
    }
    if !fed {
        return None;
    }
    let origin = (-8 * i32::from(top) - phase).rem_euclid(32) as u8;
    let row = crate::voxel::surface(MOLTEN, 3).0;
    let mut result = *quad;
    for v in &mut result {
        let [i, y, k] = v.xyz;
        v.uv = [
            origin + 8 * (top - y) as u8,
            row + 8 * (i - a + k - b) as u8,
        ];
    }
    Some(result)
}

fn scroll(sim: &Sim, [x, z]: Key, phase: i32, quad: &[Vertex; 4]) -> Option<[Vertex; 4]> {
    let [a, y, b] = quad[0].xyz;
    let [c, top, d] = quad[3].xyz;
    if quad[0].pad != MOLTEN {
        return None;
    }
    #[cfg(feature = "molten-falls")]
    if top > y {
        return falling(sim, [x, z], phase, quad);
    }
    if y != top || quad[1].xyz[0] != a || c <= a || d <= b || c - a > 8 || d - b > 8 {
        return None;
    }
    let mut direction = None;
    for i in a..c {
        for j in b..d {
            let p = [16 * x + i as i32, y as i32 - 1, 16 * z + j as i32];
            let node = sim.node(p)?;
            if node.kind != MOLTEN
                || !(1..=3).contains(&node.level)
                || sim.node(above(p)).is_some_and(|v| hot(v.kind))
            {
                return None;
            }
            #[cfg(feature = "molten-falls")]
            let next = heading(sim, p, node)?;
            #[cfg(not(feature = "molten-falls"))]
            let next = inlet(sim, p, node)?;
            if direction.is_some_and(|face| face != next) {
                return None;
            }
            direction = Some(next);
        }
    }
    let [dx, _, dz] = DIRECTIONS[direction? as usize];
    // The 32 texel wrap divides a 16 m chunk exactly. Keep an unwrapped
    // difference within the face, even if it crosses texel 31.
    let along = |i: i8, j: i8| 8 * (dx * i as i32 + dz * j as i32);
    let start = along(a, b).min(along(c, d));
    let origin = (start - phase).rem_euclid(32);
    let row = crate::voxel::surface(MOLTEN, 3).0;
    let mut result = *quad;
    for v in &mut result {
        let [i, _, j] = v.xyz;
        let across = if dx != 0 { j - b } else { i - a };
        v.uv = [
            (origin + along(i, j) - start) as u8,
            row + (8 * across as u8).min(16),
        ];
    }
    Some(result)
}

pub fn filter<'a>(
    sim: &Sim,
    ticks: u32,
    key: Key,
    vertices: &'a [Vertex],
    remaining: &mut usize,
    mut draw: impl FnMut(Span<'a>),
) {
    let phase = ((ticks / 6) % 32) as i32;
    let mut start = 0;
    for (n, quad) in vertices.as_chunks::<4>().0.iter().enumerate() {
        if *remaining == 0 {
            break;
        }
        if let Some(face) = scroll(sim, key, phase, quad) {
            if 4 * n > start {
                draw(Span::Resident(&vertices[start..4 * n]));
            }
            draw(Span::Moving(face));
            *remaining -= 1;
            start = 4 * n + 4;
        }
    }
    if start < vertices.len() {
        draw(Span::Resident(&vertices[start..]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dynamics::{chunk, Node},
        fluid::{LAVA, STREAM},
    };

    fn put(s: &mut Sim, p: Cell, kind: u8, face: u8, level: u8) {
        s.nodes += usize::from(s.node(p).is_none());
        s.regions.entry(chunk(p)).or_default().nodes.insert(
            p,
            Node {
                kind,
                face,
                level,
                ..Default::default()
            },
        );
    }
    fn top(x: i8, z: i8, w: i8, h: i8) -> [Vertex; 4] {
        [
            [x, 82, z],
            [x, 82, z + h],
            [x + w, 82, z],
            [x + w, 82, z + h],
        ]
        .map(|xyz| Vertex {
            xyz,
            color: 0x4731,
            uv: [0, 72],
            pad: MOLTEN,
        })
    }
    #[test]
    fn precheck_excludes_only_proven_dry_regions_and_tracks_edits() {
        let mut sim = Sim::default();
        let key = [-1, 0];
        for i in 0..64 {
            put(
                &mut sim,
                [-1, i, 2],
                if i % 2 == 0 { LAVA } else { STREAM },
                0,
                0,
            );
        }
        assert!(!candidate(&sim.regions[&key]));
        put(&mut sim, [-1, 63, 2], MOLTEN, 1, 3);
        assert!(candidate(&sim.regions[&key]));
        sim.forget([-1, 63, 2]);
        assert!(!candidate(&sim.regions[&key]));
        for i in 63..=64 {
            put(&mut sim, [-1, i, 2], LAVA, 0, 0);
        }
        assert!(candidate(&sim.regions[&key]));
        put(&mut sim, [-1, 64, 2], MOLTEN, 2, 1);
        assert!(candidate(&sim.regions[&key]));
    }

    #[test]
    fn all_directions_are_tick_based_and_preserve_mesh() {
        for (face, [dx, _, dz]) in DIRECTIONS.into_iter().enumerate() {
            let mut sim = Sim::default();
            let p = [-8, 81, -8];
            put(&mut sim, p, MOLTEN, face as u8, 3);
            put(&mut sim, plus(p, [-dx, 0, -dz]), LAVA, 0, 0);
            let q = top(8, 8, 1, 1);
            let sample = |tick| {
                let mut result = None;
                let mut budget = LIMIT;
                filter(&sim, tick, [-1, -1], &q, &mut budget, |s| match s {
                    Span::Resident(_) => panic!("expected a live face"),
                    Span::Moving(face) => result = Some(face),
                });
                assert_eq!(budget, LIMIT - 1);
                result.unwrap()
            };
            let a = sample(0);
            assert_eq!(sample(5), a);
            assert_eq!(sample(192), a);
            let b = sample(6);
            for i in 0..4 {
                assert_eq!(
                    (b[i].xyz, b[i].color, b[i].pad),
                    (q[i].xyz, q[i].color, q[i].pad)
                );
                assert_eq!(a[i].uv[1], b[i].uv[1]);
                assert!((64..=72).contains(&b[i].uv[1]));
                assert_eq!((b[i].uv[0] + 1) % 32, a[i].uv[0] % 32);
            }
            assert_eq!(b[1].uv[0] as i32 - b[0].uv[0] as i32, 8 * dz);
            assert_eq!(b[2].uv[0] as i32 - b[0].uv[0] as i32, 8 * dx);
            assert_eq!(q, top(8, 8, 1, 1));
        }
    }

    #[test]
    fn coherent_across_zero_and_rejects_stale_or_mixed_faces() {
        let mut s = Sim::default();
        put(&mut s, [-3, 81, 1], LAVA, 0, 0);
        for i in 0..3 {
            put(&mut s, [i - 2, 81, 1], MOLTEN, 1, 3 - i as u8);
        }
        let left = top(14, 1, 2, 1);
        let right = top(0, 1, 1, 1);
        for phase in 0..32 {
            let a = scroll(&s, [-1, 0], phase, &left).unwrap();
            let b = scroll(&s, [0, 0], phase, &right).unwrap();
            for i in 0..2 {
                assert_eq!(a[i + 2].uv[0] % 32, b[i].uv[0] % 32);
                assert_eq!(a[i + 2].uv[1], b[i].uv[1]);
            }
        }
        let fixed = |s: &Sim, q: &[Vertex; 4]| assert!(scroll(s, [-1, 0], 0, q).is_none());
        for kind in [STREAM, LAVA, 3] {
            fixed(&s, &left.map(|v| Vertex { pad: kind, ..v }));
        }
        let mut underside = left;
        underside.swap(1, 2);
        fixed(&s, &underside);
        let mut wall = left;
        wall[3].xyz[1] += 1;
        fixed(&s, &wall);
        let mut blocked = s.clone();
        put(&mut blocked, [-1, 82, 1], MOLTEN, 1, 2);
        fixed(&blocked, &left);
        for (face, level) in [(0, 2), (1, 0), (1, 3), (255, 2)] {
            let mut mixed = s.clone();
            put(&mut mixed, [-1, 81, 1], MOLTEN, face, level);
            fixed(&mixed, &left);
        }
        s.forget([-3, 81, 1]);
        fixed(&s, &left);
    }

    #[cfg(feature = "molten-falls")]
    #[test]
    fn only_a_single_live_outlet_can_turn_a_corner() {
        let p = [-1, 81, -1];
        let q = top(15, 15, 1, 1);
        for (face, [x, _, z]) in DIRECTIONS.into_iter().enumerate() {
            let mut s = Sim::default();
            let source = plus(p, [-x, 0, -z]);
            put(&mut s, source, LAVA, 0, 0);
            put(&mut s, p, MOLTEN, face as u8, 3);
            let turn = (face + 1) % 4;
            let [dx, _, dz] = DIRECTIONS[turn];
            let next = plus(p, DIRECTIONS[turn]);
            put(&mut s, next, MOLTEN, turn as u8, 2);
            let moved = scroll(&s, [-1, -1], 4, &q).unwrap();
            assert_eq!(moved[1].uv[0] as i32 - moved[0].uv[0] as i32, 8 * dz);
            assert_eq!(moved[2].uv[0] as i32 - moved[0].uv[0] as i32, 8 * dx);
            let split = plus(p, [x, 0, z]);
            put(&mut s, split, MOLTEN, face as u8, 2);
            assert!(scroll(&s, [-1, -1], 4, &q).is_none());
            put(&mut s, above(split), MOLTEN, face as u8, 2);
            assert_eq!(scroll(&s, [-1, -1], 4, &q), Some(moved));
            s.forget(source);
            assert!(scroll(&s, [-1, -1], 4, &q).is_none());
        }
    }

    #[cfg(feature = "molten-falls")]
    #[test]
    fn falls_on_all_sides_join_at_section_edges_and_require_supply() {
        let key = [-1, 0];
        let mut s = Sim::default();
        for y in 79..82 {
            put(&mut s, [-1, y, 0], MOLTEN, 3, 3);
        }
        put(&mut s, [0, 81, 0], LAVA, 0, 0);
        for dir in [0, 1, 4, 5] {
            let side = |y: u8, height: u8, width: u8| {
                let (w, h) = if dir < 2 {
                    (height, width)
                } else {
                    (width, height)
                };
                crate::meshing::Face {
                    origin: [15, y, 0],
                    dir,
                    width: w,
                    height: h,
                    material: MOLTEN,
                }
                .corners()
                .map(|p| Vertex {
                    xyz: p.map(|c| c as i8),
                    ..top(0, 0, 1, 1)[0]
                })
            };
            let up = side(80, 2, 1);
            let down = side(79, 1, 1);
            for phase in 0..32 {
                let a = scroll(&s, key, phase, &up).unwrap();
                let b = scroll(&s, key, phase, &down).unwrap();
                for (index, v) in a.iter().enumerate() {
                    assert_eq!(
                        (v.xyz, v.color, v.pad),
                        (up[index].xyz, up[index].color, MOLTEN)
                    );
                    if v.xyz[1] == 80 {
                        let other = b.iter().find(|n| n.xyz == v.xyz).unwrap();
                        assert_eq!((v.uv[0] % 32, v.uv[1]), (other.uv[0] % 32, other.uv[1]));
                    }
                }
                assert_eq!(a[0].uv[0] - a[3].uv[0], 16);
                assert_eq!(a[3].uv[1] - a[0].uv[1], 8);
                assert_eq!(a[0].uv[0] % 32, ((32 - phase) % 32) as u8);
            }
            for missing in [[-1, 80, 0], [-1, 81, 0], [0, 81, 0]] {
                let mut stale = s.clone();
                stale.forget(missing);
                assert!(scroll(&stale, key, 0, &up).is_none());
                assert!(scroll(&stale, key, 0, &down).is_none());
            }
            assert!(scroll(&s, key, 0, &side(80, 2, 2)).is_none());
            let mut lone = s.clone();
            lone.forget([-1, 80, 0]);
            assert!(scroll(&lone, key, 0, &side(81, 1, 1)).is_none());
            put(&mut lone, [-1, 81, 0], MOLTEN, 1, 4);
            put(&mut lone, [-1, 82, 0], LAVA, 0, 0);
            assert!(scroll(&lone, key, 0, &side(81, 1, 1)).is_some());
        }
    }

    #[test]
    fn exhausted_list_space_keeps_the_remaining_faces_in_order() {
        let mut sim = Sim::default();
        put(&mut sim, [13, 81, 1], LAVA, 0, 0);
        put(&mut sim, [14, 81, 1], MOLTEN, 1, 3);
        put(&mut sim, [15, 81, 1], MOLTEN, 1, 2);
        let before = top(13, 1, 1, 1).map(|v| Vertex { pad: LAVA, ..v });
        let faces = [before, top(14, 1, 1, 1), top(15, 1, 1, 1), before];
        for count in 0..=3 {
            let mut remaining = count;
            let mut n = 0;
            filter(
                &sim,
                37,
                [0; 2],
                faces.as_flattened(),
                &mut remaining,
                |s| match s {
                    Span::Moving(face) => {
                        assert!((1..=count.min(2)).contains(&n));
                        assert_eq!(face.map(|v| v.xyz), faces[n].map(|v| v.xyz));
                        n += 1;
                    }
                    Span::Resident(slice) => {
                        for q in slice.as_chunks::<4>().0 {
                            assert_eq!(*q, faces[n]);
                            n += 1;
                        }
                    }
                },
            );
            assert_eq!(n, 4);
            assert_eq!(remaining, count.saturating_sub(2));
        }
    }
}
