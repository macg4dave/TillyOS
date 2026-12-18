use std::collections::BTreeMap;

use tillyos::error::Error;
use tillyos::fsutil::TempDir;

use super::*;
use crate::protocol::Event;

/// Records what would happen. `installed` answers with each state in turn
/// and then keeps the last one.
#[derive(Default)]
struct Fake {
    prefetched: Vec<String>,
    states: Vec<BTreeSet<String>>,
    versions: BTreeMap<String, String>,
    commands: Vec<Command>,
    /// Commands that fail: any whose arguments contain one of these.
    failing: Vec<&'static str>,
    files: BTreeMap<PathBuf, String>,
    events: Vec<Event>,
    /// Packages of the base system.
    base: BTreeSet<String>,
    unknown_base: Option<String>,
    /// What APT would remove besides the packages asked for.
    also_removes: BTreeSet<String>,
    /// What `apt autoremove` would remove, each answer in turn.
    orphans: Vec<BTreeSet<String>>,
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

impl System for Fake {
    fn installed(&mut self) -> Result<BTreeSet<String>> {
        Ok(if self.states.len() > 1 {
            self.states.remove(0)
        } else {
            self.states.first().cloned().unwrap_or_default()
        })
    }
    fn base_packages(&mut self, packages: &[String]) -> Result<BTreeSet<String>> {
        if self
            .unknown_base
            .as_ref()
            .is_some_and(|p| packages.contains(p))
        {
            return Err(Error::invalid("incomplete package query"));
        }
        Ok(packages
            .iter()
            .filter(|package| self.base.contains(*package))
            .cloned()
            .collect())
    }
    fn removal_plan(&mut self, packages: &[String]) -> Result<BTreeSet<String>> {
        Ok(packages.iter().chain(&self.also_removes).cloned().collect())
    }
    fn autoremovable(&mut self) -> Result<BTreeSet<String>> {
        Ok(if self.orphans.len() > 1 {
            self.orphans.remove(0)
        } else {
            self.orphans.first().cloned().unwrap_or_default()
        })
    }
    fn version(&mut self, package: &str) -> Result<Option<String>> {
        Ok(self.versions.get(package).cloned())
    }
    fn version_at_least(&mut self, a: &str, b: &str) -> Result<bool> {
        // Enough for the tests: Debian revisions after the upstream version.
        Ok(a.split('+').next() >= Some(b))
    }
    fn run(&mut self, command: Command) -> Result<()> {
        let fails = self
            .failing
            .iter()
            .any(|word| command.args.iter().any(|arg| arg.contains(word)));
        self.commands.push(command);
        if fails {
            return Err(Error::invalid("failed"));
        }
        Ok(())
    }
    fn exists(&self, path: &Path) -> bool {
        self.files.contains_key(path)
    }
    fn read(&self, path: &Path) -> Result<Option<String>> {
        Ok(self.files.get(path).cloned())
    }
    fn write(&mut self, path: &Path, contents: &str) -> Result<()> {
        self.files.insert(path.to_owned(), contents.to_owned());
        Ok(())
    }
    fn prefetch(&mut self, releases: Vec<Release>) {
        self.prefetched = releases.into_iter().map(|r| r.package).collect();
    }
    fn fetch(&mut self, release: &Release) -> Result<TempDir> {
        let dir = TempDir::new("tillyos-software-test-")?;
        self.run(Command::download(
            release,
            &dir.path().join(format!("{}.deb", release.package)),
        ))?;
        Ok(dir)
    }
    fn sources_dir(&mut self) -> Result<PathBuf> {
        Ok(PathBuf::from("/etc/apt/sources.list.d"))
    }
    fn report(&mut self, event: Event) {
        self.events.push(event);
    }
}

impl Fake {
    fn ran(&self, word: &str) -> bool {
        self.commands
            .iter()
            .any(|command| command.args.iter().any(|arg| arg == word))
    }
}

fn apps() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps")
}

fn catalogue() -> Result<Catalogue> {
    Catalogue::load(&apps().join(tillyos::apps::CATALOGUE))
}

fn act(fake: &mut Fake, action: Action, apps: &[&str]) -> Result<bool> {
    let ids: Vec<String> = apps.iter().map(|id| (*id).to_owned()).collect();
    let request = Request {
        action,
        apps: &ids,
        refresh: false,
        root: true,
    };
    Ok(super::run(fake, &catalogue()?, &self::apps(), &request)?)
}

fn run(fake: &mut Fake, apps: &[&str]) -> Result<bool> {
    act(fake, Action::Install, apps)
}

