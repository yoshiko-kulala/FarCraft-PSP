//! A dense section can share complete, ordered runs of faces. The base
//! positions and direction counts also determine every culling decision.
use super::{Mesh, Vertex};
use alloc::rc::Rc;
#[cfg(feature = "spans")]
use alloc::vec::Vec;
use core::ops::Range;

pub struct Layer {
    base: Rc<Mesh>,
    #[cfg(feature = "spans")]
    // Inline metadata saves a small heap allocation for each partial match.
    pieces: Option<Pieces>,
}

#[cfg(feature = "spans")]
const RUNS: usize = if cfg!(feature = "span-five") { 5 } else { 2 };

#[cfg(feature = "spans")]
struct Pieces {
    shared: [Range<usize>; RUNS],
    local: Vec<Vertex>,
}

// Return None for any change of geometry. A private face can have a
// different material, but its positions must still match the culling mesh.
#[cfg(all(feature = "spans", not(feature = "span-words")))]
#[inline]
fn same_face(a: &[Vertex], b: &[Vertex]) -> Option<bool> {
    if a == b {
        Some(true)
    } else if a.iter().zip(b).any(|(v, w)| v.xyz != w.xyz) {
        None
    } else {
        Some(false)
    }
}

#[cfg(feature = "span-words")]
#[inline]
fn same_face(a: &[Vertex], b: &[Vertex]) -> Option<bool> {
    const XYZ: u32 = u32::from_ne_bytes([255, 255, 255, 0]);
    let position = |v: &Vertex| {
        let [x, y, z] = v.xyz;
        u32::from_ne_bytes([x as u8, y as u8, z as u8, v.pad])
    };
    let surface = |v: &Vertex| {
        let [u, vv] = v.uv;
        let [lo, hi] = v.color.to_ne_bytes();
        u32::from_ne_bytes([u, vv, lo, hi])
    };
    let mut geometry = 0;
    let mut material = 0;
    for (v, w) in a.iter().zip(b) {
        geometry |= position(v) ^ position(w);
        material |= surface(v) ^ surface(w);
    }
    // The fourth byte carries the block id and participates in equality.
    (geometry & XYZ == 0).then_some(geometry | material == 0)
}

#[cfg(feature = "spans")]
impl Pieces {
    // Bound each input draw range to at most 2 * limit + 1 slices. Any difference
    // in UV, color or material ends a run. Position changes disqualify
    // the entire section, since the base is used for plane selection.
    fn runs(m: &Mesh, base: &Mesh, limit: usize) -> Option<[Range<usize>; RUNS]> {
        if m.height != base.height {
            return None;
        }
        let (row, start) = m.tail()?;
        if m.counts[row] != base.counts[row] {
            return None;
        }
        let vertices = &m.vertices[start..];
        let offset = base.vertices.len().checked_sub(vertices.len())?;
        let reference = &base.vertices[offset..];
        debug_assert!(limit == 2 || limit == RUNS);
        let mut best = [const { 0..0 }; RUNS];
        let mut begin = 0;
        let mut record = |span: Range<usize>| {
            let mut k = limit - 1;
            if span.len() <= best[k].len() {
                return;
            }
            best[k] = span;
            while k > 0 && best[k].len() > best[k - 1].len() {
                best.swap(k - 1, k);
                k -= 1;
            }
        };
        for (i, (a, b)) in vertices
            .chunks_exact(4)
            .zip(reference.chunks_exact(4))
            .enumerate()
        {
            if !same_face(a, b)? {
                record(begin..4 * i);
                begin = 4 * (i + 1);
            }
        }
        record(begin..vertices.len());
        if best.iter().map(Range::len).sum::<usize>() < 4 * 256 {
            return None;
        }
        // Runs are disjoint. Order by end so an unused 0..0 also
        // precedes a matching prefix starting at vertex zero.
        best.sort_unstable_by_key(|r| r.end);
        Some(best)
    }
    fn new(vertices: &[Vertex], shared: [Range<usize>; RUNS]) -> Option<Self> {
        let mut local = Vec::new();
        let copied = vertices.len() - shared.iter().map(Range::len).sum::<usize>();
        local.try_reserve_exact(copied).ok()?;
        let mut cursor = 0;
        for span in &shared {
            local.extend_from_slice(&vertices[cursor..span.start]);
            cursor = span.end;
        }
        local.extend_from_slice(&vertices[cursor..]);
        Some(Self { shared, local })
    }
    fn visit<'a>(
        &'a self,
        base: &'a [Vertex],
        range: Range<usize>,
        mut draw: impl FnMut(&'a [Vertex]),
    ) {
        let mut cursor = 0;
        let mut skipped = 0;
        for span in &self.shared {
            if cursor >= range.end {
                return;
            }
            let start = cursor.max(range.start);
            let end = span.start.min(range.end);
            if start < end {
                draw(&self.local[start - skipped..end - skipped]);
            }
            let start = span.start.max(range.start);
            let end = span.end.min(range.end);
            if start < end {
                draw(&base[start..end]);
            }
            cursor = span.end;
            skipped += span.len();
        }
        let start = cursor.max(range.start);
        if start < range.end {
            draw(&self.local[start - skipped..range.end - skipped]);
        }
    }
}

