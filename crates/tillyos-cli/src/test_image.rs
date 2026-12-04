//! `tillyos dev test-image`: an incremental test image from this checkout.
//!
//! For testing only. It builds the working tree as it is, uncommitted edits
//! included, and keeps every Cargo target directory between runs, so only
//! what changed is recompiled. Releases use `tillyos release`, which always
//! builds from a clean clone (docs/RELEASING.md).
//!
//! The steps are the same as a release otherwise:
//! 1. TillyOS, application and ShellMate packages, cross-built for ARM64 on
//!    the engine's own architecture (build/target-package-*).
//! 2. The installer image with its structural validation, in the ARM64
//!    development container. Its Cargo output goes to build/target-arm64,
//!    kept apart from build/target, which native `make docker-test` uses.
//!
//! Output: build/images/tillyos-test, with the TILLYOSLOG log partition
//! (DEBUGVOL in the Makefile). Only the newest image is kept: the old one is
//! deleted once its replacement is built and checked, and a failed build
//! leaves it in place.

use std::fs;
use std::path::Path;

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{self, TempDir};
use tillyos::process::Cmd;

use crate::docker::{self, Docker, Progress};
use crate::images;

pub(crate) const HELP: &str = "\
Usage:
  tillyos dev test-image
      Build a test image from this checkout's working tree, incrementally,
      into build/images/tillyos-test (replacing the previous one once the new
      one is built and checked). Needs Docker; see docs/DEVELOPMENT.md.";

/// The raw installer image every build produces.
pub(crate) const IMAGE: &str = "tillyos-magneton-debian13-dvd-installer-arm64.img";

pub(crate) fn dispatch(
    args: &[&str],
    root: impl FnOnce() -> Result<std::path::PathBuf>,
) -> Result<String> {
    match args {
        ["test-image"] => run(&root()?, &Docker::new()),
        _ => Err(Error::invalid(HELP)),
    }
}

