use eframe::egui;
use std::sync::mpsc::{self, Receiver};

/// Result of a background job that the UI polls without blocking.
pub struct Task<T> {
    rx: Receiver<T>,
}

impl<T: Send + 'static> Task<T> {
    /// Runs `job` on another thread and repaints the UI when it finishes.
    pub fn spawn(ctx: &egui::Context, job: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        Self { rx }
    }

    /// `Some` exactly once, when the job has finished.
    pub fn poll(&self) -> Option<T> {
        self.rx.try_recv().ok()
    }
}
