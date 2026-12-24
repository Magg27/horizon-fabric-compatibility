use std::thread::{self, JoinHandle};

pub struct SnapshotJob<T> {
    task: Option<JoinHandle<T>>,
    discard: bool,
}

impl<T> Default for SnapshotJob<T> {
    fn default() -> Self {
        Self {
            task: None,
            discard: false,
        }
    }
}

impl<T: Send + 'static> SnapshotJob<T> {
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn start(&mut self, extract: impl FnOnce() -> T + Send + 'static) -> std::io::Result<bool> {
        if self.busy() {
            return Ok(false);
        }
        self.task = Some(
            thread::Builder::new()
                .name("Fabric extraction".into())
                .spawn(extract)?,
        );
        self.discard = false;
        Ok(true)
    }

    pub fn invalidate(&mut self) {
        self.discard = true;
    }

    pub fn poll(&mut self) -> Option<thread::Result<T>> {
        if !self.task.as_ref()?.is_finished() {
            return None;
        }
        let result = self.task.take()?.join();
        if self.discard && result.is_ok() {
            None
        } else {
            Some(result)
        }
    }

    pub fn finish(&mut self) {
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

impl<T> Drop for SnapshotJob<T> {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn extraction_does_not_block_or_queue_and_stale_results_are_discarded() {
        let (release, wait) = mpsc::channel();
        let mut job = SnapshotJob::default();
        assert!(
            job.start(move || {
                wait.recv().unwrap();
                1
            })
            .unwrap()
        );
        assert!(job.poll().is_none());
        assert!(!job.start(|| 2).unwrap());
        job.invalidate();
        release.send(()).unwrap();
        let limit = Instant::now() + Duration::from_secs(2);
        while job.busy() {
            assert!(Instant::now() < limit);
            assert!(job.poll().is_none());
            thread::yield_now();
        }
        assert!(job.start(|| 3).unwrap());
        loop {
            assert!(Instant::now() < limit);
            if let Some(value) = job.poll() {
                assert_eq!(value.unwrap(), 3);
                break;
            }
            thread::yield_now();
        }
    }
}
