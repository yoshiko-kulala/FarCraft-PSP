//! Scroll only a uniformly fed, horizontal stream. A single direction is
//! meaningful for the whole greedy rectangle or we retain the original face.
use super::Vertex;
use crate::{
    dynamics::{above, plus, Sim},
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

fn scroll(sim: &Sim, [x, z]: Key, phase: i32, quad: &[Vertex; 4]) -> Option<[Vertex; 4]> {
    let [a, y, b] = quad[0].xyz;
    let [c, top, d] = quad[3].xyz;
    if quad[0].pad != MOLTEN
        || y != top
        || quad[1].xyz[0] != a
        || c <= a
        || d <= b
        || c - a > 8
        || d - b > 8
    {
        return None;
    }
    let mut direction = None;
    for i in a..c {
        for j in b..d {
            let p = [16 * x + i as i32, y as i32 - 1, 16 * z + j as i32];
            let node = sim.node(p)?;
            if node.kind != MOLTEN
                || !(1..=3).contains(&node.level)
                || direction.is_some_and(|face| face != node.face)
                || sim.node(above(p)).is_some_and(|v| hot(v.kind))
            {
                return None;
            }
            // A delayed removal or a vertical supply can leave an old
            // face in the node. Require a live horizontal pressure drop.
            let [dx, _, dz] = *DIRECTIONS.get(node.face as usize)?;
            let inlet = sim.node(plus(p, [-dx, 0, -dz]))?;
            if !hot(inlet.kind) || strength(inlet) != node.level + 1 {
                return None;
            }
            direction = Some(node.face);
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
        edit::Cell,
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
