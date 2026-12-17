//! The single way this crate runs external tools: status is always checked
//! and stderr is kept in the error.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Error, IoContext, Result};

pub struct Cmd {
    program: String,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    envs: Vec<(OsString, OsString)>,
    stdin: Option<Vec<u8>>,
    expected_exit: i32,
}

impl Cmd {
    pub fn new(program: &str) -> Self {
        Cmd {
            program: program.to_owned(),
            args: Vec::new(),
            cwd: None,
            envs: Vec::new(),
            stdin: None,
            expected_exit: 0,
        }
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    pub fn cwd(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }

    pub fn env(mut self, key: &str, value: impl AsRef<OsStr>) -> Self {
        self.envs.push((key.into(), value.as_ref().to_owned()));
        self
    }

    pub fn stdin(mut self, data: Vec<u8>) -> Self {
        self.stdin = Some(data);
        self
    }

    /// Require exactly this exit code (for example timeout's 124), not success.
    pub fn expect_exit(mut self, code: i32) -> Self {
        self.expected_exit = code;
        self
    }

    /// Run and return stdout.
    pub fn output(self) -> Result<Vec<u8>> {
        self.execute(Stdio::piped())
    }

    /// Run and return stdout as UTF-8 text.
    pub fn text(self) -> Result<String> {
        let program = self.program.clone();
        String::from_utf8(self.output()?).map_err(|_| Error::Command {
            program,
            detail: "output is not UTF-8".into(),
        })
    }

    /// Run, discarding stdout.
    pub fn run(self) -> Result<()> {
        self.execute(Stdio::null()).map(drop)
    }

    /// Run with stdout written to `path`.
    pub fn stdout_to(self, path: &Path) -> Result<()> {
        let file = File::create(path).at(path)?;
        self.execute(Stdio::from(file)).map(drop)
    }

    /// Run with stdout and stderr shown live on the terminal, for long builds.
    pub fn stream(self) -> Result<()> {
        let mut command = self.command();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        let status = command
            .status()
            .map_err(|e| self.failed(format!("cannot start: {e}")))?;
        if status.code() != Some(self.expected_exit) {
            return Err(self.failed(format!("{status} (expected {})", self.expected_exit)));
        }
        Ok(())
    }

    /// Run, passing each line of stdout and stderr to `each` as it arrives,
    /// for showing a long command's progress. Invalid UTF-8 is replaced.
    pub fn each_line(self, each: impl FnMut(&str)) -> Result<()> {
        let (program, expected) = (self.program.clone(), self.expected_exit);
        match self.lines(each)? {
            Some(code) if code == expected => Ok(()),
            code => Err(Error::Command {
                program,
                detail: match code {
                    Some(code) => format!("exit status {code} (expected {expected})"),
                    None => "ended by a signal".into(),
                },
            }),
        }
    }

    /// Like [`Cmd::each_line`], for a command whose exit code is an answer:
    /// returns it (None if a signal ended the command) without checking it.
    pub fn lines(self, mut each: impl FnMut(&str)) -> Result<Option<i32>> {
        let mut command = self.command();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| self.failed(format!("cannot start: {e}")))?;
        let (sender, lines) = mpsc::channel::<String>();
        let readers: Vec<_> = [
            child
                .stdout
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|pipe| {
            let sender = sender.clone();
            thread::spawn(move || {
                let mut reader = std::io::BufReader::new(pipe);
                let mut line = Vec::new();
                while std::io::BufRead::read_until(&mut reader, b'\n', &mut line)
                    .is_ok_and(|n| n > 0)
                {
                    let text = String::from_utf8_lossy(&line);
                    if sender
                        .send(text.trim_end_matches(['\n', '\r']).to_owned())
                        .is_err()
                    {
                        break;
                    }
                    line.clear();
                }
            })
        })
        .collect();
        // The channel ends when both readers have reached end of file.
        drop(sender);
        for line in lines {
            each(&line);
        }
        for reader in readers {
            let _ = reader.join();
        }
        let status = child
            .wait()
            .map_err(|e| self.failed(format!("wait failed: {e}")))?;
        Ok(status.code())
    }

    /// Run and return the exit code with stderr, for a command whose
    /// non-zero exit is an answer (for example "this tag does not exist").
    /// A command that cannot start or is killed by a signal is still an error.
    pub fn probe(self) -> Result<(i32, String)> {
        let mut command = self.command();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let output = command
            .output()
            .map_err(|e| self.failed(format!("cannot start: {e}")))?;
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let code = output
            .status
            .code()
            .ok_or_else(|| self.failed(format!("{} {}", output.status, stderr.trim())))?;
        Ok((code, stderr))
    }

