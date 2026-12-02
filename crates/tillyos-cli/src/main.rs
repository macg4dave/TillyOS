//! `tillyos` command-line entry point.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tillyos::fetch::Curl;
use tillyos::repo::Repo;
use tillyos::{Error, Result, acquire, media, target, validate};

const USAGE: &str = "\
Usage:
  tillyos installer acquire
      Download (or re-verify) the pinned official Debian Installer image.
  tillyos installer build <new-output-dir>
      Build and validate TillyOS installer media from regular files only.
  tillyos installer validate <image> <report-dir>
      Structurally validate installer media.
  tillyos installer inspect-target <install-test-dir> <report-dir>
      Inspect the disk produced by tests/installer-install.sh.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<()> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let repo = || {
        let cwd = std::env::current_dir().map_err(|source| Error::Io {
            path: PathBuf::from("."),
            source,
        })?;
        Repo::discover(&cwd)
    };
    match words.as_slice() {
        ["installer", "acquire"] => {
            println!("{}", acquire::installer(&repo()?, &Curl)?.display());
            println!("Unmodified Debian input only; see docs/DEBIAN-INSTALLER.md.");
        }
        ["installer", "build", output] => {
            let output = absolute(output)?;
            let summary = media::build(&repo()?, &output, &Curl)?;
            println!(
                "PASS structural validation: GPT, signature, signed command line, Magneton DTBs, \
                 {} FIT hashes, policy, {} matched modules and firmware",
                summary.fit_hashes, summary.modules
            );
            println!("{}", output.display());
        }
        ["installer", "validate", image, reports] => {
            let summary = validate::validate(&repo()?, &absolute(image)?, &absolute(reports)?)?;
            println!(
                "PASS structural validation: {} FIT hashes, {} matched modules",
                summary.fit_hashes, summary.modules
            );
        }
        ["installer", "inspect-target", test_dir, reports] => {
            target::inspect(&repo()?, &absolute(test_dir)?, &absolute(reports)?)?;
            println!(
                "PASS: account/credentials, root/fstab, firmware, audio, console, \
                 update hooks and signed boot metadata"
            );
        }
        ["help" | "--help" | "-h"] => println!("{USAGE}"),
        _ => return Err(Error::invalid(format!("unrecognised arguments\n{USAGE}"))),
    }
    Ok(())
}

fn absolute(path: &str) -> Result<PathBuf> {
    std::path::absolute(Path::new(path)).map_err(|source| Error::Io {
        path: PathBuf::from(path),
        source,
    })
}
