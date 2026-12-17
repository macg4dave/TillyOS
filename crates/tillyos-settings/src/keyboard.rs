//! The built-in ChromeOS keyboard: its top row and Search key.
//!
//! ChromeOS keyboards (`cros_ec_keyb`) report the top row's matrix scancodes,
//! left to right, in sysfs `function_row_physmap`. Every key's default keycode
//! comes from the device tree's `linux,keymap`; the Search key is the one the
//! keymap gives `KEY_LEFTMETA`. The settings are one udev rule that gives every
//! key it covers an explicit keycode, so switching back to a default needs no
//! reboot (removing a rule would not restore the kernel's keymap until reboot).

mod settings;
#[cfg(all(test, unix))]
mod tests;

pub(crate) use settings::{KeyboardChange, KeyboardSettings, SearchKeyMode, TopRowMode};

use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil;
use tillyos::process::Cmd;

/// The rule the installer ships (F1–F10 on Magneton); this program owns it
/// on the installed system.
const RULE_PATH: &str = "/etc/udev/rules.d/99-magneton-function-keys.rules";

/// Rewritten after every change, once the keyboard is back (or the change
/// failed). The GNOME Shell extension watches this, not the rule: while the
/// keyboard is detached its status reads as unavailable, and a refresh
/// triggered by the rule then hid the Keyboard tile and icon until the next
/// change (seen after changing the top row in the first-run wizard).
pub(crate) const CHANGED_STAMP: &str = "/run/tillyos-settings-keyboard";

/// `KEY_LEFTMETA`, the Search key's keycode in ChromeOS keymaps.
const KEY_LEFTMETA: u16 = 125;

/// A key: its matrix scancode and its firmware (device-tree) keycode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    scancode: u16,
    default_keycode: u16,
}

/// The built-in keyboard that has a ChromeOS top row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChromebookKeyboard {
    /// The keyboard controller's sysfs directory. Its input and event nodes
    /// are looked up when needed, because re-attaching the keyboard replaces them.
    controller_syspath: PathBuf,
    /// The keyboard controller's sysfs name, which the rule matches.
    controller: String,
    /// The keyboard input device's name. The controller may have other input
    /// devices (such as `cros_ec_buttons`).
    input_name: String,
    /// The top row, left to right.
    top_row: Vec<Key>,
    /// Every matrix position the keymap gives the Search keycode. Keymaps can
    /// list more than one, for keyboards wired differently.
    search: Vec<Key>,
}

impl ChromebookKeyboard {
    /// Find the keyboard under `sys` (normally `/sys`). `None` if this
    /// machine has no ChromeOS top row.
    pub(crate) fn discover(sys: &Path) -> Result<Option<Self>> {
        for event in sorted_entries(&sys.join("class/input"))? {
            if !is_named(&event, "event") {
                continue;
            }
            let controller = event.join("device/device");
            let physmap = controller.join("function_row_physmap");
            if physmap.is_file() {
                return Self::read(&event.join("device/name"), &controller, &physmap).map(Some);
            }
        }
        Ok(None)
    }

