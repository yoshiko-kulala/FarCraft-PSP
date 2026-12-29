//! Short, user-triggered runs only. Never start or repeat a trial automatically.
#[derive(Default)]
pub struct Power {
    last: Option<i32>,
    drops: u8,
}
impl Power {
    pub fn safe(&mut self, external: bool, present: bool, pct: i32, temp: i32) -> bool {
        if self.last != Some(pct) {
            if self.last.is_some_and(|v| v > pct) {
                self.drops = self.drops.saturating_add(1)
            } else {
                self.drops = 0;
            }
            self.last = Some(pct);
        }
        external && present && (10..=100).contains(&pct) && temp < 45 && self.drops < 2
    }
}
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub struct Result {
    pub tenths: u32,
    pub low_tenths: u32,
    pub p99_us: u32,
    pub missing: u32,
    pub fallback: usize,
    pub mesh_kib: usize,
}
impl Result {
    pub fn summarize(times: &mut [u32], missing: u32, fallback: usize, peak: usize) -> Self {
        assert!(!times.is_empty());
        times.sort_unstable();
        let fps = |s: &[u32]| {
            (10_000_000u64 * s.len() as u64 / s.iter().map(|v| *v as u64).sum::<u64>().max(1))
                as u32
        };
        Self {
            tenths: fps(times),
            low_tenths: fps(&times[times.len() - times.len().div_ceil(100)..]),
            p99_us: times[(99 * times.len()).div_ceil(100) - 1],
            missing,
            fallback,
            mesh_kib: peak.div_ceil(1024),
        }
    }
}
#[test]
fn safety_and_tails() {
    let mut p = Power::default();
    assert!(!p.safe(false, true, 12, 32));
    assert!(!p.safe(true, false, 12, 32));
    assert!(!p.safe(true, true, -1, 32));
    assert!(!p.safe(true, true, 9, 32));
    assert!(!p.safe(true, true, 42, 45));
    assert!(p.safe(true, true, 44, -1));
    assert!(p.safe(true, true, 43, 32));
    assert!(p.safe(true, true, 43, 32));
    assert!(!p.safe(true, true, 42, 32));
    let mut t = [10_000; 100];
    t[13] = 20_000;
    let s = Result::summarize(&mut t, 0, 12, 5000);
    assert_eq!(
        (s.tenths, s.low_tenths, s.p99_us, s.mesh_kib),
        (990, 500, 10_000, 5)
    );
}
