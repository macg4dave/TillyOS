use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{path_occupied, read_text, replace_file, sha256_file, walk};
use tillyos::process::Cmd;
use tillyos::repo::to_json;

use crate::artifact::{api, download_verified_zip};
use crate::images::checksum;

const REPOSITORY: &str = "macg4dave/TillyOS";
const GATE: &str = "magneton-hardware";
pub(crate) const HELP: &str = "Usage:
  tillyos magneton test <run-id> <device> <identity-file> <linux-arm64-tillyos>
  tillyos magneton verdict <run-id> <pass | fail> [--deploy]
  tillyos magneton audio-check [--silent]";

#[derive(Deserialize)]
struct Run {
    head_branch: String,
    path: String,
    event: String,
    run_attempt: u64,
    head_sha: String,
    html_url: String,
}

#[derive(Deserialize)]
struct Deployment {
    environment: Environment,
    current_user_can_approve: bool,
}

#[derive(Deserialize)]
struct Environment {
    id: u64,
    name: String,
}

#[derive(Deserialize, Serialize)]
struct Report {
    run_id: String,
    run_attempt: u64,
    head_sha: String,
    manifest_sha256: String,
    automated: String,
}

impl Report {
    fn passes(&self, id: &str, run: &Run) -> bool {
        self.automated == "pass"
            && self.run_id == id
            && self.run_attempt == run.run_attempt
            && self.head_sha == run.head_sha
            && lowercase_digest(&self.manifest_sha256)
    }
}

fn lowercase_digest(value: &str) -> bool {
    checksum(value) && !value.bytes().any(|byte| byte.is_ascii_uppercase())
}

fn load_run(id: &str) -> Result<(Run, Vec<Deployment>)> {
    ensure(
        !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()),
        || "Expected a numeric GitHub run ID".into(),
    )?;
    let endpoint = format!("repos/{REPOSITORY}/actions/runs/{id}");
    let run: Run = api(&endpoint)?;
    ensure(
        run.head_branch == "main"
            && run.path == ".github/workflows/magneton-kernel.yml"
            && run.event != "pull_request",
        || "Expected a Magneton kernel release run from main".into(),
    )?;
    let pending = api(&format!("{endpoint}/pending_deployments"))?;
    Ok((run, pending))
}

fn attempt_dir(root: &Path, id: &str, run: &Run) -> PathBuf {
    root.join("build/magneton-hardware")
        .join(id)
        .join(format!("attempt-{}", run.run_attempt))
}

pub(crate) fn dispatch(args: &[&str], root: impl FnOnce() -> Result<PathBuf>) -> Result<String> {
    match args {
        ["device-test", "--help"] => {
            Ok("Run a Magneton device check from its LAN controller.".into())
        }
        #[cfg(target_os = "linux")]
        ["device-test", rest @ ..] => crate::magneton_device::run(rest),
        ["audio-check", "--help" | "-h"] => {
            Ok("Check internal speaker and microphone loopback on Linux. Use --silent to check a fresh speaker stream with digital silence.".into())
        }
        ["audio-check", "--silent"] => {
            #[cfg(target_os = "linux")]
            return crate::magneton_audio::check_speaker();
            #[cfg(not(target_os = "linux"))]
            return Err(Error::invalid("The speaker check must run on the Linux test device"));
        }
        ["audio-check"] => {
            #[cfg(target_os = "linux")]
            return crate::magneton_audio::run();
            #[cfg(not(target_os = "linux"))]
            return Err(Error::invalid(
                "Audio loopback must run on the Linux test device",
            ));
        }
        ["test", id, device, identity, binary] => {
            test(&root()?, id, device, Path::new(identity), Path::new(binary))
        }
        ["verdict", id, verdict @ ("pass" | "fail")] => {
            record_verdict(&root()?, id, verdict == &"pass", false)
        }
        ["verdict", id, "pass", "--deploy"] => record_verdict(&root()?, id, true, true),
        _ => Err(Error::invalid(HELP)),
    }
}