    fn read(input_name: &Path, controller: &Path, physmap: &Path) -> Result<Self> {
        let controller = fs::canonicalize(controller).at(controller)?;
        let name = controller
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::invalid(format!("{}: no name", controller.display())))?
            .to_owned();
        let node = controller.join("of_node");
        let columns = read_be_u32(&node.join("keypad,num-columns"))?;
        let keymap = parse_keymap(&fsutil::read(&node.join("linux,keymap"))?, columns)?;
        let top_row = parse_physmap(&fsutil::read_text(physmap)?)?
            .into_iter()
            .map(|scancode| {
                keymap
                    .iter()
                    .copied()
                    .find(|key| key.scancode == scancode)
                    .ok_or_else(|| {
                        Error::invalid(format!("top-row scancode {scancode:02x} not in keymap"))
                    })
            })
            .collect::<Result<Vec<_>>>()?;
        let search = keymap
            .iter()
            .copied()
            .filter(|key| key.default_keycode == KEY_LEFTMETA)
            .filter(|key| !top_row.iter().any(|top| top.scancode == key.scancode))
            .collect();
        Ok(ChromebookKeyboard {
            input_name: fsutil::read_text(input_name)?.trim().to_owned(),
            controller_syspath: controller,
            controller: name,
            top_row,
            search,
        })
    }

    /// The number of top-row keys (and so of F-keys in function mode).
    pub(crate) fn top_row_len(&self) -> usize {
        self.top_row.len()
    }

    /// True if the keymap has a Search key.
    pub(crate) fn has_search_key(&self) -> bool {
        !self.search.is_empty()
    }

    /// Each covered key's scancode and the keycode `settings` give it, in
    /// the `KEYBOARD_KEY_*` value syntax of udev's keyboard builtin.
    fn assignments(&self, settings: KeyboardSettings) -> Vec<(u16, String)> {
        let top_row = self.top_row.iter().zip(1..).map(|(key, number)| {
            let value = match settings.top_row {
                TopRowMode::Media => key.default_keycode.to_string(),
                TopRowMode::Function => format!("f{number}"),
            };
            (key.scancode, value)
        });
        let search = self.search.iter().map(|key| {
            let value = match settings.search_key {
                SearchKeyMode::Search => key.default_keycode.to_string(),
                SearchKeyMode::CapsLock => "capslock".to_owned(),
            };
            (key.scancode, value)
        });
        top_row.chain(search).collect()
    }

    /// The udev rule that applies `settings`. It matches the keyboard's own
    /// input device: the controller's other devices (`cros_ec_buttons`)
    /// reject the matrix scancodes. Parent keys (ATTRS) all match one parent,
    /// so the controller is matched in DEVPATH, as the installer's rule does.
    fn rule(&self, settings: KeyboardSettings) -> String {
        let assignments: Vec<String> = self
            .assignments(settings)
            .into_iter()
            .map(|(scancode, value)| format!("ENV{{KEYBOARD_KEY_{scancode:02x}}}=\"{value}\""))
            .collect();
        format!(
            "# Written by TillyOS Settings. {settings:?}\n\
             ACTION==\"add|change\", SUBSYSTEM==\"input\", KERNEL==\"event*\", \
             DEVPATH==\"*/{controller}/input/input*/event*\", ATTRS{{name}}==\"{input_name}\", \
             \\\n  {assignments}, RUN{{builtin}}+=\"keyboard\"\n",
            controller = self.controller,
            input_name = self.input_name,
            assignments = assignments.join(", "),
        )
    }

    /// The settings udev last applied, from the device's `KEYBOARD_KEY_*` properties.
    pub(crate) fn current_settings(&self) -> Result<KeyboardSettings> {
        let properties = Cmd::new("udevadm")
            .args(["info", "--query=property", "--path"])
            .arg(self.event_syspath()?)
            .text()?;
        Ok(self.settings_from_properties(&properties))
    }

    /// A setting counts as changed only if every key it covers has its value;
    /// anything else is the firmware default.
    fn settings_from_properties(&self, properties: &str) -> KeyboardSettings {
        let applied = |settings: KeyboardSettings, keys: &[Key]| {
            self.assignments(settings)
                .into_iter()
                .filter(|(scancode, _)| keys.iter().any(|key| key.scancode == *scancode))
                .all(|(scancode, value)| {
                    let wanted = format!("KEYBOARD_KEY_{scancode:02x}={value}");
                    properties.lines().any(|line| line == wanted)
                })
        };
        let function = KeyboardSettings::DEFAULT.with(KeyboardChange::TopRow(TopRowMode::Function));
        let caps =
            KeyboardSettings::DEFAULT.with(KeyboardChange::SearchKey(SearchKeyMode::CapsLock));
        KeyboardSettings {
            top_row: if applied(function, &self.top_row) {
                TopRowMode::Function
            } else {
                TopRowMode::Media
            },
            search_key: if self.has_search_key() && applied(caps, &self.search) {
                SearchKeyMode::CapsLock
            } else {
                SearchKeyMode::Search
            },
        }
    }

    /// The keyboard's current evdev node: the `event*` directory of the
    /// controller's input device named `input_name`.
    fn event_syspath(&self) -> Result<PathBuf> {
        for input in sorted_entries(&self.controller_syspath.join("input"))? {
            let name = fsutil::read_text(&input.join("name"))?;
            if name.trim() != self.input_name {
                continue;
            }
            if let Some(event) = sorted_entries(&input)?
                .into_iter()
                .find(|path| is_named(path, "event"))
            {
                return Ok(event);
            }
        }
        Err(Error::invalid(format!(
            "{}: no {} event device",
            self.controller_syspath.display(),
            self.input_name
        )))
    }

    /// Apply one change, keeping the other settings as udev has them. Needs root.
    pub(crate) fn apply(&self, change: KeyboardChange) -> Result<()> {
        let settings = self.current_settings()?.with(change);
        fsutil::replace_file(Path::new(RULE_PATH), self.rule(settings))?;
        let applied = self.reload_and_reattach();
        // Tell watchers to read the state again, whatever the outcome.
        let stamped = fsutil::replace_file(
            Path::new(CHANGED_STAMP),
            format!(
                "{settings:?} {}\n",
                if applied.is_ok() { "ok" } else { "failed" }
            ),
        );
        applied.and(stamped)
    }

    fn reload_and_reattach(&self) -> Result<()> {
        // udevd rereads changed rules only every few seconds; without this a
        // second switch soon after the first applies the old rule.
        Cmd::new("udevadm").args(["control", "--reload"]).run()?;
        self.reattach()?;
        Cmd::new("udevadm").arg("settle").run()
    }

    /// Unbind and rebind the keyboard driver, so the keyboard comes back as a
    /// new device with the new keymap. A `change` event alone updates the
    /// kernel keymap, but libinput keeps the key list it read when it opened
    /// the device and drops keycodes that were not on it, so keys switched to
    /// media codes in a session started in F-key mode did nothing.
    fn reattach(&self) -> Result<()> {
        let link = self.controller_syspath.join("driver");
        let driver = fs::canonicalize(&link).at(&link)?;
        fsutil::write(&driver.join("unbind"), &self.controller)?;
        // Until the bind succeeds the built-in keyboard is gone. Probing talks
        // to the EC, which can fail transiently, so try more than once.
        let bind = driver.join("bind");
        let mut result = fsutil::write(&bind, &self.controller);
        for _ in 0..4 {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
            result = fsutil::write(&bind, &self.controller);
        }
        result
    }
}

