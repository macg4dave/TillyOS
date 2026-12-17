//! What the privileged installer tells the window: one JSON [`Event`] per
//! line on its standard output (`install --report`). Anything else on the
//! stream, such as a message from pkexec, is command output.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub(crate) enum Event {
    /// Authorised: work on the requested apps has begun.
    Started,
    /// The requested app at `index` is next.
    App {
        index: usize,
    },
    /// A step of the current app (or, before the first, of the whole run).
    Step {
        step: Step,
    },
    Transfer {
        package: String,
        bytes: u64,
        total: u64,
        rate: u64,
    },
    TransferEnded {
        package: String,
    },
    /// APT's progress through its current command.
    Progress {
        stage: Stage,
        percent: f32,
        text: String,
    },
    /// A line of command output, for the details view.
    Output {
        line: String,
    },
    /// Removing the app at `index` would also remove these other packages,
    /// so it was not removed.
    Blocked {
        index: usize,
        packages: Vec<String>,
    },
    /// The app at `index` is done; `complete` if all of it is installed (or,
    /// when removing, all of it is gone).
    Finished {
        index: usize,
        complete: bool,
    },
}

/// The steps the installer reports. The window words them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", content = "name", rename_all = "kebab-case")]
pub(crate) enum Step {
    RefreshLists,
    AddRepository(String),
    DownloadRelease(String),
    InstallPackages,
    RemovePackages,
    Configure,
}

/// APT's two stages: downloading, then dpkg unpacking and configuring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Stage {
    Download,
    Install,
}

impl Event {
    pub(crate) fn to_line(&self) -> String {
        // Serialising these types cannot fail: no maps with non-string keys.
        serde_json::to_string(self).unwrap_or_default()
    }

    pub(crate) fn from_line(line: &str) -> Event {
        serde_json::from_str(line).unwrap_or_else(|_| Event::Output {
            line: line.to_owned(),
        })
    }
}

/// A line of APT's status output (`-o APT::Status-Fd=1`):
/// `dlstatus:N:PERCENT:TEXT`, `pmstatus:PACKAGE:PERCENT:TEXT` or
/// `pmerror:PACKAGE:PERCENT:TEXT`. Package names can contain a colon
/// (`libc6:arm64`), so the percentage is the first all-numeric field.
/// Other lines are ordinary output.
pub(crate) fn apt_status(line: &str) -> Event {
    parse_apt_status(line).unwrap_or_else(|| Event::Output {
        line: line.to_owned(),
    })
}

fn parse_apt_status(line: &str) -> Option<Event> {
    let (kind, rest) = line.split_once(':')?;
    let stage = match kind {
        "dlstatus" => Stage::Download,
        "pmstatus" | "pmerror" => Stage::Install,
        _ => return None,
    };
    let fields: Vec<&str> = rest.split(':').collect();
    let at = (1..fields.len().saturating_sub(1)).find(|&index| {
        let field = fields[index];
        !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    })?;
    let percent: f32 = fields[at].parse().ok()?;
    let text = fields[at + 1..].join(":");
    Some(if kind == "pmerror" {
        Event::Output { line: text }
    } else {
        Event::Progress {
            stage,
            percent,
            text,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_survive_the_stream() {
        for event in [
            Event::Started,
            Event::App { index: 1 },
            Event::Blocked {
                index: 0,
                packages: vec!["task-gnome-desktop".into()],
            },
            Event::Step {
                step: Step::AddRepository("vscode".into()),
            },
            Event::Step {
                step: Step::InstallPackages,
            },
            Event::Step {
                step: Step::RemovePackages,
            },
            Event::Progress {
                stage: Stage::Download,
                percent: 12.5,
                text: "File 3 of 40".into(),
            },
            Event::Output {
                line: "Setting up vlc\twith a tab\nand a break".into(),
            },
            Event::Finished {
                index: 0,
                complete: false,
            },
        ] {
            let line = event.to_line();
            assert!(!line.contains('\n'));
            assert_eq!(Event::from_line(&line), event);
        }
        assert_eq!(
            Event::from_line("Error executing command as another user"),
            Event::Output {
                line: "Error executing command as another user".into()
            }
        );
    }

    #[test]
    fn apt_status_lines() {
        assert_eq!(
            apt_status("dlstatus:3:12.5:Retrieving file 3 of 40"),
            Event::Progress {
                stage: Stage::Download,
                percent: 12.5,
                text: "Retrieving file 3 of 40".into()
            }
        );
        assert_eq!(
            apt_status("pmstatus:libc6:arm64:42.5:Installing libc6:arm64"),
            Event::Progress {
                stage: Stage::Install,
                percent: 42.5,
                text: "Installing libc6:arm64".into()
            }
        );
        assert_eq!(
            apt_status("pmerror:vlc:50:subprocess failed"),
            Event::Output {
                line: "subprocess failed".into()
            }
        );
        for line in ["Setting up vlc (3.0) ...", "pmconffile:/etc/x:'a' 'b' 1"] {
            assert_eq!(apt_status(line), Event::Output { line: line.into() });
        }
    }
}