#[test]
fn only_catalogue_apps_from_root() -> Result<()> {
    let catalogue = catalogue()?;
    let mut fake = Fake::default();
    let ask = |fake: &mut Fake, action: Action, ids: &[&str], root: bool| {
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        super::run(
            fake,
            &catalogue,
            &apps(),
            &Request {
                action,
                apps: &ids,
                refresh: true,
                root,
            },
        )
    };
    assert_eq!(
        ask(&mut fake, Action::Install, &["office", "--help"], true),
        Err(Refused::UnknownApp("--help".into()))
    );
    assert_eq!(
        ask(&mut fake, Action::Remove, &["task-gnome-desktop"], true),
        Err(Refused::UnknownApp("task-gnome-desktop".into()))
    );
    assert_eq!(
        ask(&mut fake, Action::Install, &[], true),
        Err(Refused::NoApps)
    );
    assert_eq!(
        ask(&mut fake, Action::Remove, &["office"], false),
        Err(Refused::NotRoot)
    );
    assert!(fake.commands.is_empty() && fake.events.is_empty());
    Ok(())
}

#[test]
fn a_complete_app_reports_its_progress() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&[]), set(&["vlc", "tillyos-apps-media"])],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["media"])?);
    assert_eq!(fake.events.first(), Some(&Event::Started));
    assert!(fake.events.contains(&Event::App { index: 0 }));
    assert_eq!(
        fake.events.last(),
        Some(&Event::Finished {
            index: 0,
            complete: true
        })
    );
    let install = fake
        .commands
        .first()
        .map(|command| command.args.clone())
        .unwrap_or_default();
    assert!(install.ends_with(&[
        "--install-recommends".into(),
        "install".into(),
        "tillyos-apps-media".into()
    ]));
    // VLC becomes the default player, for types without one.
    let mimeapps = fake
        .files
        .get(Path::new(mimeapps::PATH))
        .cloned()
        .unwrap_or_default();
    assert!(mimeapps.contains("video/mp4=vlc.desktop;"));
    Ok(())
}

#[test]
fn an_unreachable_vendor_does_not_hold_back_the_rest() -> Result<()> {
    let mut fake = Fake {
        failing: vec!["tillyos-repo-google-chrome"],
        states: vec![set(&[])],
        ..Fake::default()
    };
    assert!(!run(&mut fake, &["chrome", "mailspring"])?);
    assert!(fake.ran("download-file"), "Mailspring is still downloaded");
    assert!(fake.ran("tillyos-apps-mailspring"), "and installed");
    assert!(fake.events.contains(&Event::Finished {
        index: 1,
        complete: false
    }));
    Ok(())
}

#[test]
fn a_newer_release_is_kept() -> Result<()> {
    let mut fake = Fake {
        versions: BTreeMap::from([("localsend".to_owned(), "1.19.1+66".to_owned())]),
        states: vec![set(&["localsend"])],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["localsend"])?);
    assert!(fake.prefetched.is_empty());
    assert!(!fake.ran("download-file"));
    Ok(())
}

#[test]
fn releases_install_with_their_environment() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&[]), set(&["webmin"])],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["webmin"])?);
    let download = fake
        .commands
        .iter()
        .find(|command| command.args.first().map(String::as_str) == Some("download-file"))
        .ok_or_else(|| Error::invalid("no download"))?;
    assert!(download.args[1].starts_with("https://github.com/webmin/"));
    assert!(download.args[3].starts_with("SHA256:70ef6651"));
    let local_only = ("allow".to_owned(), "127.0.0.1 ::1".to_owned());
    assert!(
        fake.commands
            .iter()
            .any(|command| command.env.contains(&local_only))
    );
    Ok(())
}

#[test]
fn prefetch_deduplicates_and_a_failed_download_skips_local_install() -> Result<()> {
    let mut fake = Fake {
        failing: vec!["download-file"],
        ..Fake::default()
    };
    assert!(!run(&mut fake, &["mailspring", "localsend", "mailspring"])?);
    assert_eq!(fake.prefetched, ["mailspring", "localsend"]);
    assert!(!fake.commands.iter().any(|cmd| cmd.program=="apt-get" && cmd.args.iter().any(|arg| arg.ends_with(".deb"))));
    Ok(())
}

#[test]
fn a_retry_names_the_missing_applications() -> Result<()> {
    let mut fake = Fake {
        states: vec![
            set(&["tillyos-apps-vscode"]),
            set(&["tillyos-apps-vscode"]),
            set(&["code"]),
        ],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["vscode"])?);
    let last = fake
        .commands
        .last()
        .map(|command| command.args.clone())
        .unwrap_or_default();
    assert_eq!(last.last().map(String::as_str), Some("code"));
    Ok(())
}

