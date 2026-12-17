//! An installation as the window follows it: the installer's events turned
//! into each group's state and progress, and the command output for the
//! details view.

use crate::protocol::{Event, Stage, Step};

/// The details view keeps the most recent output.
const LOG_LIMIT: usize = 256 * 1024;
/// A group's bar: downloading fills this share, installing the rest.
const DOWNLOAD_SHARE: f32 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupState {
    Waiting,
    Working,
    Complete,
    Incomplete,
}

#[derive(Debug, Clone)]
pub(crate) struct GroupProgress {
    pub(crate) id: String,
    pub(crate) state: GroupState,
    /// 0 to 1, never going back.
    pub(crate) fraction: f32,
}

/// How an installation ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ending {
    /// Authorisation was refused or dismissed: nothing was installed.
    Cancelled,
    /// The installer could not start or failed before it began; the detail
    /// is the technical reason.
    NotStarted(String),
    /// It ran; each group says whether it is complete.
    Ran,
}

#[derive(Debug, Clone)]
pub(crate) struct Installation {
    pub(crate) groups: Vec<GroupProgress>,
    pub(crate) started: bool,
    current: Option<usize>,
    download: f32,
    install: f32,
    pub(crate) step: Option<Step>,
    /// APT's own description of what it is doing, shown as given.
    pub(crate) activity: String,
    pub(crate) log: String,
}

impl Installation {
    pub(crate) fn new(ids: &[String]) -> Self {
        Installation {
            groups: ids
                .iter()
                .map(|id| GroupProgress {
                    id: id.clone(),
                    state: GroupState::Waiting,
                    fraction: 0.0,
                })
                .collect(),
            started: false,
            current: None,
            download: 0.0,
            install: 0.0,
            step: None,
            activity: String::new(),
            log: String::new(),
        }
    }

    /// Apply an event. True if the group list changed shape (a group began
    /// or finished), which the window shows at once.
    pub(crate) fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Started => {
                self.started = true;
                true
            }
            Event::Group { index } => {
                self.current = Some(index);
                self.download = 0.0;
                self.install = 0.0;
                self.activity.clear();
                if let Some(group) = self.groups.get_mut(index) {
                    group.state = GroupState::Working;
                }
                true
            }
            Event::Step { step } => {
                self.append(&format!("▶ {}", describe(&step)));
                self.step = Some(step);
                false
            }
            Event::Progress {
                stage,
                percent,
                text,
            } => {
                let percent = percent.clamp(0.0, 100.0);
                match stage {
                    Stage::Download => self.download = percent,
                    Stage::Install => {
                        self.download = 100.0;
                        self.install = percent;
                    }
                }
                let fraction = (DOWNLOAD_SHARE * self.download
                    + (1.0 - DOWNLOAD_SHARE) * self.install)
                    / 100.0;
                if let Some(group) = self.current.and_then(|index| self.groups.get_mut(index)) {
                    // A group runs APT more than once: the bar never goes back.
                    group.fraction = group.fraction.max(fraction);
                }
                self.activity = text;
                false
            }
            Event::Output { line } => {
                self.append(&line);
                false
            }
            Event::Finished { index, complete } => {
                if let Some(group) = self.groups.get_mut(index) {
                    group.state = if complete {
                        GroupState::Complete
                    } else {
                        GroupState::Incomplete
                    };
                    group.fraction = 1.0;
                }
                true
            }
        }
    }

    /// The installer exited with `code` (None: killed, or could not run, with
    /// `error`). Groups it did not finish are incomplete.
    pub(crate) fn exited(&mut self, code: Option<i32>, error: Option<String>) -> Ending {
        self.step = None;
        self.activity.clear();
        for group in &mut self.groups {
            if matches!(group.state, GroupState::Waiting | GroupState::Working) {
                group.state = GroupState::Incomplete;
            }
        }
        if self.started {
            return Ending::Ran;
        }
        // pkexec: 126 when the dialogue is dismissed, 127 when not allowed.
        match (code, error) {
            (_, Some(error)) => Ending::NotStarted(error),
            (Some(126 | 127), None) => Ending::Cancelled,
            (_, None) => Ending::NotStarted(
                self.log
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or_default()
                    .to_owned(),
            ),
        }
    }

    /// Progress over all groups, 0 to 1.
    pub(crate) fn fraction(&self) -> f32 {
        if self.groups.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.groups.iter().map(|group| group.fraction).sum();
        #[allow(clippy::cast_precision_loss)] // A handful of groups.
        let count = self.groups.len() as f32;
        sum / count
    }

    pub(crate) fn complete_count(&self) -> usize {
        self.groups
            .iter()
            .filter(|group| group.state == GroupState::Complete)
            .count()
    }

    /// Groups that are not complete, to keep selected or try again.
    pub(crate) fn incomplete(&self) -> Vec<String> {
        self.groups
            .iter()
            .filter(|group| group.state != GroupState::Complete)
            .map(|group| group.id.clone())
            .collect()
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
        Step::Configure => "Configuring".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> Installation {
        Installation::new(&["tools".to_owned(), "media".to_owned()])
    }

    #[test]
    fn progress_moves_forward() {
        let mut run = run();
        assert!(run.apply(Event::Started));
        run.apply(Event::Group { index: 0 });
        run.apply(Event::Progress {
            stage: Stage::Download,
            percent: 50.0,
            text: "File 1 of 2".into(),
        });
        assert!((run.groups[0].fraction - 0.2).abs() < 1e-6);
        run.apply(Event::Progress {
            stage: Stage::Install,
            percent: 50.0,
            text: "Installing vim".into(),
        });
        assert!((run.groups[0].fraction - 0.7).abs() < 1e-6);
        assert_eq!(run.activity, "Installing vim");
        // A second APT command starts again at zero; the bar does not.
        run.apply(Event::Progress {
            stage: Stage::Download,
            percent: 0.0,
            text: String::new(),
        });
        assert!((run.groups[0].fraction - 0.7).abs() < 1e-6);
        run.apply(Event::Finished {
            index: 0,
            complete: true,
        });
        assert!((run.fraction() - 0.5).abs() < 1e-6);
        assert_eq!(run.exited(Some(1), None), Ending::Ran);
        assert_eq!(run.groups[1].state, GroupState::Incomplete);
        assert_eq!(
            (run.complete_count(), run.incomplete()),
            (1, vec!["media".to_owned()])
        );
    }

    #[test]
    fn refused_or_failed_before_starting() {
        assert_eq!(run().exited(Some(126), None), Ending::Cancelled);
        let mut failed = run();
        failed.apply(Event::Output {
            line: "pkexec: no agent".into(),
        });
        assert_eq!(
            failed.exited(Some(1), None),
            Ending::NotStarted("pkexec: no agent".into())
        );
        assert_eq!(
            run().exited(None, Some("No such file".into())),
            Ending::NotStarted("No such file".into())
        );
    }

    #[test]
    fn the_log_keeps_the_latest_lines() {
        let mut run = run();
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
