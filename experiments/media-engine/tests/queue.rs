use farcraft_me::{host::Threads, *};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Default)]
struct Task {
    gate: Option<Arc<AtomicBool>>,
    fail: bool,
    result: Box<u32>,
}
impl Job for Task {
    fn execute(&mut self) -> Result<(), Error> {
        if let Some(g) = &self.gate {
            let start = Instant::now();
            while !g.load(Ordering::Acquire) {
                assert!(start.elapsed() < Duration::from_secs(3));
                thread::yield_now();
            }
        }
        assert!(!self.fail, "injected");
        *self.result += 1;
        Ok(())
    }
}
fn wait<B: Backend<Task>, const N: usize>(q: &mut Queue<Task, B, N>, now: u64) -> Reply<Task> {
    let start = Instant::now();
    loop {
        if let Some(r) = q.poll(now) {
            return r;
        }
        assert!(start.elapsed() < Duration::from_secs(4));
        thread::yield_now();
    }
}
fn exercise(b: impl Backend<Task>) {
    let mut q = Queue::<_, _, 2>::new(b);
    let a = q.submit(Task::default(), 20).unwrap();
    let b = q.submit(Task::default(), 20).unwrap();
    assert!(q.submit(Task::default(), 20).is_err());
    assert!(q.cancel(b));
    let r = wait(&mut q, 1);
    assert_eq!(
        (r.ticket, r.status, *r.buffer.result),
        (b, Err(Error::Cancelled), 0)
    );
    let r = wait(&mut q, 2);
    assert_eq!(r.ticket, a);
    let addr = &*r.buffer.result as *const _;
    let next = q.submit(r.buffer, 20).unwrap();
    assert!(!q.cancel(a));
    assert_ne!(next, a);
    assert!(!q.stop());
    assert!(q.submit(Task::default(), 20).is_err());
    let r = wait(&mut q, 3);
    assert_eq!(&*r.buffer.result as *const _, addr);
    assert_eq!(*r.buffer.result, 2);
    assert!(q.stop());
}
#[test]
fn inline_and_thread() {
    exercise(Cpu::default());
    exercise(Threads::new(1, Duration::from_micros(100)));
}
#[test]
fn out_of_order_and_retirement() {
    let gate = Arc::new(AtomicBool::new(false));
    let mut q = Queue::<_, _, 2>::new(Threads::new(2, Duration::ZERO));
    let slow = q
        .submit(
            Task {
                gate: Some(gate.clone()),
                ..Default::default()
            },
            10,
        )
        .unwrap();
    let fast = q.submit(Task::default(), 10).unwrap();
    assert_eq!(wait(&mut q, 0).ticket, fast);
    assert!(q.poll(10).is_none());
    assert_eq!(q.discarded(slow), Some(Error::Timeout));
    assert_eq!(q.active(), 1);
    gate.store(true, Ordering::Release);
    assert_eq!(wait(&mut q, 11).status, Err(Error::Timeout));
    assert!(q.stop());
}
#[test]
fn world_cancel_panic_recovery() {
    let mut q = Queue::<_, _, 1>::new(Threads::new(1, Duration::ZERO));
    let old = q.submit(Task::default(), 20).unwrap();
    assert!(q.poll(0).is_none());
    q.change_world();
    assert!(q.submit(Task::default(), 20).is_err());
    assert_eq!(wait(&mut q, 1).status, Err(Error::Obsolete));
    let t = q.submit(Task::default(), 20).unwrap();
    assert_ne!(t.generation, old.generation);
    q.poll(2);
    assert!(q.cancel(t));
    assert_eq!(wait(&mut q, 2).status, Err(Error::Cancelled));
    q.submit(
        Task {
            fail: true,
            ..Default::default()
        },
        20,
    )
    .unwrap();
    assert_eq!(wait(&mut q, 3).status, Err(Error::Fault));
    q.submit(Task::default(), 20).unwrap();
    assert!(wait(&mut q, 4).status.is_ok());
    assert!(q.stop());
}

#[test]
fn fallback_only_after_ack() {
    let mut q = Queue::<_, _, 1>::new(Threads::new(1, Duration::ZERO));
    let t = q.submit(Box::new(Task::default()), 8).unwrap();
    q.poll(0);
    let mut q = q.into_cpu().err().unwrap();
    while q.poll(2).is_none() {
        thread::yield_now();
    }
    let mut cpu = q.into_cpu().ok().unwrap();
    let next = cpu.submit(Box::new(Task::default()), 8).unwrap();
    assert_ne!(next, t);
    cpu.poll(3);
    assert_eq!(cpu.poll(4).unwrap().status, Ok(()));
    assert!(cpu.stop());
}