impl Layer {
    pub(crate) fn exact(base: Rc<Mesh>) -> Self {
        Self {
            base,
            #[cfg(feature = "spans")]
            pieces: None,
        }
    }
    #[cfg(feature = "spans")]
    pub(crate) fn compatible(m: &Mesh, base: &Mesh, limit: usize) -> bool {
        Pieces::runs(m, base, limit).is_some()
    }
    #[cfg(feature = "spans")]
    pub(crate) fn split(m: &mut Mesh, base: &Rc<Mesh>, limit: usize) -> Option<Self> {
        let spans = Pieces::runs(m, base, limit)?;
        let start = m.vertices.len() - base.vertices.len();
        let pieces = Pieces::new(&m.vertices[start..], spans)?;
        let base = m.split_tail(Some(base))?;
        Some(Self {
            base,
            pieces: Some(pieces),
        })
    }
    /// The base is shared GE input. Use all or visible for the actual
    /// material and shading of this particular instance.
    pub fn template(&self) -> &Mesh {
        &self.base
    }
    pub(crate) fn first_user(&self) -> bool {
        Rc::strong_count(&self.base) == 2
    }
    pub fn private_vertices(&self) -> &[Vertex] {
        #[cfg(feature = "spans")]
        if let Some(p) = &self.pieces {
            return &p.local;
        }
        &[]
    }
    pub fn private_bytes(&self) -> usize {
        #[cfg(feature = "spans")]
        if let Some(p) = &self.pieces {
            return p.local.capacity() * size_of::<Vertex>();
        }
        0
    }
    pub(crate) fn exclusive_bytes(&self) -> usize {
        self.private_bytes()
            + if self.first_user() {
                self.base.bytes()
            } else {
                0
            }
    }
    fn visit<'a>(&'a self, range: Range<usize>, draw: &mut impl FnMut(&'a [Vertex])) {
        #[cfg(feature = "spans")]
        if let Some(p) = &self.pieces {
            return p.visit(&self.base.vertices, range, draw);
        }
        draw(&self.base.vertices[range]);
    }
    pub fn all<'a>(&'a self, mut draw: impl FnMut(&'a [Vertex])) {
        self.visit(0..self.base.vertices.len(), &mut draw);
    }
    pub fn visible<'a>(
        &'a self,
        eye: [f32; 3],
        mask: u8,
        crop: bool,
        limits: impl FnMut(usize) -> [[f32; 2]; 3],
        mut draw: impl FnMut(&'a [Vertex]),
    ) {
        let visible = |i: usize| mask & (1 << i) != 0;
        let submit = |r| self.visit(r, &mut draw);
        if crop {
            self.base.ranges::<true>(eye, visible, limits, submit);
        } else {
            self.base.ranges::<false>(eye, visible, limits, submit);
        }
    }
    pub(crate) fn append_to(&self, m: &mut Mesh, limit: usize) -> bool {
        if m.quads() + self.base.quads() > limit {
            return false;
        }
        let row = self.base.height as usize / 16 - 1;
        self.all(|v| m.vertices.extend_from_slice(v));
        m.open[row] = self.base.open[row];
        m.counts[row] = self.base.counts[row];
        m.height = self.base.height;
        true
    }
}

#[cfg(all(test, feature = "spans"))]
mod tests {
    use super::*;

    fn flat(n: usize) -> Mesh {
        let mut mesh = Mesh {
            height: 16,
            ..Mesh::default()
        };
        mesh.counts[0][0] = n as u16;
        mesh.vertices =
            alloc::vec![Vertex { uv: [1, 2], color: 3, xyz: [4, 5, 6], pad: 10 }; n * 4];
        mesh
    }

