//! Work the workspace runs beside the UI thread. What takes long enough to be felt, such as
//! reading the devices of every project or checking the open note's document, is started
//! here and taken in when it is done, so the window answers meanwhile. The shell gives a
//! waker, called from the worker when a piece is done, and takes the work in when woken.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use beresta::issues::Issue;

use crate::devices::Devices;

/// The longest a test waits for one piece of work, past which it is taken to have failed.
const WAIT: Duration = Duration::from_secs(30);

/// What a piece of work came to.
#[derive(Debug)]
pub enum Done {
    /// The devices of the vault at `vault`, gathered for the card.
    Devices {
        /// The vault they were gathered in.
        vault: PathBuf,
        /// The card they fill.
        card: Devices,
    },
    /// The problems of the open note's document and the root of its project, as the
    /// `asked`-th asking found them.
    Problems {
        /// Which asking this answers, counted from one.
        asked: u64,
        /// The problems, and the root they are named from.
        found: (Vec<Issue>, PathBuf),
    },
}

/// Tells the shell, from the worker's thread, that work is done for it to take in.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// The work started and not yet taken in.
pub struct Work {
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    waker: Waker,
    running: usize,
}

impl Default for Work {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();

        Self {
            sender,
            receiver,
            waker: Arc::new(|| {}),
            running: 0,
        }
    }
}

impl Work {
    /// Has `waker` called each time a piece of work is done.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = waker;
    }

    /// Runs `job` on a thread of its own.
    pub fn start(&mut self, job: impl FnOnce() -> Done + Send + 'static) {
        let sender = self.sender.clone();
        let waker = Arc::clone(&self.waker);
        self.running += 1;
        std::thread::spawn(move || {
            // The workspace is gone only when the app is closing.
            drop(sender.send(job()));
            waker();
        });
    }

    /// What is done, without waiting for what is not.
    pub fn finished(&mut self) -> Vec<Done> {
        let done: Vec<Done> = self.receiver.try_iter().collect();
        self.running = self.running.saturating_sub(done.len());

        done
    }

    /// Waits for every piece running, and gives what they came to; a piece that never
    /// finishes, its thread having panicked, is given up on.
    pub fn wait(&mut self) -> Vec<Done> {
        let done: Vec<Done> = (0..self.running)
            .map_while(|_| self.receiver.recv_timeout(WAIT).ok())
            .collect();
        self.running = 0;

        done
    }

    /// Whether any work is still running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn work_is_done_beside_the_caller_and_wakes_the_shell_once_a_piece() {
        let woken = Arc::new(AtomicUsize::new(0));
        let mut work = Work::default();
        let counted = Arc::clone(&woken);
        work.set_waker(Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        let (release, held) = mpsc::channel::<()>();
        work.start(move || {
            held.recv().ok();
            Done::Problems {
                asked: 1,
                found: (Vec::new(), PathBuf::from("/a")),
            }
        });
        assert!(work.finished().is_empty(), "it has not finished");
        assert!(work.is_running());
        release.send(()).expect("released");
        let done = work.wait();
        assert!(matches!(done[..], [Done::Problems { asked: 1, .. }]));
        assert!(!work.is_running());
        // The waker is called after the result is sent, so by now or soon after.
        let start = std::time::Instant::now();
        while woken.load(Ordering::SeqCst) == 0 && start.elapsed() < WAIT {
            std::thread::yield_now();
        }
        assert_eq!(woken.load(Ordering::SeqCst), 1);
    }
}
