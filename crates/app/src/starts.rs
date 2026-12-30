//! What later starts of the program ask for.

use std::{
    collections::VecDeque,
    future::poll_fn,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    task::{Poll, Waker},
};

use win::single_instance::Receiver;

#[derive(Default)]
struct Waiting {
    lines: VecDeque<Vec<PathBuf>>,
    waker: Option<Waker>,
}

/// The end of [`Starts`] that takes the command lines, in any thread and without GPUI.
#[derive(Clone, Default)]
pub struct Line(Arc<Mutex<Waiting>>);

impl Line {
    pub fn send(&self, files: Vec<PathBuf>) {
        let waker = {
            let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            waiting.lines.push_back(files);
            waiting.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    async fn next(&self) -> Vec<PathBuf> {
        poll_fn(|cx| {
            let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(files) = waiting.lines.pop_front() {
                return Poll::Ready(files);
            }
            waiting.waker = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }
}

/// Later starts reach this program until it is dropped.
pub struct Starts {
    pub _receiver: Receiver,
    pub line: Line,
}

impl Starts {
    /// Waits without looking again and again: whoever clicks a file sees it at once, and an idle program does nothing.
    pub async fn next(&self) -> Vec<PathBuf> {
        self.line.next().await
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        sync::atomic::{AtomicUsize, Ordering},
        task::{Context, Wake},
    };

    use super::*;

    #[derive(Default)]
    struct Count(AtomicUsize);
    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_line_wakes_the_one_who_waits_and_none_is_lost() {
        let (line, count) = (Line::default(), Arc::new(Count::default()));
        let waker = Waker::from(count.clone());
        let mut cx = Context::from_waker(&waker);
        let mut next = pin!(line.next());
        assert!(next.as_mut().poll(&mut cx).is_pending());
        std::thread::scope(|scope| _ = scope.spawn(|| line.send(vec!["a".into()])));
        line.send(vec!["b".into()]);
        assert_eq!(count.0.load(Ordering::Relaxed), 1);
        assert_eq!(next.as_mut().poll(&mut cx), Poll::Ready(vec!["a".into()]));
        assert_eq!(pin!(line.next()).poll(&mut cx), Poll::Ready(vec!["b".into()]));
    }
}