    /// Capture status, stdout and stderr independently for commands whose
    /// diagnostics are part of the caller's result.
    pub fn capture(self) -> Result<Output> {
        if self.stdin.is_some() {
            return Err(self.failed("capture does not accept supplied stdin".into()));
        }
        self.command()
            .stdin(Stdio::null())
            .output()
            .map_err(|error| self.failed(format!("cannot start: {error}")))
    }

    /// Run and return stdout as text, or fail if the command has not
    /// finished within `limit` (it is then killed). For questions to a
    /// service that can hang, such as a stalled Docker engine.
    pub fn text_within(self, limit: Duration) -> Result<String> {
        let started = Instant::now();
        let mut command = self.command();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| self.failed(format!("cannot start: {e}")))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            let errors = stderr.map(|pipe| thread::spawn(move || read_all(pipe)));
            let out = stdout.map(read_all).unwrap_or_else(|| Ok(Vec::new()));
            let err = match errors.map(thread::JoinHandle::join) {
                Some(Ok(result)) => result,
                Some(Err(_)) => Err(std::io::Error::other("stderr reader panicked")),
                None => Ok(Vec::new()),
            };
            // The receiver is gone only after a timeout, when nobody waits.
            let _ = done.send((out, err));
        });
        let timed_out = |child: &mut std::process::Child| {
            let _ = child.kill();
            let _ = child.wait();
            self.failed(format!("no answer within {} s", limit.as_secs_f32()))
        };
        let (out, err) = match finished.recv_timeout(limit.saturating_sub(started.elapsed())) {
            Ok(streams) => streams,
            Err(_) => return Err(timed_out(&mut child)),
        };
        // EOF on the pipes can arrive before the process exits.
        let status = loop {
            if let Some(status) = child
                .try_wait()
                .map_err(|e| self.failed(format!("wait failed: {e}")))?
            {
                break status;
            }
            let remaining = limit.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(timed_out(&mut child));
            }
            thread::sleep(remaining.min(Duration::from_millis(10)));
        };
        let out = out.map_err(|e| self.failed(format!("reading stdout failed: {e}")))?;
        let err = err.map_err(|e| self.failed(format!("reading stderr failed: {e}")))?;
        if status.code() != Some(self.expected_exit) {
            let stderr = String::from_utf8_lossy(&err);
            return Err(self.failed(format!(
                "{status} (expected {}) {}",
                self.expected_exit,
                stderr.trim()
            )));
        }
        String::from_utf8(out).map_err(|_| self.failed("output is not UTF-8".into()))
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(dir) = &self.cwd {
            command.current_dir(dir);
        }
        for (key, value) in &self.envs {
            command.env(key, value);
        }
        command
    }

    fn failed(&self, detail: String) -> Error {
        Error::Command {
            program: self.program.clone(),
            detail,
        }
    }

    fn execute(self, stdout: Stdio) -> Result<Vec<u8>> {
        let mut command = self.command();
        command.stdout(stdout).stderr(Stdio::piped());
        command.stdin(if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let failed = |detail: String| Error::Command {
            program: self.program.clone(),
            detail,
        };
        let mut child = command
            .spawn()
            .map_err(|e| failed(format!("cannot start: {e}")))?;
        // Feed stdin from a thread so a full stdout pipe cannot deadlock us.
        let writer = match (self.stdin, child.stdin.take()) {
            (Some(data), Some(mut pipe)) => Some(thread::spawn(move || pipe.write_all(&data))),
            _ => None,
        };
        let output = child
            .wait_with_output()
            .map_err(|e| failed(format!("wait failed: {e}")))?;
        let writer_failure = writer.and_then(|writer| match writer.join() {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("writing stdin failed: {e}")),
            Err(_) => Some("stdin writer panicked".into()),
        });
        if output.status.code() != Some(self.expected_exit) {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut detail = format!(
                "{} (expected {}) {}",
                output.status,
                self.expected_exit,
                stderr.trim()
            );
            if let Some(writer_failure) = writer_failure {
                detail.push_str(&format!("; {writer_failure}"));
            }
            return Err(failed(detail));
        }
        if let Some(writer_failure) = writer_failure {
            return Err(failed(writer_failure));
        }
        Ok(output.stdout)
    }
}

