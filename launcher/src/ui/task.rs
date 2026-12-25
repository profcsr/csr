//! Work that runs off the UI thread (scans, hashing, deletes).

use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui;

/// A background job and its result, once.
pub struct Task<T> {
    rx: Option<Receiver<T>>,
}

impl<T: Send + 'static> Task<T> {
    pub fn idle() -> Self {
        Self { rx: None }
    }

    /// Runs `job` on a new thread; the window repaints when it is done.
    pub fn start(ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("csr-task".into())
            .spawn(move || {
                let _ = tx.send(job());
                ctx.request_repaint();
            });
        Self {
            rx: spawned.ok().map(|_| rx),
        }
    }

    pub fn running(&self) -> bool {
        self.rx.is_some()
    }

    /// The result, once, when the job has finished.
    pub fn poll(&mut self) -> Option<T> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(v) => {
                self.rx = None;
                Some(v)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                None
            }
        }
    }
}