pub(crate) fn run(root: &Path, docker: &Docker) -> Result<String> {
    let progress = Progress::new();
    let state = Cmd::new("git")
        .args(["describe", "--always", "--dirty"])
        .cwd(root)
        .text()?
        .trim()
        .to_owned();
    progress.step(&format!(
        "Test image from {state} (working tree, incremental)"
    ));
    docker.check_engine(&progress)?;
    for dir in ["build/cargo", "build/images", "build/downloads"] {
        let dir = root.join(dir);
        fs::create_dir_all(&dir).at(&dir)?;
    }

    // The ARM64 image gets its own tag so a native magneton-dev:trixie for
    // tests and this one do not replace each other.
    progress.step("Container images");
    docker.build(root, "cross-package", "tillyos-cross-package:trixie", None)?;
    docker.build(
        root,
        "dev",
        "magneton-dev-arm64:trixie",
        Some("linux/arm64"),
    )?;

    progress.step("Packages (incremental, cross-built for ARM64)");
    let source = docker::mount(root, "/tmp/source")?;
    docker.run_watched(
        &progress,
        "tillyos-test-packages",
        &[
            "--rm",
            "--init",
            "--security-opt",
            "no-new-privileges:true",
            "--cap-drop",
            "ALL",
            "-v",
            &source,
            "-w",
            "/tmp/source",
            "-e",
            "CARGO_HOME=/tmp/source/build/cargo",
            "-e",
            "PACKAGE_ARCH=arm64",
            "tillyos-cross-package:trixie",
            "sh",
            "tools/package-build.sh",
        ],
    )?;

    let images_dir = root.join("build/images");
    // Work directories left by interrupted builds. One test build runs at a
    // time: run_watched replaces a container of the same name.
    docker::remove_leftovers(&images_dir, &[".tillyos-test-", ".installer-pending-"])?;
    docker::remove_leftovers(&root.join("build/downloads"), &[".dvd-tree-"])?;
    let stage = TempDir::new_in(&images_dir, ".tillyos-test-")?;
    // The bind-mounted build directory can be owned by a different host UID.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o1777)).at(stage.path())?;
    }
    let candidate = stage.path().join("candidate");

    progress.step("Installer image (incremental, ARM64 emulation: about 20 minutes)");
    let workspace = docker::mount(root, "/workspace")?;
    let output = format!("OUTPUT={}", docker::inside(root, &candidate)?);
    docker.run_watched(
        &progress,
        "tillyos-test-image",
        &[
            "--rm",
            "--init",
            "--platform",
            "linux/arm64",
            "-v",
            &workspace,
            "-w",
            "/workspace",
            "-e",
            "CARGO_TARGET_DIR=/workspace/build/target-arm64",
            "magneton-dev-arm64:trixie",
            "make",
            "installer-build",
            &output,
            "TILLYOS=cargo run --locked --release --bin tillyos --",
        ],
    )?;

    ensure(candidate.join(IMAGE).is_file(), || {
        format!("the build produced no {IMAGE}")
    })?;
    images::verify_directory(&candidate)
        .map_err(|error| Error::invalid(format!("build checksums do not match: {error}")))?;
    fsutil::write(&candidate.join("SOURCE"), format!("{state}\n"))?;
    let published = images_dir.join("tillyos-test");
    docker::remove(&published)?;
    docker::remove(&images_dir.join("tillyos-test-previous"))?;
    fs::rename(&candidate, &published).at(&published)?;
    let sums = fsutil::read_text(&published.join("SHA256SUMS"))?;
    Ok(format!(
        "Test image ready: {} ({state})\n{}",
        published.join(IMAGE).display(),
        sums.trim_end()
    ))
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::docker::tests::script;

    /// A checkout with an old image, an older leftover and interrupted work.
    fn checkout() -> Result<TempDir> {
        let dir = TempDir::new("tillyos-test-image-")?;
        let root = dir.path();
        Cmd::new("git").args(["init", "-q"]).cwd(root).run()?;
        Cmd::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                "fixture",
                "--allow-empty",
                "--no-gpg-sign",
            ])
            .cwd(root)
            .run()?;
        for (dir, content) in [
            ("build/images/tillyos-test", "current image\n"),
            ("build/images/tillyos-test-previous", "previous image\n"),
            ("build/images/.tillyos-test-interrupted", "work\n"),
            ("build/downloads/.dvd-tree-interrupted", "work\n"),
        ] {
            let dir = root.join(dir);
            fs::create_dir_all(&dir).at(&dir)?;
            fsutil::write(&dir.join(IMAGE), content)?;
        }
        Ok(dir)
    }

    /// Docker that answers, builds an image with `result` (`success`,
    /// `failed` or `corrupt`) and then stops answering status questions, so
    /// the heartbeat must run while the image builds.
    fn fake_docker(root: &Path, bin: &Path, result: &str) -> Result<PathBuf> {
        let root = root.display();
        let bin_dir = bin.display();
        script(
            bin,
            "docker",
            &format!(
                r#"printf '%s\n' "$*" >>'{bin_dir}/calls'
case "$1" in
    version)
        if [ "${{2:-}}" = --format ]; then echo 'Docker engine fake'; exit 0; fi
        : >'{bin_dir}/engine-asked'
        exit 1
        ;;
    build | rm) exit 0 ;;
    stats) exit 1 ;;
    run)
        case "$3" in
            tillyos-test-packages) exit 0 ;;
            tillyos-test-image)
                for arg do
                    case "$arg" in OUTPUT=*) output='{root}'/${{arg#OUTPUT=}} ;; esac
                done
                # The heartbeat must notice the engine stopped answering.
                timeout 5 sh -c 'until [ -e "$1" ]; do sleep 0.05; done' sh '{bin_dir}/engine-asked'
                [ {result} != failed ] || exit 42
                mkdir "$output"
                cd "$output"
                printf 'new image\n' >{IMAGE}
                sha256sum {IMAGE} >SHA256SUMS
                [ {result} != corrupt ] || printf 'corruption\n' >>{IMAGE}
                exit 0
                ;;
        esac
        ;;
esac
exit 2"#
            ),
        )
    }

    fn image(root: &Path, dir: &str) -> String {
        fs::read_to_string(root.join("build/images").join(dir).join(IMAGE)).unwrap_or_default()
    }

    #[test]
    fn a_failed_or_corrupt_build_keeps_the_current_image() -> Result<()> {
        for result in ["failed", "corrupt"] {
            let checkout = checkout()?;
            let root = checkout.path();
            let bin = TempDir::new("tillyos-test-image-bin-")?;
            let docker = Docker::fake(
                &fake_docker(root, bin.path(), result)?,
                Duration::from_millis(50),
            );
            let error = run(root, &docker)
                .err()
                .ok_or_else(|| Error::invalid(format!("accepted a {result} image build")))?
                .to_string();
            if result == "corrupt" {
                assert!(error.contains("build checksums do not match"), "{error}");
            }
            assert_eq!(image(root, "tillyos-test"), "current image\n");
            assert_eq!(image(root, "tillyos-test-previous"), "previous image\n");
            // The failed build's own work directory is gone too.
            let stages = fs::read_dir(root.join("build/images"))
                .at(root)?
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .filter(|name| name.starts_with(".tillyos-test-"))
                .count();
            assert_eq!(stages, 0);
        }
        Ok(())
    }

    #[test]
    fn a_good_build_replaces_every_older_image_and_leftover() -> Result<()> {
        let checkout = checkout()?;
        let root = checkout.path();
        let bin = TempDir::new("tillyos-test-image-bin-")?;
        let docker = Docker::fake(
            &fake_docker(root, bin.path(), "success")?,
            Duration::from_millis(50),
        );
        let report = run(root, &docker)?;
        assert!(report.contains("Test image ready"), "{report}");
        assert_eq!(image(root, "tillyos-test"), "new image\n");
        assert!(!root.join("build/images/tillyos-test-previous").exists());
        assert!(!root.join("build/images/.tillyos-test-interrupted").exists());
        assert!(!root.join("build/downloads/.dvd-tree-interrupted").exists());
        let names: Vec<_> = fs::read_dir(root.join("build/images"))
            .at(root)?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        assert_eq!(names, ["tillyos-test"]);
        let source = fsutil::read_text(&root.join("build/images/tillyos-test/SOURCE"))?;
        assert!(!source.trim().is_empty());
        let calls = fsutil::read_text(&bin.path().join("calls"))?;
        let image_run = calls
            .lines()
            .find(|line| line.starts_with("run --name tillyos-test-image "))
            .unwrap_or_default();
        assert!(
            image_run.contains(&format!("{}:/workspace", root.display()))
                && image_run.contains("OUTPUT=build/images/.tillyos-test-")
                && image_run.contains("CARGO_TARGET_DIR=/workspace/build/target-arm64"),
            "{image_run}"
        );
        Ok(())
    }

    #[test]
    fn a_silent_docker_engine_stops_the_build_before_it_starts() -> Result<()> {
        let checkout = checkout()?;
        let root = checkout.path();
        let bin = TempDir::new("tillyos-test-image-bin-")?;
        let docker = Docker::fake(
            &script(bin.path(), "docker", "exit 1")?,
            Duration::from_millis(50),
        );
        let error = run(root, &docker)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("Docker is not responding"), "{error}");
        assert_eq!(image(root, "tillyos-test"), "current image\n");
        Ok(())
    }
}