#[test]
fn build_tools_retry_repairs_missing_included_packages() -> Result<()> {
    let catalogue = catalogue()?;
    let dev = catalogue
        .app("dev")
        .ok_or_else(|| Error::invalid("missing build tools"))?;
    let mut complete = catalogue.all_packages(dev);
    complete.insert(dev.package_name());
    let mut partial = complete.clone();
    assert!(partial.remove("git"));
    let mut first = Fake {
        states: vec![set(&[]), partial.clone()],
        ..Fake::default()
    };
    assert!(!run(&mut first, &["dev"])?);
    assert!(
        !first.ran("git"),
        "APT should handle recommendations initially"
    );
    assert!(first.events.contains(&Event::Output {
        line: "Not installed: git".into()
    }));

    let mut retry = Fake {
        states: vec![partial.clone(), partial, complete.clone()],
        ..Fake::default()
    };
    assert!(run(&mut retry, &["dev"])?);
    assert_eq!(
        retry.commands.last(),
        Some(&Command::apt(&["install", "git"]))
    );

    let mut remove = Fake {
        states: vec![complete, set(&["git"])],
        ..Fake::default()
    };
    assert!(act(&mut remove, Action::Remove, &["dev"])?);
    assert!(
        !remove.ran("git"),
        "included tools are separately removable"
    );
    Ok(())
}

#[test]
fn cockpit_is_local_before_it_is_installed() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&[]), set(&["cockpit"])],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["cockpit"])?);
    let socket = Path::new("/etc/systemd/system/cockpit.socket.d/10-tillyos-local.conf");
    assert!(
        fake.files
            .get(socket)
            .is_some_and(|text| text.contains("127.0.0.1:9090"))
    );
    // Not when the administrator already runs Cockpit.
    let mut fake = Fake {
        states: vec![set(&["cockpit-ws"])],
        ..Fake::default()
    };
    run(&mut fake, &["cockpit"])?;
    assert!(!fake.files.contains_key(socket));
    Ok(())
}

#[test]
fn desktop_variants_and_flathub() -> Result<()> {
    let mut fake = Fake {
        states: vec![
            set(&["gnome-shell"]),
            set(&["gnome-shell", "gnome-shell-extension-gsconnect"]),
        ],
        ..Fake::default()
    };
    assert!(
        run(&mut fake, &["phone"])?,
        "GSConnect stands in for KDE Connect on GNOME"
    );
    assert!(fake.ran("gnome-shell-extension-gsconnect"));

    let mut fake = Fake {
        states: vec![
            set(&["plasma-desktop"]),
            set(&["flatpak", "flatseal", "plasma-discover-backend-flatpak"]),
        ],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["flatpak"])?);
    assert!(fake.ran("plasma-discover-backend-flatpak"));
    assert!(fake.commands.iter().any(
        |command| command.program == "flatpak" && command.args.contains(&"flathub".to_owned())
    ));
    Ok(())
}

#[test]
fn missing_packages_leave_the_app_incomplete() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&["vim", "tmux"])],
        ..Fake::default()
    };
    assert!(!run(&mut fake, &["tools"])?);
    assert!(fake.events.iter().any(
        |event| matches!(event, Event::Output { line } if line.starts_with("Not installed: "))
    ));
    Ok(())
}

#[test]
fn failed_base_lookup_stops_only_the_affected_removal() -> Result<()> {
    for (unknown, removed) in [("vlc", false), ("libvlc5", true)] {
        let mut fake = Fake {
            states: vec![set(&["vlc"]), set(&[])],
            unknown_base: Some(unknown.into()),
            orphans: vec![set(&[]), set(&["libvlc5"])],
            ..Fake::default()
        };
        assert_eq!(act(&mut fake, Action::Remove, &["media"])?, removed);
        assert_eq!(fake.commands.len(), usize::from(removed));
        assert!(fake.events.iter().any(|event| matches!(event,
            Event::Output { line } if line.contains("incomplete package query"))));
    }
    Ok(())
}

#[test]
fn removing_takes_only_the_apps_own_packages() -> Result<()> {
    let mut fake = Fake {
        states: vec![
            set(&["vlc", "tillyos-apps-media", "gnome-shell"]),
            set(&["gnome-shell"]),
        ],
        ..Fake::default()
    };
    assert!(act(&mut fake, Action::Remove, &["media"])?);
    let remove = fake
        .commands
        .last()
        .ok_or_else(|| Error::invalid("nothing ran"))?;
    assert_eq!(remove.program, "dpkg", "dpkg removes only what it is given");
    assert_eq!(remove.args, ["--remove", "vlc", "tillyos-apps-media"]);
    Ok(())
}

