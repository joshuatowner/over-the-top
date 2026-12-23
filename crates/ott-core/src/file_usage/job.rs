//! FU2 job handle (E12 §5.4): the UI-facing seam over a [`ScanWalker`].
//!
//! One background thread runs the walker (which scopes its own worker
//! pool); events flow over the bounded [`CHANNEL_CAP`](super::CHANNEL_CAP)
//! `sync_channel`. The handle is `Send`, never blocks the caller except
//! in the explicit [`ScanJob::wait`], and its `Drop` cancels — closing
//! the detail view can't leak a scanner worker (RAII, E12 §5.4).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;

use super::{ScanEvent, ScanOptions, ScanSummary, ScanWalker, CHANNEL_CAP};

/// A running (or finished) file-usage scan.
///
/// Poll [`ScanJob::try_recv`] per frame and apply at most one arena
/// mutation pass per repaint (E12 §5.3); the scan ends with exactly one
/// terminal event ([`ScanEvent::Done`] / [`ScanEvent::Cancelled`] /
/// [`ScanEvent::Failed`]) — keep polling until one arrives; `None`
/// afterwards means "nothing ready" (the channel is closed).
pub struct ScanJob {
    cancel: Arc<AtomicBool>,
    rx: Receiver<ScanEvent>,
    worker: Option<JoinHandle<()>>,
}

impl ScanJob {
    /// Start a default [`PoolWalker`](super::PoolWalker) scan of `root`
    /// on a background thread.
    pub fn start(root: impl Into<PathBuf>, options: ScanOptions) -> Self {
        Self::start_with(super::PoolWalker, root, options)
    }

    /// Start a scan with a custom walker (the [`ScanWalker`] seam: the
    /// deterministic [`MockFileUsage`](super::MockFileUsage) or a test
    /// gate slot in here without touching this handle).
    pub fn start_with(
        walker: impl ScanWalker + 'static,
        root: impl Into<PathBuf>,
        options: ScanOptions,
    ) -> Self {
        let (tx, rx) = sync_channel::<ScanEvent>(CHANNEL_CAP);
        let cancel = Arc::new(AtomicBool::new(false));
        let job_cancel = Arc::clone(&cancel);
        let root = root.into();
        let worker = std::thread::Builder::new()
            .name("ott-file-usage".into())
            .spawn(move || {
                walker.walk(&root, &options, &tx, &job_cancel);
                // `tx` drops here → the channel closes after the
                // terminal event (FIFO: the terminal always arrives
                // first).
            })
            .expect("spawn file-usage scan thread");
        Self {
            cancel,
            rx,
            worker: Some(worker),
        }
    }

    /// Request cancellation (E12 §5.4): granularity = one directory
    /// (in-flight dirs finish, descent stops), terminal event is
    /// [`ScanEvent::Cancelled`] with the partial summary.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Non-blocking event poll (E12 §5.3): `None` = nothing ready yet —
    /// keep polling until a terminal event arrives.
    pub fn try_recv(&self) -> Option<ScanEvent> {
        self.rx.try_recv().ok()
    }

    /// Blocking drain until the terminal event (tests / CLI / shutdown).
    ///
    /// `Err(reason)` is the [`ScanEvent::Failed`] payload (or a channel
    /// closed without a terminal — the walker contract forbids it).
    pub fn wait(mut self) -> Result<ScanSummary, String> {
        let mut terminal = None;
        let mut failure = None;
        while let Ok(event) = self.rx.recv() {
            match event {
                ScanEvent::Done(summary) | ScanEvent::Cancelled(summary) => {
                    terminal = Some(summary);
                }
                ScanEvent::Failed { reason } => {
                    failure = Some(reason);
                }
                ScanEvent::DirFinished(_) | ScanEvent::Progress(_) => {}
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        terminal.map(Ok).unwrap_or_else(|| {
            Err(failure.unwrap_or_else(|| "scan channel closed without terminal event".into()))
        })
    }
}

impl Drop for ScanJob {
    fn drop(&mut self) {
        // RAII cancel (E12 §5.4): the worker observes the flag within
        // one directory and exits; no thread killing, no leaks. The
        // JoinHandle detaches — `Drop` must not block the UI thread.
        self.cancel.store(true, Ordering::SeqCst);
    }
}
