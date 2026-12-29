//! Strong model with delayed writeback. Enumerate rather than sample schedules.
//! A release publishes a queued cache line, acquire pins data for a single reader.
#[derive(Clone, Copy)]
struct Bus {
    mem: [u32; 16],
    write_queue: Option<[u32; 16]>,
    writer: [u32; 16],
    reader: Option<[u32; 16]>,
}
impl Bus {
    fn old() -> Self {
        Self {
            mem: [1; 16],
            write_queue: None,
            writer: [1; 16],
            reader: Some([1; 16]),
        }
    }
    fn store(&mut self) {
        self.writer[0] = 2
    }
    fn writeback(&mut self) {
        self.write_queue = Some(self.writer)
    }
    fn release(&mut self) {
        if let Some(v) = self.write_queue.take() {
            self.mem = v
        }
    }
    fn invalidate(&mut self) {
        self.reader = None
    }
    fn read(&mut self) -> u32 {
        self.reader.get_or_insert(self.mem)[0]
    }
}

fn permutations(p: &mut [u8], i: usize, visit: &mut impl FnMut(&[u8])) {
    if i == p.len() {
        visit(p);
        return;
    }
    for j in i..p.len() {
        p.swap(i, j);
        permutations(p, i + 1, visit);
        p.swap(i, j);
    }
}

#[test]
fn every_order() {
    let (mut total, mut exposed, mut conform, mut wrong) = (0, 0, 0, 0);
    // Data store, writeback, release, signal, observe, invalidate, acquire, use.
    permutations(&mut [0, 1, 2, 3, 4, 5, 6, 7], 0, &mut |p| {
        let mut bus = Bus::old();
        let (mut notified, mut seen, mut acquired) = (false, false, false);
        let mut value = 0;
        let mut next = 0;
        for &op in p {
            if op == next {
                next += 1
            }
            match op {
                0 => bus.store(),
                1 => bus.writeback(),
                2 => bus.release(),
                3 => notified = true,
                4 => seen = notified,
                5 => bus.invalidate(),
                6 => acquired = seen,
                7 if acquired => {
                    value = bus.read();
                }
                _ => {}
            }
        }
        total += 1;
        if value != 0 {
            exposed += 1
        }
        if value == 1 {
            wrong += 1
        }
        if next == 8 {
            conform += 1;
            assert_eq!(value, 2)
        }
    });
    assert_eq!((total, exposed, conform), (40320, 1680, 1));
    assert!(wrong > 0 && wrong < exposed);
    println!("ORDER all={total} observed={exposed} old={wrong} strict={conform}");
}
#[test]
fn instruction_image_and_ge() {
    let mut code = Bus::old();
    code.store();
    code.writeback();
    code.release();
    assert_eq!(code.read(), 1); // I-cache can keep the old instruction.
    code.invalidate();
    assert_eq!(code.read(), 2);
    let mut draw = Bus::old();
    draw.store();
    draw.writeback();
    assert_eq!(draw.mem[0], 1);
    draw.release();
    assert_eq!(draw.mem[0], 2);
}
#[test]
fn false_sharing_and_late_write() {
    let mut bus = Bus::old();
    let mut other = bus.writer;
    bus.store();
    bus.writeback();
    other[1] = 99;
    bus.mem = other;
    bus.release();
    assert_eq!(bus.mem[1], 1); // A writeback to word 0 destroys word 1.
    let mut late = Bus::old();
    late.store();
    late.writeback();
    let previous = late;
    let mut replacement = Bus::old();
    replacement.mem[0] = 3;
    late.release();
    assert_eq!(late.mem[0], 2);
    assert_eq!(replacement.mem[0], 3);
    let mut reused = previous;
    reused.mem[0] = 3;
    reused.release();
    assert_ne!(reused.mem[0], 3);
}