fn post(endpoint: &str, body: Value) -> Result<()> {
    Cmd::new("gh")
        .args(["api", "--method", "POST", endpoint, "--input", "-"])
        .stdin(body.to_string().into_bytes())
        .run()
}

fn record_verdict(root: &Path, id: &str, pass: bool, deploy: bool) -> Result<String> {
    let (run, pending) = load_run(id)?;
    let gates: Vec<_> = pending
        .iter()
        .filter(|item| item.environment.name == GATE && item.current_user_can_approve)
        .collect();
    let [gate] = gates.as_slice() else {
        return Err(Error::invalid(
            "Candidate is not waiting for review by this account",
        ));
    };
    let (state, description) = if pass {
        let path = attempt_dir(root, id, &run).join("result.json");
        let text = read_text(&path)?;
        // Windows PowerShell may have saved existing reports with a UTF-8 BOM.
        let result: Report = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| Error::invalid(format!("{}: {error}", path.display())))?;
        ensure(result.passes(id, &run), || {
            "There is no passing local hardware report for this candidate attempt".into()
        })?;
        (
            "success",
            format!("Hardware passed {}", result.manifest_sha256),
        )
    } else {
        ("failure", "Physical hardware test failed".into())
    };
    post(
        &format!("repos/{REPOSITORY}/statuses/{}", run.head_sha),
        json!({
            "state": state,
            "context": format!("{GATE}/{id}/{}", run.run_attempt),
            "description": description,
            "target_url": run.html_url,
        }),
    )?;
    if deploy || !pass {
        let decision = if deploy { "approved" } else { "rejected" };
        post(
            &format!("repos/{REPOSITORY}/actions/runs/{id}/pending_deployments"),
            json!({"environment_ids": [gate.environment.id], "state": decision, "comment": description}),
        )?;
        return Ok(format!("GitHub deployment {decision} for run {id}."));
    }
    Ok(format!("GitHub recorded the passing verdict for run {id}."))
}

pub(crate) fn safe_token(value: &str, punctuation: &[u8]) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || punctuation.contains(&byte))
}

fn verify_packages(source: &Path, manifest: &Path) -> Result<(String, String)> {
    let mut packages = BTreeMap::new();
    for path in walk(source)? {
        let file = source.join(&path);
        if file.is_file() && file.extension().is_some_and(|ext| ext == "deb") {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| Error::invalid("Invalid package filename"))?
                .to_owned();
            ensure(packages.insert(name.clone(), file).is_none(), || {
                format!("Duplicate staged package {name}")
            })?;
        }
    }

    let mut images = Vec::new();
    let mut meta = Vec::new();
    for line in read_text(manifest)?.lines() {
        let (hash, name) = line
            .split_once("  ")
            .filter(|(hash, name)| lowercase_digest(hash) && safe_token(name, b".+~_-"))
            .ok_or_else(|| Error::invalid("Invalid candidate manifest entry"))?;
        let file = packages
            .remove(name)
            .ok_or_else(|| Error::invalid(format!("Missing or repeated staged package {name}")))?;
        ensure(sha256_file(&file)? == hash, || {
            format!("Staged package differs from the candidate manifest: {name}")
        })?;
        if let Some(abi) = name
            .strip_prefix("linux-image-")
            .and_then(|name| name.split_once('_'))
            .filter(|(_, suffix)| suffix.ends_with("_arm64.deb"))
            .map(|(abi, _)| abi)
        {
            images.push(abi.to_owned());
        }
        if let Some(version) = name
            .strip_prefix("tillyos-kernel-magneton_")
            .and_then(|name| name.strip_suffix("_arm64.deb"))
        {
            meta.push(version.to_owned());
        }
    }
    ensure(packages.is_empty(), || {
        "Staged packages are missing from the manifest".into()
    })?;
    match (images.as_slice(), meta.as_slice()) {
        ([abi], [version]) if safe_token(abi, b".+-") && safe_token(version, b".+~-") => {
            Ok((abi.clone(), version.clone()))
        }
        _ => Err(Error::invalid(
            "Expected one ARM64 candidate ABI and metapackage version",
        )),
    }
}