/// True if the last path component starts with `prefix`.
fn is_named(path: &Path, prefix: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(prefix))
}

/// The entries of `dir`, sorted by path.
fn sorted_entries(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(dir)
        .at(dir)?
        .map(|entry| entry.map(|entry| entry.path()).at(dir))
        .collect::<Result<Vec<_>>>()?;
    entries.sort();
    Ok(entries)
}

/// `function_row_physmap`: hexadecimal scancodes separated by spaces.
fn parse_physmap(text: &str) -> Result<Vec<u16>> {
    let codes = text
        .split_whitespace()
        .map(|token| {
            u16::from_str_radix(token, 16)
                .map_err(|_| Error::invalid(format!("bad top-row scancode {token:?}")))
        })
        .collect::<Result<Vec<_>>>()?;
    if codes.is_empty() {
        return Err(Error::invalid("empty function_row_physmap"));
    }
    Ok(codes)
}

/// `linux,keymap`: big-endian u32 cells of row (8 bits), column (8), keycode (16).
/// The driver's scancode is `row << row_shift | column`, with `row_shift` the
/// bits needed for the column count (`get_count_order`).
fn parse_keymap(bytes: &[u8], columns: u32) -> Result<Vec<Key>> {
    let (cells, remainder) = bytes.as_chunks::<4>();
    if !remainder.is_empty() || columns == 0 {
        return Err(Error::invalid("malformed linux,keymap"));
    }
    let row_shift = u32::BITS - columns.saturating_sub(1).leading_zeros();
    cells
        .iter()
        .map(|&[row, column, high, low]| {
            let scancode = (u32::from(row) << row_shift) | u32::from(column);
            let scancode = u16::try_from(scancode)
                .map_err(|_| Error::invalid("keymap scancode out of range"))?;
            Ok(Key {
                scancode,
                default_keycode: u16::from_be_bytes([high, low]),
            })
        })
        .collect()
}

fn read_be_u32(path: &Path) -> Result<u32> {
    let bytes = fsutil::read(path)?;
    let cell: [u8; 4] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| Error::invalid(format!("{}: expected one u32 cell", path.display())))?;
    Ok(u32::from_be_bytes(cell))
}

/// The read-only `keyboard status` report for desktop integrations (the
/// GNOME Shell extension): `key=value` lines using the same setting and
/// value names as the root commands. No root needed.
pub(crate) fn status_report(keyboard: Option<&ChromebookKeyboard>) -> Result<String> {
    let Some(keyboard) = keyboard else {
        return Ok("available=false\n".to_owned());
    };
    let settings = keyboard.current_settings()?;
    Ok(status_lines(keyboard, settings))
}

fn status_lines(keyboard: &ChromebookKeyboard, settings: KeyboardSettings) -> String {
    let mut changes = vec![KeyboardChange::TopRow(settings.top_row)];
    if keyboard.has_search_key() {
        changes.push(KeyboardChange::SearchKey(settings.search_key));
    }
    let mut lines = vec![
        "available=true".to_owned(),
        format!("function-key-count={}", keyboard.top_row_len()),
    ];
    lines.extend(changes.into_iter().map(|change| {
        let [setting, value] = change.as_args();
        format!("{setting}={value}")
    }));
    lines.join("\n") + "\n"
}
