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
struct Pieces {
    shared: [Range<usize>; 2],
    local: Vec<Vertex>,
}

#[cfg(feature = "spans")]
impl Pieces {
    // Bound each input draw range to at most five slices. Any difference
    // in UV, color or material ends a run. Position changes disqualify
    // the entire section, since the base is used for plane selection.
    fn runs(m: &Mesh, base: &Mesh) -> Option<[Range<usize>; 2]> {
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
        let mut best = [0..0, 0..0];
        let mut begin = 0;
        let mut record = |span: Range<usize>| {
            if span.len() > best[1].len() {
                best[1] = span;
                if best[1].len() > best[0].len() {
                    best.swap(0, 1);
                }
            }
        };
        for (i, (a, b)) in vertices
            .chunks_exact(4)
            .zip(reference.chunks_exact(4))
            .enumerate()
        {
            if a != b {
                if a.iter().zip(b).any(|(v, w)| v.xyz != w.xyz) {
                    return None;
                }
                record(begin..4 * i);
                begin = 4 * (i + 1);
            }
        }
        record(begin..vertices.len());
        if best[0].len() + best[1].len() < 4 * 256 {
            return None;
        }
        if best[0].start > best[1].start {
            best.swap(0, 1);
        }
        Some(best)
    }
    fn new(vertices: &[Vertex], shared: [Range<usize>; 2]) -> Option<Self> {
        let [left, right] = &shared;
        let mut local = Vec::new();
        local
            .try_reserve_exact(vertices.len() - left.len() - right.len())
            .ok()?;
        local.extend_from_slice(&vertices[..left.start]);
        local.extend_from_slice(&vertices[left.end..right.start]);
        local.extend_from_slice(&vertices[right.end..]);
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
    pub(crate) fn compatible(m: &Mesh, base: &Mesh) -> bool {
        Pieces::runs(m, base).is_some()
    }
    #[cfg(feature = "spans")]
    pub(crate) fn split(m: &mut Mesh, base: &Rc<Mesh>) -> Option<Self> {
        let spans = Pieces::runs(m, base)?;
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
    fn a_single_run_has_a_hard_minimum_and_cannot_hide_geometry_changes() {
        let base = flat(257);
        let mut m = flat(257);
        m.vertices[1].uv[0] += 1;
        let shared = Pieces::runs(&m, &base).unwrap();
        assert_eq!(shared, [0..0, 4..1028]);
        let parts = Pieces::new(&m.vertices, shared).unwrap();
        let mut out = Vec::new();
        parts.visit(&base.vertices, 0..1028, |v| out.extend_from_slice(v));
        assert_eq!(out, m.vertices);
        m.vertices[0].xyz[2] += 1;
        assert!(Pieces::runs(&m, &base).is_none());
        m.vertices[0].xyz[2] -= 1;
        m.vertices[5].color += 1;
        assert!(Pieces::runs(&m, &base).is_none());
        m.vertices[5].color -= 1;
        m.counts[0][0] -= 1;
        m.counts[0][1] += 1;
        assert!(Pieces::runs(&m, &base).is_none());
    }

    #[test]
    fn two_longest_runs_preserve_private_quads_and_all_clip_boundaries() {
        let base = flat(270);
        let mut m = flat(270);
        m.vertices[4 * 3].pad += 1;
        m.vertices[4 * 132 + 1].uv[1] += 1;
        m.vertices[4 * 266 + 3].color += 1;
        let shared = Pieces::runs(&m, &base).unwrap();
        assert_eq!(shared, [16..528, 532..1064]);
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