struct Device<'a> {
    host: &'a str,
    identity: &'a Path,
    remote: &'a str,
    abi: &'a str,
}

impl Device<'_> {
    fn connect(&self, program: &str) -> Cmd {
        Cmd::new(program).arg("-i").arg(self.identity).args([
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=5",
        ])
    }

    fn ssh(&self, command: &str) -> Cmd {
        self.connect("ssh").args([self.host, command])
    }

    fn action(&self, action: &str, arguments: &str) -> Result<String> {
        let output = self
            .ssh(&format!(
                "sudo -n {}/tillyos magneton device-test {action} {} {arguments} 2>&1; \
                printf '\\nexit_status=%s\\n' \"$?\"",
                self.remote, self.abi
            ))
            .text()?;
        let (body, status) = output
            .trim_end()
            .rsplit_once("\nexit_status=")
            .ok_or_else(|| Error::invalid(format!("Missing exit status for device {action}")))?;
        ensure(status == "0", || {
            format!("Device {action} failed ({status})\n{body}")
        })?;
        Ok(body.into())
    }

    fn restart(&self) -> Result<()> {
        let query = "cat /proc/sys/kernel/random/boot_id";
        let old = self.ssh(query).text()?;
        ensure(!old.trim().is_empty(), || {
            "Device returned an empty boot ID".into()
        })?;
        self.ssh("sudo -n systemd-run --quiet --on-active=5s /usr/bin/systemctl reboot")
            .run()?;
        retry(Duration::from_secs(300), Duration::from_secs(10), || {
            let new = self.ssh(query).text_within(Duration::from_secs(10))?;
            ensure(!new.trim().is_empty() && new.trim() != old.trim(), || {
                "Device has not returned with a new boot ID".into()
            })
        })
    }

    fn recover(&self, previous: &str) -> Result<()> {
        self.action("recover", previous)?;
        self.restart()
    }
}

fn retry<T>(
    limit: Duration,
    interval: Duration,
    mut check: impl FnMut() -> Result<T>,
) -> Result<T> {
    let started = Instant::now();
    loop {
        match check() {
            Err(_) if started.elapsed() < limit => sleep(interval),
            result => return result,
        }
    }
}

fn log(file: &mut fs::File, text: &str) -> Result<()> {
    eprintln!("{}", text.trim_end());
    writeln!(file, "{}", text.trim_end()).at(Path::new("hardware.log"))
}

fn slot(output: &str, prefix: &str) -> Result<String> {
    let matches: Vec<_> = output
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .collect();
    match matches.as_slice() {
        [value]
            if value
                .strip_prefix("/dev/")
                .is_some_and(|part| safe_token(part, b"")) =>
        {
            Ok((*value).into())
        }
        _ => Err(Error::invalid(format!(
            "Expected one valid {prefix} device slot"
        ))),
    }
}

