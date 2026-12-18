//! A running install or removal as the window follows it: the installer's
//! events turned into each app's state, progress and problem, and the
//! command output for the details view.

use crate::install::Action;
use crate::problem::{self, Problem};
use crate::protocol::{Event, Stage, Step};

/// The details view keeps the most recent output.
const LOG_LIMIT: usize = 256 * 1024;
/// An app's bar: downloading fills this share, installing the rest.
const DOWNLOAD_SHARE: f32 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemState {
    Waiting,
    Working,
    Complete,
    Incomplete,
}

#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) state: ItemState,
    /// 0 to 1, never going back.
    pub(crate) fraction: f32,
    /// Why it did not finish, once known.
    pub(crate) problem: Option<Problem>,
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The authorisation prompt was dismissed.
    Cancelled,
    /// The installer could not start or failed before it began; the detail
    /// is the technical reason.
    NotStarted(String),
    /// It ran; each app says whether it is complete.
    Ran,
}

/// One run of the privileged installer: some apps to install, or some to
/// remove.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub(crate) action: Action,
    pub(crate) items: Vec<Item>,
    pub(crate) started: bool,
    current: Option<usize>,
    pub(crate) step: Option<Step>,
    transfers: std::collections::BTreeMap<String, String>,
    pub(crate) log: String,
}

impl Job {
    pub(crate) fn new(action: Action, ids: &[String]) -> Self {
        Job {
            action,
            items: ids
                .iter()
                .map(|id| Item {
                    id: id.clone(),
                    state: ItemState::Waiting,
                    fraction: 0.0,
                    problem: None,
                })
                .collect(),
            started: false,
            current: None,
            step: None,
            transfers: Default::default(),
            log: String::new(),
        }
    }

    pub(crate) fn transfers(&self) -> String {
        self.transfers
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub(crate) fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// The app being worked on now.
    pub(crate) fn current(&self) -> Option<&Item> {
        self.current
            .and_then(|index| self.items.get(index))
            .filter(|item| item.state == ItemState::Working)
    }

    /// Apply an event. True if an app's state changed, which the window
    /// shows at once.
    pub(crate) fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Started => {
                self.started = true;
                true
            }
            Event::App { index } => {
                self.current = Some(index);
                self.step = None;
                if let Some(item) = self.items.get_mut(index) {
                    item.state = ItemState::Working;
                }
                true
            }
            Event::Transfer {
                package,
                bytes,
                total,
                rate,
            } => {
                let mb = bytes as f64 / 1e6;
                let mut text = format!("{package}  {mb:.1} MB");
                if total > 0 {
                    let fraction = bytes.min(total) as f32 / total as f32;
                    text = format!(
                        "{package}  {:.0}%  ·  {mb:.1} / {:.1} MB",
                        fraction * 100.0,
                        total as f64 / 1e6
                    );
                    if matches!(&self.step, Some(Step::DownloadRelease(name)) if name == &package)
                        && let Some(item) = self.current_mut()
                    {
                        item.fraction = item.fraction.max(DOWNLOAD_SHARE * fraction);
                    }
                }
                if rate > 0 {
                    let speed = if rate >= 1_000_000 {
                        format!("{:.1} MB/s", rate as f64 / 1e6)
                    } else {
                        format!("{:.1} KB/s", rate as f64 / 1e3)
                    };
                    text.push_str(&format!("  ·  {speed}"));
                    if total > bytes {
                        let seconds = (total - bytes).div_ceil(rate);
                        text.push_str(&format!(
                            "  ·  ~{}m {:02}s left",
                            seconds / 60,
                            seconds % 60
                        ));
                    }
                } else if bytes > 0 {
                    text.push_str("  ·  0 KB/s");
                }
                self.transfers.insert(package, text);
                true
            }
            Event::TransferEnded { package } => {
                self.transfers.remove(&package);
                true
            }
            Event::Step { step } => {
                self.append(&format!("▶ {}", describe(&step)));
                let refresh = matches!(step, Step::RefreshLists | Step::AddRepository(_))
                    || matches!(self.step, Some(Step::AddRepository(_)));
                self.step = Some(step);
                // APT may be silent for a while after starting an update.
                refresh
            }
            Event::Progress { stage, percent, .. } => {
                // Installing the repository package can reach 100% before
                // APT has even started downloading the application.
                if matches!(self.step, Some(Step::AddRepository(_))) {
                    return false;
                }
                let progress = percent.clamp(0.0, 100.0) / 100.0;
                let fraction = match stage {
                    Stage::Download => DOWNLOAD_SHARE * progress,
                    Stage::Install => DOWNLOAD_SHARE + (1.0 - DOWNLOAD_SHARE) * progress,
                };
                if let Some(item) = self.current_mut() {
                    // An app runs APT more than once: the bar never goes back.
                    item.fraction = item.fraction.max(fraction);
                }
                false
            }
            Event::Output { line } => {
                let found = problem::from_line(&line);
                if let (Some(found), Some(item)) = (found, self.current_mut())
                    && (item.problem.is_none()
                        || (item.problem == Some(Problem::Network)
                            && matches!(found, Problem::Integrity | Problem::Unavailable)))
                {
                    item.problem = Some(found);
                }
                self.append(&line);
                false
            }
            Event::Blocked { index, packages } => {
                if let Some(item) = self.items.get_mut(index) {
                    item.problem = Some(if packages.is_empty() {
                        Problem::System
                    } else {
                        Problem::Needed(packages)
                    });
                }
                false
            }
            Event::Finished { index, complete } => {
                if let Some(item) = self.items.get_mut(index) {
                    item.fraction = 1.0;
                    if complete {
                        item.state = ItemState::Complete;
                        item.problem = None;
                    } else {
                        item.state = ItemState::Incomplete;
                        item.problem.get_or_insert(Problem::Unknown);
                    }
                }
                self.step = None;
                true
            }
        }
    }

    fn current_mut(&mut self) -> Option<&mut Item> {
        self.current.and_then(|index| self.items.get_mut(index))
    }

    /// The installer exited with `code` (None: killed, or could not run, with
    /// `error`). Apps it did not finish are incomplete.
    pub(crate) fn exited(&mut self, code: Option<i32>, error: Option<String>) -> Ending {
        self.step = None;
        let started = self.started;
        for item in &mut self.items {
            if matches!(item.state, ItemState::Waiting | ItemState::Working) {
                item.state = ItemState::Incomplete;
                if started {
                    item.problem.get_or_insert(Problem::Unknown);
                }
            }
        }
        if started {
            return Ending::Ran;
        }
        // pkexec: 126 when the dialogue is dismissed, 127 when not allowed.
        match (code, error) {
            (_, Some(error)) => Ending::NotStarted(error),
            (Some(126), None) => Ending::Cancelled,
            (_, None) => Ending::NotStarted(
                self.log
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or(if code == Some(127) {
                        "Authorisation failed."
                    } else {
                        "The installer did not start."
                    })
                    .to_owned(),
            ),
        }
    }

    pub(crate) fn prepend_log(&mut self, earlier: String) {
        let latest = std::mem::replace(&mut self.log, earlier);
        if !latest.is_empty() {
            self.append(&latest);
        }
    }

    fn append(&mut self, line: &str) {
        if !self.log.is_empty() {
            self.log.push('\n');
        }
        self.log.push_str(line);
        if self.log.len() > LOG_LIMIT {
            // Cut at the first line start that leaves the log within the limit.
            let over = self.log.len() - LOG_LIMIT;
            let cut = self.log.as_bytes()[over..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(self.log.len(), |at| over + at + 1);
            self.log.drain(..cut);
        }
    }
}

