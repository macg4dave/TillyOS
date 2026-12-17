use std::collections::BTreeMap;

use tillyos::error::Error;
use tillyos::fsutil::TempDir;

use super::*;
use crate::protocol::Event;

/// Records what would happen. `installed` answers with each state in turn
/// and then keeps the last one.
#[derive(Default)]
struct Fake {
    states: Vec<BTreeSet<String>>,
    versions: BTreeMap<String, String>,
    commands: Vec<Command>,
    /// Commands that fail: any whose arguments contain one of these.
    failing: Vec<&'static str>,
    files: BTreeMap<PathBuf, String>,
    events: Vec<Event>,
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
    fn download_dir(&mut self) -> Result<TempDir> {
        TempDir::new("tillyos-software-test-")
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

fn run(fake: &mut Fake, groups: &[&str]) -> Result<bool> {
    let groups: Vec<String> = groups.iter().map(|id| (*id).to_owned()).collect();
    let request = Request {
        groups: &groups,
        refresh: false,
        root: true,
    };
    Ok(install(fake, &catalogue()?, &apps(), &request)?)
}

#[test]
fn only_catalogue_groups_from_root() -> Result<()> {
    let catalogue = catalogue()?;
    let mut fake = Fake::default();
    let groups = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let ask = |fake: &mut Fake, ids: &[&str], root: bool| {
        let groups = groups(ids);
        install(
            fake,
            &catalogue,
            &apps(),
            &Request {
                groups: &groups,
                refresh: true,
                root,
            },
        )
    };
    assert_eq!(
        ask(&mut fake, &["office", "--help"], true),
        Err(Refused::UnknownGroup("--help".into()))
    );
    assert_eq!(ask(&mut fake, &[], true), Err(Refused::NoGroups));
    assert_eq!(ask(&mut fake, &["office"], false), Err(Refused::NotRoot));
    assert!(fake.commands.is_empty() && fake.events.is_empty());
    Ok(())
}

#[test]
fn a_complete_group_reports_its_progress() -> Result<()> {
    let mut fake = Fake {
        states: vec![set(&[]), set(&["vlc", "tillyos-apps-media"])],
        ..Fake::default()
    };
    assert!(run(&mut fake, &["media"])?);
    assert_eq!(fake.events.first(), Some(&Event::Started));
    assert!(fake.events.contains(&Event::Group { index: 0 }));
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
    assert!(!run(&mut fake, &["essentials"])?);
    assert!(fake.ran("download-file"), "Mailspring is still downloaded");
    assert!(
        fake.ran("tillyos-apps-essentials"),
        "and the group package installed"
    );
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
fn missing_applications_leave_the_group_incomplete() -> Result<()> {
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
