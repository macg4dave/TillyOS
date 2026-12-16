//! `tillyos` command-line entry point.

use std::ffi::OsString;
use std::io::Write;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(unix)]
use tillyos::fetch::Curl;
#[cfg(unix)]
use tillyos::policy::Variant;
use tillyos::repo::Repo;
#[cfg(unix)]
use tillyos::repo::to_json;
use tillyos::{Error, Result};
#[cfg(unix)]
use tillyos::{
    acquire, emulate, fsutil, hardware, magneton_dtb, media, pin, smoke, target, validate,
};

mod artifact;
mod docker;
mod images;
#[cfg(target_os = "linux")]
mod kernel_release;
mod magneton;
#[cfg(target_os = "linux")]
mod magneton_audio;
#[cfg(target_os = "linux")]
mod magneton_device;
#[cfg(target_os = "linux")]
mod package;
#[cfg(target_os = "linux")]
mod package_tests;
mod release;
mod repo_check;
#[cfg(target_os = "linux")]
mod shellmate;
mod test_image;

const USAGE: &str = "\
Usage:
  tillyos image <download | list | validate | decompress>
      Manage installer artifacts on Windows or Linux (see image --help).
  tillyos repo check
      Check required files, Markdown links, SVG artwork and shell syntax.
  tillyos dev test-image
      Incremental test image from this checkout's working tree, built in Docker
      (build/images/tillyos-test; only the newest is kept).
  tillyos release <X.Y.Z> [--dry-run]
      Build from a clean clone of HEAD and publish on GitHub (docs/RELEASING.md).
  tillyos magneton <test | verdict | audio-check>
      Run the physical Magneton candidate checks and record a release verdict.
  tillyos package <build | archive | kernel-stage>
      Build or stage Debian packages and assemble signed APT archives on Linux.
  tillyos hardware report
      Passive JSON inventory: SDIO identifiers/driver, RFKill, modules and versions.
      No probing, network traffic, device writes or root privileges.
  tillyos hardware magneton-dtb --export-turbo a55|a76 <calibrated-dtb> <new-dtb>
  tillyos hardware magneton-dtb [--remove] <kernel-version> | --all
      As root on Magneton: build /boot/dtbs/<kernel-version> with calibrated
      temperature sensors and MediaTek's thermal limits for depthcharge-tools,
      and print updated or unchanged. --remove deletes it again (issue #101).
  tillyos installer acquire
      Download (or re-verify) the pinned official Debian Installer image.
  tillyos installer pin-kernel <abi>
      Regenerate kernel.lock.json for kernel <abi> (e.g. 7.3.4+deb13-arm64) from
      the gpgv-verified trixie-backports installer and main package indexes.
  tillyos installer pin-dvd
      Regenerate dvd-packages.lock.json: resolve what a default installation and
      every TillyOS package need with APT against the signed trixie and
      trixie-backports indexes (needs make packages, apps-packages and
      shellmate-package first).
  tillyos installer build [--diagnostic | [--text] [--debugvol]] <new-output-dir>
      Build and validate the TillyOS DVD installer image from regular files only:
      the installer plus every package a default installation needs, so it
      installs without a network. Graphical, falling back to text if X fails.
      --diagnostic: verbose kernel log on screen and a TILLYOSLOG FAT log partition.
      --debugvol: add a TILLYOSLOG FAT log partition and enable installer log capture.
      --text: always use the text installer (if the graphical one fails).
  tillyos installer validate <image> <report-dir>
      Structurally validate installer media.
  tillyos installer inspect-target <install-test-dir> <report-dir>
      Inspect the disk produced by `tillyos test install`.
  tillyos test smoke <media-dir> <new-test-dir>
      Generic d-i menu boot; images with a log volume also check fresh virtual USB logs.
      No network or target disk, original image preserved; no physical validation.
  tillyos test install <media-dir> <new-test-dir>
      Unattended d-i install in QEMU onto a new regular-file disk, with no
      internet: every package comes from the DVD medium.
  tillyos test kernel-update <install-test-dir>
      Boot the installed copy in QEMU, bless slot 1, update, check slot 2.";

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: impl IntoIterator<Item = OsString>) -> Result<()> {
    let args = args
        .into_iter()
        .enumerate()
        .map(|(index, arg)| {
            arg.into_string()
                .map_err(|_| Error::invalid(format!("argument {} is not valid UTF-8", index + 1)))
        })
        .collect::<Result<Vec<_>>>()?;
    let message = dispatch(&args)?;
    // A reader closing the pipe early (e.g. `| head`) is not an error.
    match writeln!(std::io::stdout(), "{message}") {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(Error::Io {
            path: PathBuf::from("<stdout>"),
            source: e,
        }),
        _ => Ok(()),
    }
}