fn exercise(
    device: &Device<'_>,
    version: &str,
    log_file: &mut fs::File,
    rollback_armed: &mut bool,
) -> Result<()> {
    let prepared = device.action(
        "prepare",
        &format!("{}/repository.tar {version}", device.remote),
    )?;
    log(log_file, &prepared)?;
    let previous = slot(&prepared, "previous_slot=")?;
    device.restart()?;
    let trial = (|| {
        let health = retry(Duration::from_secs(60), Duration::from_secs(5), || {
            device.action("health", "")
        })?;
        log(log_file, &health)?;
        let boot = slot(&health, "boot_slot=")?;
        ensure(boot != previous, || {
            "The trial boot used the previous slot".into()
        })?;
        let audio = device
            .ssh(&format!("{}/tillyos magneton audio-check", device.remote))
            .text()?;
        log(log_file, &audio)?;
        Ok(boot)
    })();
    let boot = match trial {
        Ok(boot) => boot,
        Err(error) => {
            if let Err(recovery) = device.recover(&previous) {
                return Err(Error::invalid(format!(
                    "{error}; fallback recovery failed: {recovery}"
                )));
            }
            return Err(error);
        }
    };
    *rollback_armed = true;
    log(log_file, &device.action("arm-rollback", &previous)?)?;
    device.restart()?;
    let unblessed = device.action("slot", "")?;
    log(log_file, &unblessed)?;
    ensure(
        slot(&unblessed, "boot_slot=")? == boot
            && unblessed.lines().any(|line| {
                let fields: Vec<_> = line.split_whitespace().collect();
                matches!(fields.as_slice(), ["0", priority, "0", path]
                    if priority.parse::<u32>().is_ok() && *path == boot)
            }),
        || "Trial slot did not exhaust its one boot attempt without being blessed".into(),
    )?;
    device.restart()?;
    let fallback = device.action("slot", "")?;
    log(log_file, &fallback)?;
    ensure(slot(&fallback, "boot_slot=")? == previous, || {
        "Firmware did not boot the previous slot".into()
    })
}

fn test(root: &Path, id: &str, host: &str, identity: &Path, binary: &Path) -> Result<String> {
    ensure(
        host.as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && safe_token(host, b"_.@-"),
        || "Expected an SSH host or user@host".into(),
    )?;
    let identity = fs::canonicalize(identity).at(identity)?;
    let binary = fs::canonicalize(binary).at(binary)?;
    let mut elf = [0; 20];
    fs::File::open(&binary)
        .at(&binary)?
        .read_exact(&mut elf)
        .at(&binary)?;
    ensure(
        elf.starts_with(b"\x7fELF\x02\x01") && elf[18..20] == [183, 0],
        || "Expected a little-endian Linux ARM64 tillyos executable".into(),
    )?;
    let (run, pending) = load_run(id)?;
    ensure(
        pending.iter().any(|item| item.environment.name == GATE),
        || "Candidate must be waiting for hardware approval".into(),
    )?;

    let directory = attempt_dir(root, id, &run);
    fs::create_dir_all(&directory).at(&directory)?;
    let lock = directory.join("controller.lock");
    fs::create_dir(&lock).at(&lock)?;
    let _lock = AttemptLock(lock);
    let log_path = directory.join("hardware.log");
    ensure(!path_occupied(&log_path)?, || {
        format!(
            "This run already reached the device. Inspect {}",
            log_path.display()
        )
    })?;
    let source = download_verified_zip(REPOSITORY, id, "magneton-test-apt", &directory)?;
    let mut manifest = source.join("SHA256SUMS");
    if !manifest.is_file() {
        let candidate =
            download_verified_zip(REPOSITORY, id, "magneton-kernel-candidate", &directory)?;
        manifest = candidate.join("SHA256SUMS");
    }
    let (abi, version) = verify_packages(&source, &manifest)?;
    let mut report = Report {
        run_id: id.into(),
        run_attempt: run.run_attempt,
        head_sha: run.head_sha,
        manifest_sha256: sha256_file(&manifest)?,
        automated: "fail".into(),
    };
    let upload = tillyos::fsutil::TempDir::new_in(&directory, ".upload-")?;
    let stage = upload.path();
    Cmd::new("tar")
        .args(["-cf", "repository.tar", "-C"])
        .arg(&source)
        .arg(".")
        .cwd(stage)
        .run()?;
    fs::copy(&binary, stage.join("tillyos")).at(&binary)?;
    let mut device = Device {
        host,
        identity: &identity,
        remote: "",
        abi: &abi,
    };
    let remote = device
        .ssh("mktemp -d /tmp/tillyos-candidate.XXXXXXXX")
        .text()?;
    let remote = remote.trim();
    ensure(
        remote
            .strip_prefix("/tmp/tillyos-candidate.")
            .is_some_and(|part| safe_token(part, b"")),
        || "Cannot identify the device staging directory".into(),
    )?;
    device.remote = remote;
    let mut rollback_armed = false;
    let mut log_file = None;
    let result = (|| {
        device
            .connect("scp")
            .args(["-q", "repository.tar", "tillyos"])
            .arg(format!("{host}:{remote}/"))
            .cwd(stage)
            .run()?;
        device
            .ssh(&format!(
                "chmod 700 {remote}/tillyos && {remote}/tillyos magneton device-test --help"
            ))
            .run()?;
        device.action("preflight", "")?;
        let file = log_file.insert(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&log_path)
                .at(&log_path)?,
        );
        log(
            file,
            &format!("Manifest SHA256: {}", report.manifest_sha256),
        )?;
        exercise(&device, &version, file, &mut rollback_armed)
    })();
    let rollback = if rollback_armed {
        device.action("clear-rollback", "").map(drop)
    } else {
        Ok(())
    };
    let cleanup = device.ssh(&format!("rm -r -- {remote}")).run();
    let mut failures = Vec::new();
    for step in [result, rollback, cleanup] {
        if let Err(error) = step {
            failures.push(error.to_string());
        }
    }
    if failures.is_empty() {
        report.automated = "pass".into();
    } else if let Some(file) = &mut log_file {
        log(file, &failures.join("\n"))?;
    }
    replace_file(&directory.join("result.json"), to_json(&report)?)?;
    ensure(failures.is_empty(), || failures.join("\n"))?;
    Ok(format!(
        "Trial boot, hardware checks, acoustic loopback and firmware fallback passed. {}",
        log_path.display()
    ))
}