    #[test]
    fn every_byte_of_a_face_participates_in_the_span_decision() {
        assert_eq!(size_of::<Vertex>(), 8);
        let mut face = flat(1).vertices;
        face[0].xyz = [-128, 127, -1];
        for index in 0..4 {
            for bit in 0..64 {
                let mut other = face.clone();
                let v = &mut other[index];
                let mask = 1u8 << (bit % 8);
                match bit / 8 {
                    i @ 0..=1 => v.uv[i] ^= mask,
                    2..=3 => v.color ^= 1 << (bit - 16),
                    i @ 4..=6 => v.xyz[i - 4] ^= mask as i8,
                    _ => v.pad ^= mask,
                }
                assert_eq!(
                    same_face(&face, &other),
                    if (32..56).contains(&bit) {
                        None
                    } else {
                        Some(false)
                    }
                );
                // A different UV cannot conceal a later change in position.
                other[0].uv[0] ^= 127;
                other[3].xyz[2] ^= 127;
                assert_eq!(same_face(&face, &other), None);
            }
        }
        assert_eq!(same_face(&face, &face), Some(true));
    }

    #[test]
    fn a_single_run_has_a_hard_minimum_and_cannot_hide_geometry_changes() {
        let base = flat(257);
        let mut m = flat(257);
        m.vertices[1].uv[0] += 1;
        let shared = Pieces::runs(&m, &base, 2).unwrap();
        assert_eq!(&shared[RUNS - 2..], &[0..0, 4..1028]);
        let parts = Pieces::new(&m.vertices, shared).unwrap();
        let mut out = Vec::new();
        parts.visit(&base.vertices, 0..1028, |v| out.extend_from_slice(v));
        assert_eq!(out, m.vertices);
        m.vertices[0].xyz[2] += 1;
        assert!(Pieces::runs(&m, &base, 2).is_none());
        m.vertices[0].xyz[2] -= 1;
        m.vertices[5].color += 1;
        assert!(Pieces::runs(&m, &base, 2).is_none());
        m.vertices[5].color -= 1;
        m.counts[0][0] -= 1;
        m.counts[0][1] += 1;
        assert!(Pieces::runs(&m, &base, 2).is_none());
    }

    #[test]
    fn a_single_matching_prefix_keeps_the_trailing_private_face() {
        let base = Rc::new(flat(257));
        let mut m = flat(257);
        m.vertices[256 * 4].pad += 1;
        let expected = m.vertices.clone();
        let upper = Layer::split(&mut m, &base, 2).unwrap();
        assert_eq!(upper.private_vertices(), &expected[1024..]);
        let mut out = Vec::new();
        upper.all(|v| out.extend_from_slice(v));
        assert_eq!(out, expected);
        out.clear();
        upper.visit(1020..1028, &mut |v| out.extend_from_slice(v));
        assert_eq!(out, expected[1020..]);
    }

    #[cfg(feature = "span-five")]
    #[test]
    fn five_shared_runs_keep_every_cut_and_trailing_private_face() {
        let base = flat(325);
        let mut mesh = flat(325);
        for end in (64..325).step_by(65) {
            mesh.vertices[end * 4].color ^= 1;
        }
        assert!(Pieces::runs(&mesh, &base, 2).is_none());
        let shared = Pieces::runs(&mesh, &base, 5).unwrap();
        let parts = Pieces::new(&mesh.vertices, shared).unwrap();
        assert_eq!(parts.local.len(), 20);
        for start in 0..=325 {
            for end in [start, (start + 67).min(325), 325] {
                let mut out = Vec::new();
                let mut draws = 0;
                parts.visit(&base.vertices, 4 * start..4 * end, |slice| {
                    assert!(!slice.is_empty());
                    out.extend_from_slice(slice);
                    draws += 1;
                });
                assert!(draws <= 11);
                assert_eq!(out, mesh.vertices[4 * start..4 * end]);
            }
        }
    }

    #[test]
    fn two_longest_runs_preserve_private_quads_and_all_clip_boundaries() {
        let base = flat(270);
        let mut m = flat(270);
        m.vertices[4 * 3].pad += 1;
        m.vertices[4 * 132 + 1].uv[1] += 1;
        m.vertices[4 * 266 + 3].color += 1;
        let shared = Pieces::runs(&m, &base, 2).unwrap();
        assert_eq!(&shared[RUNS - 2..], &[16..528, 532..1064]);
        let parts = Pieces::new(&m.vertices, shared).unwrap();
        assert_eq!(parts.local.len(), 36);
        let edges = [0, 12, 16, 20, 524, 528, 532, 536, 1060, 1064, 1068, 1080];
        for a in edges {
            for b in edges.into_iter().filter(|&b| a <= b) {
                let mut out = Vec::new();
                let mut draws = 0;
                parts.visit(&base.vertices, a..b, |v| {
                    assert!(!v.is_empty() && v.len() % 4 == 0);
                    draws += 1;
                    out.extend_from_slice(v);
                });
                assert!(draws <= 5);
                assert_eq!(out, m.vertices[a..b]);
            }
        }
    }
}