/// Run one command and return its report for stdout.
fn dispatch(args: &[String]) -> Result<String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let repo = || {
        let cwd = std::env::current_dir().map_err(|source| Error::Io {
            path: PathBuf::from("."),
            source,
        })?;
        Repo::discover(&cwd)
    };
    let unrecognised = || Error::invalid(format!("unrecognised arguments\n{USAGE}"));
    Ok(match words.as_slice() {
        ["image", "--help" | "-h" | "help"] | ["image"] => images::HELP.into(),
        ["image", rest @ ..] => images::dispatch(rest, || Ok(repo()?.root))?,
        ["repo", "check"] => repo_check::run(&repo()?.root)?,
        ["dev", "--help" | "-h" | "help"] | ["dev"] => test_image::HELP.into(),
        ["dev", rest @ ..] => test_image::dispatch(rest, || Ok(repo()?.root))?,
        ["release", "--help" | "-h" | "help"] | ["release"] => release::HELP.into(),
        ["release", rest @ ..] => release::dispatch(rest, || Ok(repo()?.root))?,
        ["magneton", "--help" | "-h" | "help"] | ["magneton"] => magneton::HELP.into(),
        ["magneton", rest @ ..] => magneton::dispatch(rest, || Ok(repo()?.root))?,
        #[cfg(target_os = "linux")]
        ["package", "--help" | "-h" | "help"] | ["package"] => package::HELP.into(),
        #[cfg(target_os = "linux")]
        ["package", "test", rest @ ..] => package_tests::dispatch(rest)?,
        #[cfg(target_os = "linux")]
        ["package", rest @ ..] => package::dispatch(rest, || Ok(repo()?.root))?,
        ["hardware" | "installer" | "test", rest @ ..]
            if rest.iter().any(|word| matches!(*word, "--help" | "-h")) =>
        {
            USAGE.into()
        }
        #[cfg(unix)]
        ["hardware", "report"] => to_json(&hardware::collect(
            Path::new("/"),
            &std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        )?)?,
        #[cfg(unix)]
        [
            "hardware",
            "magneton-dtb",
            "--export-turbo",
            cpu,
            input,
            output,
        ] => {
            let cluster = match *cpu {
                "a55" => magneton_dtb::TurboCluster::A55,
                "a76" => magneton_dtb::TurboCluster::A76,
                _ => return Err(Error::invalid("choose a55 or a76")),
            };
            magneton_dtb::export_turbo(Path::new(input), Path::new(output), cluster)?;
            eprintln!("Experimental overclock. Booting this tree can cause crashes and data loss.");
            String::new()
        }
        #[cfg(unix)]
        ["hardware", "magneton-dtb", "--remove", version] => {
            magneton_dtb::remove(Path::new("/"), version)?;
            String::new()
        }
        #[cfg(unix)]
        ["hardware", "magneton-dtb", "--all"] => {
            let (changed, notes) = magneton_dtb::build_all(Path::new("/"))?;
            for note in notes {
                eprintln!("tillyos: {note}");
            }
            if changed { "updated" } else { "unchanged" }.into()
        }
        #[cfg(unix)]
        ["hardware", "magneton-dtb", version] => {
            let (outcome, notes) = magneton_dtb::build(Path::new("/"), version)?;
            for note in notes {
                eprintln!("tillyos: {note}");
            }
            match outcome {
                magneton_dtb::Outcome::Updated => "updated",
                _ => "unchanged",
            }
            .into()
        }
        #[cfg(unix)]
        ["installer", "acquire"] => format!(
            "{}\nUnmodified Debian input only; see docs/DEBIAN-INSTALLER.md.",
            acquire::installer(&repo()?, &Curl)?.display()
        ),
        #[cfg(unix)]
        ["installer", "pin-kernel", abi] => {
            let repo = repo()?;
            let lock = pin::pin_kernel(pin::MIRROR, pin::SUITE, abi, &Curl)?;
            let path = repo.kernel_lock_path();
            fsutil::replace_file(&path, to_json(&lock)?)?;
            format!(
                "Pinned {} udebs and {} for {} ({}) from {}: {}",
                lock.udebs.len(),
                lock.modules_package.package,
                lock.abi,
                lock.version,
                lock.suite,
                path.display()
            )
        }
        #[cfg(unix)]
        ["installer", "pin-dvd"] => {
            let repo = repo()?;
            let lock = tillyos::dvd::pin(&repo, &Curl)?;
            let path = repo.dvd_packages_lock_path();
            fsutil::replace_file(&path, to_json(&lock)?)?;
            format!(
                "Pinned {} Debian packages ({:.2} GB with udebs) and {} udebs: {}",
                lock.packages.len(),
                tillyos::dvd::pool_bytes(&lock) as f64 / 1e9,
                lock.udebs.len(),
                path.display()
            )
        }
        #[cfg(unix)]
        ["installer", "build", rest @ ..] => {
            let (variant, output) = match rest {
                ["--diagnostic", output]
                | ["--diagnostic", "--debugvol", output]
                | ["--debugvol", "--diagnostic", output] => (Variant::Diagnostic, output),
                ["--text", output] => (Variant::Text, output),
                ["--debugvol", output] => (Variant::DebugVol, output),
                ["--text", "--debugvol", output] | ["--debugvol", "--text", output] => {
                    (Variant::TextDebugVol, output)
                }
                [output] => (Variant::Standard, output),
                _ => return Err(unrecognised()),
            };
            let output = absolute(output)?;
            let summary = media::build(&repo()?, &output, variant, &Curl)?;
            format!(
                "PASS structural validation ({}): GPT, signature, signed command line, \
                 Magneton DTBs, {} FIT hashes, policy, {} matched modules and firmware\n{}",
                variant.label(),
                summary.fit_hashes,
                summary.modules,
                output.display()
            )
        }
        #[cfg(unix)]
        ["installer", "validate", image, reports] => {
            let summary = validate::validate(&repo()?, &absolute(image)?, &absolute(reports)?)?;
            format!(
                "PASS structural validation: {} FIT hashes, {} matched modules",
                summary.fit_hashes, summary.modules
            )
        }
        #[cfg(unix)]
        ["installer", "inspect-target", test_dir, reports] => {
            target::inspect(&repo()?, &absolute(test_dir)?, &absolute(reports)?)?;
            "PASS: account/credentials, root/fstab, firmware, audio, console, \
             update hooks and signed boot metadata"
                .into()
        }
        #[cfg(unix)]
        ["test", "smoke", media_dir, test_dir] => {
            smoke::run(&absolute(media_dir)?, &absolute(test_dir)?)?;
            "PASS: generic d-i menu and applicable diagnostic FAT readback; physical boot/Wi-Fi NOT TESTED.".into()
        }
        #[cfg(unix)]
        ["test", "install", media_dir, test_dir] => {
            emulate::install(&absolute(media_dir)?, &absolute(test_dir)?)?;
            "PASS: emulated d-i installation from the medium's own preseed: no step failed, \
             package manager and Software selection ran, chosen tasks installed; medium unchanged"
                .into()
        }
        #[cfg(unix)]
        ["test", "kernel-update", test_dir] => {
            emulate::kernel_update(&absolute(test_dir)?)?;
            "PASS (emulated): the firmware's slot booted and was blessed; Debian's hook wrote the other slot as a one-shot try.\n\
             NOT TESTED: Depthcharge fallback after a failed boot."
                .into()
        }
        ["help" | "--help" | "-h"] => USAGE.into(),
        _ => return Err(unrecognised()),
    })
}