struct AttemptLock(PathBuf);

impl Drop for AttemptLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::{TempDir, sha256_bytes, write};

    #[test]
    fn manifest_must_list_each_staged_package_once() -> Result<()> {
        let stage = TempDir::new("magneton-manifest-")?;
        let image = "linux-image-7.3.4+deb13-arm64_7.3.4-1_arm64.deb";
        let meta = "tillyos-kernel-magneton_1.2~test-1_arm64.deb";
        write(&stage.path().join(image), b"image")?;
        write(&stage.path().join(meta), b"meta")?;
        let image_entry = format!("{}  {image}\n", sha256_bytes(b"image"));
        let meta_entry = format!("{}  {meta}\n", sha256_bytes(b"meta"));
        let manifest = stage.path().join("SHA256SUMS");
        write(&manifest, format!("{image_entry}{meta_entry}"))?;
        assert_eq!(
            verify_packages(stage.path(), &manifest)?,
            ("7.3.4+deb13-arm64".into(), "1.2~test-1".into())
        );
        write(&manifest, format!("{image_entry}{image_entry}"))?;
        assert!(verify_packages(stage.path(), &manifest).is_err());
        write(&manifest, format!("{image_entry}{meta_entry}"))?;
        write(&stage.path().join(meta), b"different contents")?;
        assert!(verify_packages(stage.path(), &manifest).is_err());
        Ok(())
    }

    #[test]
    fn verdict_binds_the_passing_report_to_the_run_attempt_and_commit() {
        let run = Run {
            head_branch: "main".into(),
            path: ".github/workflows/magneton-kernel.yml".into(),
            event: "workflow_dispatch".into(),
            run_attempt: 2,
            head_sha: "same-commit".into(),
            html_url: String::new(),
        };
        let mut report = Report {
            run_id: "123456".into(),
            run_attempt: 2,
            head_sha: run.head_sha.clone(),
            manifest_sha256: sha256_bytes(b"manifest"),
            automated: "pass".into(),
        };
        assert!(report.passes("123456", &run));
        assert!(!report.passes("654321", &run));
        report.run_attempt = 1;
        assert!(!report.passes("123456", &run));
        report.run_attempt = 2;
        report.head_sha = "different-commit".into();
        assert!(!report.passes("123456", &run));
    }
}