#[test]
fn a_removal_that_takes_other_software_is_refused() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&["git", "devscripts"])],
        also_removes: set(&["devscripts", "task-gnome-desktop"]),
        ..Fake::default()
    };
    assert!(!act(&mut fake, Action::Remove, &["git"])?);
    assert!(fake.commands.is_empty(), "nothing is removed");
    assert!(fake.events.contains(&Event::Blocked {
        index: 0,
        packages: vec!["devscripts".into(), "task-gnome-desktop".into()],
    }));
    Ok(())
}

#[test]
fn removal_matches_the_desktop_variant_shown_on_the_card() -> Result<()> {
    let gsconnect = "gnome-shell-extension-gsconnect";
    for (desktop, target, keep) in [
        ("gnome-shell", gsconnect, "kdeconnect"),
        ("plasma-desktop", "kdeconnect", gsconnect),
    ] {
        let mut fake = Fake {
            states: vec![
                set(&[desktop, target, keep, "tillyos-apps-phone"]),
                set(&[desktop, keep]),
            ],
            ..Fake::default()
        };
        assert!(act(&mut fake, Action::Remove, &["phone"])?);
        assert_eq!(fake.commands.len(), 1);
        assert_eq!(
            fake.commands[0].args,
            ["--remove", target, "tillyos-apps-phone"]
        );
    }
    Ok(())
}

#[test]
fn base_system_packages_stay() -> Result<()> {
    // wget and file are standard Debian packages: removing the transfer
    // tools leaves them.
    let installed = set(&["wget", "file", "curl", "7zip"]);
    let mut fake = Fake {
        states: vec![installed, set(&["wget", "file"])],
        base: set(&["wget", "file"]),
        ..Fake::default()
    };
    assert!(act(&mut fake, Action::Remove, &["files"])?);
    assert_eq!(
        fake.commands.last().map(|command| command.args.clone()),
        Some(vec!["--remove".into(), "curl".into(), "7zip".into()])
    );
    // An app that is all base system cannot be removed.
    let mut fake = Fake {
        states: vec![set(&["wget"])],
        base: set(&["wget"]),
        ..Fake::default()
    };
    assert!(!act(&mut fake, Action::Remove, &["files"])?);
    assert!(fake.commands.is_empty());
    assert!(fake.events.contains(&Event::Blocked {
        index: 0,
        packages: Vec::new()
    }));
    Ok(())
}

#[test]
fn removing_what_is_already_gone() -> Result<()> {
    // Only the app's own package is left: it goes, and that is all.
    let mut fake = Fake {
        states: vec![set(&["tillyos-apps-media"]), set(&[])],
        ..Fake::default()
    };
    assert!(act(&mut fake, Action::Remove, &["media"])?);
    assert_eq!(
        fake.commands.last().map(|command| command.args.clone()),
        Some(vec!["--remove".into(), "tillyos-apps-media".into()])
    );
    let mut fake = Fake::default();
    assert!(act(&mut fake, Action::Remove, &["media"])?);
    assert!(fake.commands.is_empty());
    Ok(())
}

#[test]
fn cleanup_keeps_the_architecture_of_newly_unused_libraries() -> Result<()> {
    use crate::system::simulated_removals;
    let mut fake = Fake {
        states: vec![set(&["vlc"]), set(&[])],
        orphans: vec![
            simulated_removals("Remv libexample [1]"),
            simulated_removals("Remv libexample [1]\nRemv libexample:armhf [1]"),
        ],
        ..Fake::default()
    };
    assert!(act(&mut fake, Action::Remove, &["media"])?);
    assert_eq!(fake.commands.len(), 2);
    assert_eq!(fake.commands[1].args, ["--remove", "libexample:armhf"]);
    Ok(())
}

#[test]
fn only_the_dependencies_a_removal_leaves_behind_go() -> Result<()> {
    let mut fake = Fake {
        states: vec![
            set(&["vlc", "libvlc5", "old-lib", "libc6"]),
            set(&["old-lib"]),
        ],
        // old-lib was unneeded before; libvlc5 and the base libc6 only after.
        orphans: vec![
            set(&["old-lib"]),
            set(&["old-lib", "libvlc5", "libc6", "tillyos-x"]),
        ],
        base: set(&["libc6"]),
        ..Fake::default()
    };
    assert!(act(&mut fake, Action::Remove, &["media"])?);
    let removals: Vec<Vec<String>> = fake
        .commands
        .iter()
        .filter(|command| command.program == "dpkg")
        .map(|command| command.args.clone())
        .collect();
    assert_eq!(
        removals,
        [
            vec!["--remove".to_owned(), "vlc".to_owned()],
            vec!["--remove".to_owned(), "libvlc5".to_owned()]
        ]
    );
    Ok(())
}
