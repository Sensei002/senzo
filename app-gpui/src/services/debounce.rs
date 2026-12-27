//! Cancellable debounce helper for local search and similar typing flows.
//!
//! Every new schedule aborts the previous Tokio task; explicit cancellation is
//! used when a search is submitted, cleared or the application shuts down.
#![allow(dead_code)]

use std::{
    future::Future,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use tokio::task::JoinHandle;

#[derive(Default)]
pub struct DebouncedTask {
    task: Mutex<Option<JoinHandle<()>>>,
}

impl DebouncedTask {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancels any in-flight task and spawns `future` after `delay`.
    pub fn schedule<F>(&self, delay: Duration, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.cancel();
        let handle = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            future.await;
        });
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
    }

    pub fn cancel(&self) {
        if let Some(handle) = self
            .task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            handle.abort();
        }
    }

    pub fn is_scheduled(&self) -> bool {
        self.task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }
}

impl Drop for DebouncedTask {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    #[tokio::test]
    async fn new_schedule_cancels_previous_delivery() {
        let debounce = DebouncedTask::new();
        let counter = Arc::new(AtomicUsize::new(0));
        let first = Arc::clone(&counter);
        debounce.schedule(Duration::from_millis(40), async move {
            first.fetch_add(100, Ordering::SeqCst);
        });
        let second = Arc::clone(&counter);
        debounce.schedule(Duration::from_millis(60), async move {
            second.fetch_add(1, Ordering::SeqCst);
        });
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn explicit_cancel_prevents_delivery_and_clears_state() {
        let debounce = DebouncedTask::new();
        let counter = Arc::new(AtomicUsize::new(0));
        let task_counter = Arc::clone(&counter);
        debounce.schedule(Duration::from_millis(80), async move {
            task_counter.fetch_add(1, Ordering::SeqCst);
        });
        assert!(debounce.is_scheduled());
        debounce.cancel();
        assert!(!debounce.is_scheduled());
        tokio::time::sleep(Duration::from_millis(120)).await;
        assert_eq!(counter.load(Ordering::SeqCst), 0);
    }
}
