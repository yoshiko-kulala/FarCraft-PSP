//! Each worker has capacity one. With two workers short jobs can overtake long ones.
use super::*;
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Lane<T> {
    input: mpsc::SyncSender<(Ticket, T)>,
    output: mpsc::Receiver<Reply<T>>,
    busy: bool,
    handle: thread::JoinHandle<()>,
}
pub struct Threads<T>(Vec<Lane<T>>);
impl<T: Job + Send + 'static> Threads<T> {
    pub fn new(count: usize, delay: Duration) -> Self {
        assert!(count > 0 && count <= 2);
        Self(
            (0..count)
                .map(|_| {
                    let (input, jobs) = mpsc::sync_channel::<(Ticket, T)>(1);
                    let (done, output) = mpsc::sync_channel(1);
                    let handle = thread::spawn(move || {
                        for (ticket, mut buffer) in jobs {
                            if !delay.is_zero() {
                                thread::sleep(delay);
                            }
                            let status = catch_unwind(AssertUnwindSafe(|| buffer.execute()))
                                .unwrap_or(Err(Error::Fault));
                            if done
                                .send(Reply {
                                    ticket,
                                    buffer,
                                    status,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                    Lane {
                        input,
                        output,
                        busy: false,
                        handle,
                    }
                })
                .collect(),
        )
    }
}
impl<T> Backend<T> for Threads<T> {
    fn start(&mut self, ticket: Ticket, buffer: T) -> Result<(), T> {
        let Some(l) = self.0.iter_mut().find(|l| !l.busy) else {
            return Err(buffer);
        };
        l.input.send((ticket, buffer)).map_err(|e| e.0 .1)?;
        l.busy = true;
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<T>> {
        for l in &mut self.0 {
            if let Ok(r) = l.output.try_recv() {
                l.busy = false;
                return Some(r);
            }
        }
        None
    }
    fn stop(&mut self) -> bool {
        if self.0.iter().any(|l| l.busy) {
            return false;
        }
        for l in self.0.drain(..) {
            drop(l.input);
            l.handle.join().expect("worker exit");
        }
        true
    }
}
