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

/// Fixed-capacity FIFO to model one worker with several reservations.
pub struct Fifo<T> {
    tx: Option<mpsc::SyncSender<(Ticket, T)>>,
    rx: mpsc::Receiver<Reply<T>>,
    pending: usize,
    handle: Option<thread::JoinHandle<()>>,
}
impl<T: Job + Send + 'static> Fifo<T> {
    pub fn new(delay: Duration) -> Self {
        let (tx, input) = mpsc::sync_channel::<(Ticket, T)>(8);
        let (results, rx) = mpsc::sync_channel(8);
        let handle = thread::spawn(move || {
            while let Ok((ticket, mut buffer)) = input.recv() {
                if !delay.is_zero() {
                    thread::sleep(delay);
                }
                let status = catch_unwind(AssertUnwindSafe(|| buffer.execute()))
                    .unwrap_or(Err(Error::Fault));
                if results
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
        Self {
            tx: Some(tx),
            rx,
            handle: Some(handle),
            pending: 0,
        }
    }
}
impl<T: Job + Send + 'static> Backend<T> for Fifo<T> {
    fn start(&mut self, ticket: Ticket, buffer: T) -> Result<(), T> {
        let Some(tx) = &self.tx else {
            return Err(buffer);
        };
        if self.pending == 8 {
            return Err(buffer);
        }
        tx.send((ticket, buffer)).map_err(|e| e.0 .1)?;
        self.pending += 1;
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<T>> {
        let reply = self.rx.try_recv().ok()?;
        self.pending -= 1;
        Some(reply)
    }
    fn stop(&mut self) -> bool {
        if self.pending != 0 {
            return false;
        }
        self.tx.take();
        self.handle.take().is_none_or(|t| t.join().is_ok())
    }
}
