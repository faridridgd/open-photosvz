//! A tiny blocking job queue shared between the UI thread and worker threads.
//!
//! Newest jobs are served first (LIFO), which is what an interactive viewer
//! wants: the thumbnail that just scrolled into view matters more than one that
//! scrolled out of view a second ago. Stale jobs can be dropped in bulk.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

struct Inner<T> {
    queue: VecDeque<T>,
    closed: bool,
}

pub struct JobQueue<T> {
    inner: Arc<(Mutex<Inner<T>>, Condvar)>,
}

impl<T> Clone for JobQueue<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> Default for JobQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> JobQueue<T> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(Inner {
                    queue: VecDeque::new(),
                    closed: false,
                }),
                Condvar::new(),
            )),
        }
    }

    pub fn push(&self, job: T) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut g) = lock.lock() {
            g.queue.push_back(job);
            cv.notify_one();
        }
    }

    /// Removes every queued job.
    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.0.lock() {
            g.queue.clear();
        }
    }

    /// Removes queued jobs for which `keep` returns `false`.
    pub fn retain(&self, keep: impl FnMut(&T) -> bool) {
        if let Ok(mut g) = self.inner.0.lock() {
            g.queue.retain(keep);
        }
    }

    pub fn len(&self) -> usize {
        self.inner.0.lock().map(|g| g.queue.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Blocks until a job is available. Returns `None` once the queue is closed.
    pub fn pop_blocking(&self) -> Option<T> {
        let (lock, cv) = &*self.inner;
        let mut g = lock.lock().ok()?;
        loop {
            if g.closed {
                return None;
            }
            if let Some(job) = g.queue.pop_back() {
                return Some(job);
            }
            g = cv.wait(g).ok()?;
        }
    }

    /// Wakes all workers and makes `pop_blocking` return `None`.
    pub fn close(&self) {
        let (lock, cv) = &*self.inner;
        if let Ok(mut g) = lock.lock() {
            g.closed = true;
            cv.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_job_first_and_close() {
        let q = JobQueue::new();
        q.push(1);
        q.push(2);
        assert_eq!(q.pop_blocking(), Some(2));
        assert_eq!(q.pop_blocking(), Some(1));
        q.close();
        assert_eq!(q.pop_blocking(), None);
    }

    #[test]
    fn retain_drops_jobs() {
        let q = JobQueue::new();
        for i in 0..5 {
            q.push(i);
        }
        q.retain(|v| v % 2 == 0);
        assert_eq!(q.len(), 3);
    }
}