/// A step in the details log. The log is technical output, in English like
/// the commands' own; the window words the step itself in its own text.
fn describe(step: &Step) -> String {
    match step {
        Step::RefreshLists => "Refreshing package lists".into(),
        Step::AddRepository(name) => format!("Adding the {name} repository"),
        Step::DownloadRelease(package) => format!("Downloading {package}"),
        Step::InstallPackages => "Installing packages".into(),
        Step::RemovePackages => "Removing packages".into(),
        Step::Configure => "Configuring".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Job {
        Job::new(Action::Install, &["tools".to_owned(), "media".to_owned()])
    }

    #[test]
    fn concurrent_transfers_have_separate_rates_and_clear_on_finish() {
        let mut run = job();
        run.apply(Event::App { index: 0 });
        run.apply(Event::Step {
            step: Step::DownloadRelease("mail".into()),
        });
        for (package, rate) in [("mail", 100_000), ("other", 0)] {
            let event = Event::Transfer {
                package: package.into(),
                bytes: 6_000_000,
                total: 12_000_000,
                rate,
            };
            run.apply(Event::from_line(&event.to_line()));
        }
        assert_eq!(run.transfers().lines().count(), 2);
        assert!(
            run.transfers()
                .contains("50%  ·  6.0 / 12.0 MB  ·  100.0 KB/s  ·  ~1m 00s left")
        );
        assert!((run.items[0].fraction - 0.2).abs() < 0.001);
        run.apply(Event::TransferEnded {
            package: "mail".into(),
        });
        assert!(run.transfers().starts_with("other"));
        assert!(!run.transfers().contains("left"));
    }

    #[test]
    fn refresh_is_visible_until_the_first_app_starts() {
        let mut run = job();
        run.apply(Event::Started);
        assert!(run.apply(Event::Step {
            step: Step::RefreshLists
        }));
        assert_eq!(run.step, Some(Step::RefreshLists));
        assert!(run.apply(Event::App { index: 0 }));
        assert_eq!(run.step, None);
        assert_eq!(run.current().map(|item| item.id.as_str()), Some("tools"));
    }

    #[test]
    fn repository_setup_does_not_finish_the_apps_progress_bar() {
        let mut run = job();
        run.apply(Event::App { index: 0 });
        run.apply(Event::Step {
            step: Step::AddRepository("vscode".into()),
        });
        run.apply(crate::protocol::apt_status(
            "pmstatus:tillyos-repo-vscode:100:Installed",
        ));
        assert_eq!(run.items[0].fraction, 0.0);
        run.apply(Event::Step {
            step: Step::InstallPackages,
        });
        run.apply(crate::protocol::apt_status(
            "dlstatus:1:50:Downloading code",
        ));
        assert!((run.items[0].fraction - 0.2).abs() < 1e-6);
    }

    #[test]
    fn progress_moves_forward() {
        let mut run = job();
        assert!(run.apply(Event::Started));
        run.apply(Event::App { index: 0 });
        run.apply(Event::Progress {
            stage: Stage::Download,
            percent: 50.0,
            text: "File 1 of 2".into(),
        });
        assert!((run.items[0].fraction - 0.2).abs() < 1e-6);
        run.apply(Event::Progress {
            stage: Stage::Install,
            percent: 50.0,
            text: "Installing vim".into(),
        });
        assert!((run.items[0].fraction - 0.7).abs() < 1e-6);
        assert_eq!(run.current().map(|item| item.id.as_str()), Some("tools"));
        // A second APT command starts again at zero; the bar does not.
        run.apply(Event::Progress {
            stage: Stage::Download,
            percent: 0.0,
            text: String::new(),
        });
        assert!((run.items[0].fraction - 0.7).abs() < 1e-6);
        run.apply(Event::Finished {
            index: 0,
            complete: true,
        });
        assert_eq!(run.exited(Some(1), None), Ending::Ran);
        assert_eq!(run.items[0].state, ItemState::Complete);
        assert_eq!(run.items[1].state, ItemState::Incomplete);
        assert_eq!(run.items[1].problem, Some(Problem::Unknown));
    }

    #[test]
    fn verification_errors_override_generic_download_failures() {
        let mut run = job();
        run.apply(Event::App { index: 0 });
        for line in [
            "E: Failed to fetch app.deb",
            "  Hash Sum mismatch",
            "E: Download Failed",
        ] {
            run.apply(Event::Output { line: line.into() });
        }
        run.apply(Event::Finished {
            index: 0,
            complete: false,
        });
        assert_eq!(run.items[0].problem, Some(Problem::Integrity));
    }

    #[test]
    fn failures_are_explained() {
        let mut run = job();
        run.apply(Event::Started);
        run.apply(Event::App { index: 0 });
        run.apply(Event::Output {
            line: "E: Failed to fetch https://deb.debian.org/x.deb  Could not resolve 'deb.debian.org'"
                .into(),
        });
        run.apply(Event::Finished {
            index: 0,
            complete: false,
        });
        assert_eq!(run.items[0].problem, Some(Problem::Network));
        run.apply(Event::App { index: 1 });
        run.apply(Event::Blocked {
            index: 1,
            packages: vec!["task-xfce-desktop".into()],
        });
        run.apply(Event::Finished {
            index: 1,
            complete: false,
        });
        assert_eq!(
            run.items[1].problem,
            Some(Problem::Needed(vec!["task-xfce-desktop".into()]))
        );
    }

    #[test]
    fn refused_or_failed_before_starting() {
        assert_eq!(job().exited(Some(126), None), Ending::Cancelled);
        let mut failed = job();
        failed.apply(Event::Output {
            line: "pkexec: no agent".into(),
        });
        assert_eq!(
            failed.exited(Some(127), None),
            Ending::NotStarted("pkexec: no agent".into())
        );
        assert_eq!(failed.items[0].problem, None, "nothing was tried");
        for code in [Some(127), Some(1), None] {
            assert!(
                matches!(job().exited(code, None), Ending::NotStarted(reason) if !reason.is_empty())
            );
        }
        assert_eq!(
            job().exited(None, Some("No such file".into())),
            Ending::NotStarted("No such file".into())
        );
    }

    #[test]
    fn the_log_keeps_the_latest_lines() {
        let mut run = job();
        for line in 0..20_000 {
            run.apply(Event::Output {
                line: format!("line {line} ✓"),
            });
        }
        assert!(run.log.len() <= LOG_LIMIT);
        assert!(run.log.starts_with("line "));
        assert!(run.log.ends_with("line 19999 ✓"));
    }
}
