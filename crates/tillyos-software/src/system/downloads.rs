//! Independent, checksum-pinned files only. APT installs on the caller's thread.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::{Cmd, Command, Error, Event, Result, TempDir, emit};
use tillyos::apps::Release;

const SLOTS: usize = 2;
type Answer = Result<TempDir>;
type Work = (Release, mpsc::Sender<Answer>);

#[derive(Default)]
pub(super) struct Pool {
    sender: Option<mpsc::Sender<Work>>,
    results: BTreeMap<String, mpsc::Receiver<Answer>>,
    workers: Vec<thread::JoinHandle<()>>,
}

impl Pool {
    pub(super) fn start(releases: Vec<Release>, report: bool) -> Self {
        let mut pool = Self::default();
        if !releases.is_empty() {
            pool.launch(move |release| download(release, report));
            for release in releases {
                pool.enqueue(release);
            }
        }
        pool
    }

    fn launch(&mut self, fetch: impl Fn(&Release) -> Answer + Send + Sync + 'static) {
        let (sender, receiver) = mpsc::channel::<Work>();
        self.sender = Some(sender);
        let queue = Arc::new(Mutex::new(receiver));
        let fetch = Arc::new(fetch);
        for _ in 0..SLOTS {
            let queue = Arc::clone(&queue);
            let fetch = Arc::clone(&fetch);
            self.workers.push(thread::spawn(move || {
                loop {
                    let work = queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .recv();
                    let Ok((release, reply)) = work else { break };
                    let _ = reply.send(fetch(&release));
                }
            }));
        }
    }

    fn enqueue(&mut self, release: Release) {
        let (reply, result) = mpsc::channel();
        self.results.insert(release.package.clone(), result);
        if let Some(sender) = &self.sender {
            let _ = sender.send((release, reply));
        }
    }

    pub(super) fn take(&mut self, release: &Release, report: bool) -> Answer {
        // A version check may have failed transiently during prefetch.
        if self.sender.is_none() {
            self.launch(move |release| download(release, report));
        }
        if !self.results.contains_key(&release.package) {
            self.enqueue(release.clone());
        }
        self.results
            .remove(&release.package)
            .and_then(|rx| rx.recv().ok())
            .ok_or_else(|| Error::invalid("Download worker stopped"))?
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.sender.take();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn download(release: &Release, report: bool) -> Answer {
    let dir = TempDir::new("tillyos-software-")?;
    let path = dir.path().join(format!("{}.deb", release.package));
    let command = Command::download(release, &path);
    let run = || {
        Cmd::new(command.program)
            .args(&command.args)
            .env("LC_ALL", "C.UTF-8")
            .run()
    };
    if report {
        // Average over up to five seconds to smooth bursty writes.
        let mut samples = std::collections::VecDeque::new();
        let result = thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            scope.spawn(move || {
                let _ = tx.send(run());
            });
            loop {
                let bytes = path.metadata().map_or(0, |m| m.len());
                let now = Instant::now();
                if samples
                    .back()
                    .is_some_and(|&(_, previous)| bytes < previous)
                {
                    samples.clear();
                }
                samples.push_back((now, bytes));
                let (last, previous) = samples[0];
                let elapsed = now.duration_since(last).as_secs_f64().max(0.001);
                let rate = ((bytes - previous) as f64 / elapsed) as u64;
                if samples.len() > 5 {
                    samples.pop_front();
                }
                emit(&Event::Transfer {
                    package: release.package.clone(),
                    bytes,
                    total: release.bytes,
                    rate,
                });
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(outcome) => break outcome,
                    Err(mpsc::RecvTimeoutError::Timeout) => (),
                    Err(_) => break Err(Error::invalid("Download interrupted")),
                }
            }
        });
        emit(&Event::TransferEnded {
            package: release.package.clone(),
        });
        result?;
    } else {
        run()?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_slots_and_independent_results() -> Result<()> {
        let mut pool = Pool::default();
        let (started, events) = mpsc::channel();
        pool.launch(move |release| {
            let (resume, wait) = mpsc::channel();
            started
                .send((release.package.clone(), resume))
                .map_err(|_| Error::invalid("test stopped"))?;
            wait.recv_timeout(Duration::from_secs(5))
                .map_err(|_| Error::invalid("not resumed"))?;
            if release.package == "bad" {
                return Err(Error::invalid("hash mismatch"));
            }
            TempDir::new("download-test-")
        });
        let release = |name: &str| Release {
            package: name.into(),
            version: String::new(),
            url: String::new(),
            bytes: 1,
            sha256: String::new(),
            environment: BTreeMap::new(),
        };
        for name in ["slow", "bad", "third"] {
            pool.enqueue(release(name));
        }
        let next = || {
            events
                .recv_timeout(Duration::from_secs(2))
                .map_err(|_| Error::invalid("missing download"))
        };
        let mut active = BTreeMap::from([next()?, next()?]);
        assert!(active.contains_key("slow") && active.contains_key("bad"));
        assert_eq!(pool.workers.len(), 2);
        let resume =
            |sender: mpsc::Sender<()>| sender.send(()).map_err(|_| Error::invalid("worker exited"));
        resume(
            active
                .remove("bad")
                .ok_or_else(|| Error::invalid("missing worker"))?,
        )?;
        assert!(pool.take(&release("bad"), false).is_err());
        let (name, third) = next()?;
        assert_eq!(name, "third");
        resume(third)?;
        pool.take(&release("third"), false)?;
        resume(
            active
                .remove("slow")
                .ok_or_else(|| Error::invalid("missing worker"))?,
        )?;
        pool.take(&release("slow"), false)?;
        Ok(())
    }
}