fn read_all(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    pipe.read_to_end(&mut data)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn each_line_sees_both_streams_and_checks_the_status() -> Result<()> {
        let mut lines = Vec::new();
        Cmd::new("sh")
            .args(["-c", "echo one; echo two >&2; printf 'three'"])
            .each_line(|line| lines.push(line.to_owned()))?;
        lines.sort();
        assert_eq!(lines, ["one", "three", "two"]);
        assert!(
            Cmd::new("sh")
                .args(["-c", "exit 4"])
                .each_line(|_| ())
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn probe_returns_the_answer_and_stream_checks_the_status() -> Result<()> {
        let (code, stderr) = Cmd::new("sh")
            .args(["-c", "echo 'not found' >&2; exit 1"])
            .probe()?;
        assert_eq!((code, stderr.trim()), (1, "not found"));
        assert!(Cmd::new("/tillyos-test-no-such-program").probe().is_err());
        Cmd::new("sh").args(["-c", "exit 0"]).stream()?;
        let error = Cmd::new("sh").args(["-c", "exit 3"]).stream().err();
        assert!(
            error
                .map(|e| e.to_string())
                .unwrap_or_default()
                .contains("3")
        );
        Ok(())
    }

    #[test]
    fn text_within_answers_fails_and_gives_up_on_a_hung_command() -> Result<()> {
        let limit = Duration::from_secs(10);
        assert_eq!(
            Cmd::new("sh")
                .args(["-c", "echo ready"])
                .text_within(limit)?,
            "ready\n"
        );
        let failed = Cmd::new("sh")
            .args(["-c", "echo 'engine down' >&2; exit 1"])
            .text_within(limit)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(failed.contains("engine down"), "{failed}");
        let started = std::time::Instant::now();
        let hung = Cmd::new("sleep")
            .arg("30")
            .text_within(Duration::from_millis(200))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(hung.contains("no answer within"), "{hung}");
        assert!(started.elapsed() < Duration::from_secs(10));
        let closed_pipes = Cmd::new("sh")
            .args(["-c", "exec 1>&- 2>&-; exec sleep 2"])
            .text_within(Duration::from_millis(200))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(closed_pipes.contains("no answer within"), "{closed_pipes}");
        Ok(())
    }

    #[test]
    fn failed_consumer_keeps_its_status_and_stderr_when_stdin_breaks() {
        let error = Cmd::new("sh")
            .args(["-c", "echo 'specific consumer failure' >&2; exit 42"])
            .stdin(vec![0; 1024 * 1024])
            .output()
            .err();
        assert!(error.is_some());
        let message = error.map(|e| e.to_string()).unwrap_or_default();
        assert!(message.contains("42") && message.contains("specific consumer failure"));
        // A zero exit status must not conceal incomplete input either.
        let error = Cmd::new("sh")
            .args(["-c", "exit 0"])
            .stdin(vec![0; 1024 * 1024])
            .output()
            .err();
        assert!(
            error
                .map(|e| e.to_string())
                .unwrap_or_default()
                .contains("writing stdin failed")
        );
    }

    #[test]
    fn large_streams_round_trip_and_missing_programs_fail() -> Result<()> {
        let input = vec![b'x'; 1024 * 1024];
        assert_eq!(Cmd::new("cat").stdin(input.clone()).output()?, input);
        let error = Cmd::new("/tillyos-test-no-such-program")
            .run()
            .err()
            .ok_or_else(|| Error::invalid("missing program accepted"))?;
        match error {
            Error::Command { program, detail } => {
                assert_eq!(program, "/tillyos-test-no-such-program");
                // Native exec reports ENOENT at spawn. Docker's ARM64 binfmt
                // emulator instead returns 127 with empty stderr; both must
                // remain explicit command failures, never successful output.
                assert!(
                    detail.starts_with("cannot start:")
                        || detail.trim() == "exit status: 127 (expected 0)",
                    "unexpected missing-command failure: {detail}"
                );
            }
            other => return Err(other),
        }
        Cmd::new("sh")
            .args(["-c", "exit 42"])
            .expect_exit(42)
            .run()?;
        assert!(
            Cmd::new("sh")
                .args(["-c", "exit 0"])
                .expect_exit(42)
                .run()
                .is_err()
        );
        Ok(())
    }
}