#[cfg(unix)]
fn absolute(path: &str) -> Result<PathBuf> {
    std::path::absolute(Path::new(path)).map_err(|source| Error::Io {
        path: PathBuf::from(path),
        source,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn invalid_utf8_fails_before_dispatch() -> Result<()> {
        let result = run([
            OsString::from("hardware"),
            OsString::from("report"),
            OsString::from_vec(vec![0xff]),
        ]);
        let error = result
            .err()
            .ok_or_else(|| Error::invalid("invalid UTF-8 was accepted"))?;
        assert_eq!(error.to_string(), "argument 3 is not valid UTF-8");
        Ok(())
    }

    #[test]
    fn hardware_help_and_invalid_arguments_do_not_collect_hardware() -> Result<()> {
        let help = dispatch(&["hardware".into(), "report".into(), "--help".into()])?;
        assert!(help.contains("Passive JSON inventory") && help.contains("No probing"));
        assert!(dispatch(&["hardware".into(), "report".into(), "--invalid".into()]).is_err());
        Ok(())
    }

    #[test]
    fn installer_and_test_help_are_handled_before_dispatch() -> Result<()> {
        for args in [
            &["installer", "acquire", "--help"][..],
            &["installer", "build", "--help"],
            &["installer", "build", "--diagnostic", "-h"],
            &["installer", "build", "--text", "--help"],
            &["installer", "pin-kernel", "-h"],
            &["test", "kernel-update", "--help"],
            &["test", "install", "media", "--help"],
            &["test", "-h"],
        ] {
            let args: Vec<_> = args.iter().map(|arg| (*arg).to_owned()).collect();
            assert_eq!(dispatch(&args)?, USAGE);
        }
        Ok(())
    }
}
