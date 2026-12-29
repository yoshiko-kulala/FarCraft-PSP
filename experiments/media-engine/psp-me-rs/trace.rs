//! Deterministic streaming workload. Coordinates in metres; only newly resident keys are emitted.
use crate::worker::{Command, Stage};
use alloc::vec::Vec;
use farcraft::terrain::Terrain;

pub struct Batch {
    pub name: &'static str,
    pub jobs: Vec<Command>,
}
pub fn route(side: i32, far: i32) -> Vec<Batch> {
    assert!(matches!(side, 9 | 13 | 17) && matches!(far, 256 | 512 | 1024));
    let t = Terrain::islands(7);
    let mut old: Option<(i32, i32)> = None;
    let mut batches = Vec::new();
    // Endpoints of straight segments. Altitude changes priority, not coverage.
    for (name, x, z, high) in [
        ("cold", 0, 0, false),
        ("walk", 20, 0, false),
        ("build", 20, 0, false),
        ("high", 20, 64, true),
        ("glide30", 20, 184, true),
        ("turn", -40, 184, true),
        ("stop", -40, 184, false),
        ("jump", 90000000, -90000000, false),
    ] {
        let mut jobs = Vec::new();
        if name == "stop" {
            // Predicted westward strip. Brake with one dispatch in flight.
            for dz in -side / 2..=side / 2 {
                jobs.push(Command::new(t, (-3 - side / 2 - 1) * 16, (11 + dz) * 16));
            }
        }
        if name == "build" {
            for n in 0..8 {
                let mut c = Command::new(t, 16, 0);
                c.edit = n % 2 == 0;
                jobs.push(c);
            }
        }
        for distant in [high, !high] {
            let scale = if distant { 64 } else { 16 };
            let r = if distant { far / 64 + 1 } else { side / 2 };
            let [a, b] = [x, z].map(|v: i32| v.div_euclid(scale));
            for j in b - r..=b + r {
                for i in a - r..=a + r {
                    if old.is_some_and(|(u, v)| {
                        (i - u.div_euclid(scale))
                            .abs()
                            .max((j - v.div_euclid(scale)).abs())
                            <= r
                    }) {
                        continue;
                    }
                    let mut c = Command::new(t, i * scale, j * scale);
                    if distant {
                        c.stage = Stage::Far;
                        c.step = if far == 1024 { 16 } else { 8 };
                    }
                    jobs.push(c);
                }
            }
        }
        old = Some((x, z));
        batches.push(Batch { name, jobs });
    }
    batches
}
