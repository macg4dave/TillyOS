//! The Chromebook top row: media keys or F1–Fn.
//!
//! ChromeOS keyboards (`cros_ec_keyb`) report the top row's matrix scancodes,
//! left to right, in sysfs `function_row_physmap`. Their default media
//! keycodes come from the device tree's `linux,keymap`. The setting is a udev
//! rule that gives every top-row scancode an explicit keycode for the chosen
//! mode, so switching takes effect on `udevadm trigger` without a reboot
//! (removing a rule would not restore the kernel's keymap until reboot).

use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil;
use tillyos::process::Cmd;

/// The rule the installer ships (F1–F10 on Magneton); this program owns it
/// on the installed system.
pub(crate) const RULE_PATH: &str = "/etc/udev/rules.d/99-magneton-function-keys.rules";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TopRowMode {
    /// Back, refresh, brightness, volume and the rest, as printed on the keys.
    Media,
    /// F1 to Fn, left to right.
    Function,
}

impl TopRowMode {
    pub(crate) fn as_arg(self) -> &'static str {
        match self {
            TopRowMode::Media => "media",
            TopRowMode::Function => "function",
        }
    }

    pub(crate) fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "media" => Some(TopRowMode::Media),
            "function" => Some(TopRowMode::Function),
            _ => None,
        }
    }
}

/// A key in the top row: its matrix scancode and its default (media) keycode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TopRowKey {
    scancode: u16,
    media_keycode: u16,
}

/// The built-in keyboard that has a ChromeOS top row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopRowKeyboard {
    /// The keyboard controller's sysfs directory. Its input and event nodes
    /// are looked up when needed, because re-attaching the keyboard replaces them.
    controller_syspath: PathBuf,
    /// The keyboard controller's sysfs name, which the rule matches.
    controller: String,
    /// The keyboard input device's name. The controller may have other input
    /// devices (such as `cros_ec_buttons`).
    input_name: String,
    keys: Vec<TopRowKey>,
}

impl TopRowKeyboard {
    /// Find the keyboard under `sys` (normally `/sys`). `None` if this
    /// machine has no ChromeOS top row.
    pub(crate) fn discover(sys: &Path) -> Result<Option<Self>> {
        let class = sys.join("class/input");
        let mut events: Vec<PathBuf> = fs::read_dir(&class)
            .at(&class)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("event"))
            })
            .collect();
        events.sort();
        for event in events {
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
        let scancodes = parse_physmap(&fsutil::read_text(physmap)?)?;
        let node = controller.join("of_node");
        let columns = read_be_u32(&node.join("keypad,num-columns"))?;
        let keymap = parse_keymap(&fsutil::read(&node.join("linux,keymap"))?, columns)?;
        let keys = scancodes
            .into_iter()
            .map(|scancode| {
                keymap
                    .iter()
                    .find(|(code, _)| *code == scancode)
                    .map(|&(_, media_keycode)| TopRowKey {
                        scancode,
                        media_keycode,
                    })
                    .ok_or_else(|| {
                        Error::invalid(format!("top-row scancode {scancode:02x} not in keymap"))
                    })
            })
            .collect::<Result<_>>()?;
        Ok(TopRowKeyboard {
            input_name: fsutil::read_text(input_name)?.trim().to_owned(),
            controller_syspath: controller,
            controller: name,
            keys,
        })
    }

    /// The number of top-row keys (and so of F-keys in function mode).
    pub(crate) fn key_count(&self) -> usize {
        self.keys.len()
    }

    /// The udev rule that maps every top-row key for `mode`.
    pub(crate) fn rule(&self, mode: TopRowMode) -> String {
        let assignments: Vec<String> = self
            .keys
            .iter()
            .zip(1..)
            .map(|(key, number)| {
                let value = match mode {
                    TopRowMode::Media => key.media_keycode.to_string(),
                    TopRowMode::Function => format!("f{number}"),
                };
                format!("ENV{{KEYBOARD_KEY_{:02x}}}=\"{value}\"", key.scancode)
            })
            .collect();
        format!(
            "# Written by TillyOS Settings: top-row keys as {mode} keys.\n\
             ACTION==\"add|change\", SUBSYSTEM==\"input\", KERNEL==\"event*\", \
             KERNELS==\"{controller}\", \\\n  {assignments}, RUN{{builtin}}+=\"keyboard\"\n",
            mode = mode.as_arg(),
            controller = self.controller,
            assignments = assignments.join(", "),
        )
    }

    /// The mode udev last applied, from the device's `KEYBOARD_KEY_*` properties.
    pub(crate) fn current_mode(&self) -> Result<TopRowMode> {
        let properties = Cmd::new("udevadm")
            .args(["info", "--query=property", "--path"])
            .arg(self.event_syspath()?)
            .text()?;
        Ok(self.mode_from_properties(&properties))
    }

    /// The keyboard's current evdev node: the `event*` directory of the
    /// controller's input device named `input_name`.
    fn event_syspath(&self) -> Result<PathBuf> {
        for input in sorted_entries(&self.controller_syspath.join("input"))? {
            let name = fsutil::read_text(&input.join("name"))?;
            if name.trim() != self.input_name {
                continue;
            }
            if let Some(event) = sorted_entries(&input)?.into_iter().find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("event"))
            }) {
                return Ok(event);
            }
        }
        Err(Error::invalid(format!(
            "{}: no {} event device",
            self.controller_syspath.display(),
            self.input_name
        )))
    }

    fn mode_from_properties(&self, properties: &str) -> TopRowMode {
        let all_function = self.keys.iter().zip(1..).all(|(key, number)| {
            let wanted = format!("KEYBOARD_KEY_{:02x}=f{number}", key.scancode);
            properties.lines().any(|line| line == wanted)
        });
        if all_function {
            TopRowMode::Function
        } else {
            TopRowMode::Media
        }
    }

    /// Write the rule and re-apply it to the running keyboard. Needs root.
    pub(crate) fn apply(&self, mode: TopRowMode) -> Result<()> {
        fsutil::replace_file(Path::new(RULE_PATH), self.rule(mode))?;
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
        fsutil::write(&driver.join("bind"), &self.controller)
    }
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
fn parse_keymap(bytes: &[u8], columns: u32) -> Result<Vec<(u16, u16)>> {
    if bytes.len() % 4 != 0 || columns == 0 {
        return Err(Error::invalid("malformed linux,keymap"));
    }
    let row_shift = u32::BITS - columns.saturating_sub(1).leading_zeros();
    bytes
        .chunks_exact(4)
        .map(|cell| {
            let [row, column, high, low] = [cell[0], cell[1], cell[2], cell[3]];
            let scancode = (u32::from(row) << row_shift) | u32::from(column);
            let scancode = u16::try_from(scancode)
                .map_err(|_| Error::invalid("keymap scancode out of range"))?;
            Ok((scancode, u16::from_be_bytes([high, low])))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tillyos::fsutil::TempDir;

    /// Magneton's top row: physmap order and device-tree media keycodes.
    const MAGNETON: [(u16, u16); 10] = [
        (0x02, 158), // back
        (0x32, 173), // refresh
        (0x22, 372), // fullscreen (KEY_ZOOM)
        (0x12, 120), // overview (KEY_SCALE)
        (0x34, 224), // brightness down
        (0x24, 225), // brightness up
        (0x14, 248), // microphone mute
        (0x29, 113), // mute
        (0x19, 114), // volume down
        (0x04, 115), // volume up
    ];

    fn keymap_cell(scancode: u16, keycode: u16) -> [u8; 4] {
        let [row, column] = [scancode >> 4, scancode & 0xf].map(|v| v.to_be_bytes()[1]);
        let [high, low] = keycode.to_be_bytes();
        [row, column, high, low]
    }

    /// A fake /sys with one plain keyboard and one Magneton-like top row.
    fn fake_sys() -> Result<TempDir> {
        let sys = TempDir::new("tillyos-settings-test-")?;
        let root = sys.path();
        let plain = root.join("class/input/event0/device/device");
        fs::create_dir_all(&plain).at(&plain)?;
        let controller = root.join("devices/soc/ec@0:keyboard-controller");
        let node = controller.join("of_node");
        fs::create_dir_all(&node).at(&node)?;
        let physmap: Vec<String> = MAGNETON.iter().map(|(s, _)| format!("{s:02x}")).collect();
        fsutil::write(
            &controller.join("function_row_physmap"),
            physmap.join(" ") + "\n",
        )?;
        fsutil::write(&node.join("keypad,num-columns"), 13u32.to_be_bytes())?;
        let mut keymap: Vec<u8> = MAGNETON
            .iter()
            .flat_map(|&(scancode, code)| keymap_cell(scancode, code))
            .collect();
        keymap.extend(keymap_cell(0x7c, 30)); // an ordinary key ('a') elsewhere
        fsutil::write(&node.join("linux,keymap"), keymap)?;
        // The controller's input devices: buttons first, then the keyboard.
        for (input, name) in [("input0", "cros_ec_buttons"), ("input1", "cros_ec")] {
            let dir = controller.join("input").join(input);
            let event = dir.join(format!("event{}", &input[5..]));
            fs::create_dir_all(&event).at(&event)?;
            fsutil::write(&dir.join("name"), format!("{name}\n"))?;
            symlink(&controller, dir.join("device")).at(&dir)?;
        }
        let class = root.join("class/input/event1");
        fs::create_dir_all(&class).at(&class)?;
        symlink(controller.join("input/input1"), class.join("device")).at(&class)?;
        Ok(sys)
    }

    fn fake_keyboard() -> Result<TopRowKeyboard> {
        let sys = fake_sys()?;
        TopRowKeyboard::discover(sys.path())?.ok_or_else(|| Error::invalid("no keyboard found"))
    }

    #[test]
    fn finds_the_top_row_and_its_media_keycodes() -> Result<()> {
        let keyboard = fake_keyboard()?;
        assert_eq!(keyboard.controller, "ec@0:keyboard-controller");
        assert_eq!(keyboard.key_count(), 10);
        let found: Vec<(u16, u16)> = keyboard
            .keys
            .iter()
            .map(|k| (k.scancode, k.media_keycode))
            .collect();
        assert_eq!(found, MAGNETON);
        Ok(())
    }

    #[test]
    fn finds_the_keyboard_event_node_not_the_buttons() -> Result<()> {
        let sys = fake_sys()?;
        let keyboard = TopRowKeyboard::discover(sys.path())?
            .ok_or_else(|| Error::invalid("no keyboard found"))?;
        assert_eq!(keyboard.input_name, "cros_ec");
        let event = keyboard.event_syspath()?;
        assert!(
            event.ends_with("input/input1/event1"),
            "{}",
            event.display()
        );
        Ok(())
    }

    #[test]
    fn no_top_row_means_none() -> Result<()> {
        let sys = TempDir::new("tillyos-settings-test-")?;
        let plain = sys.path().join("class/input/event0/device/device");
        fs::create_dir_all(&plain).at(&plain)?;
        assert_eq!(TopRowKeyboard::discover(sys.path())?, None);
        Ok(())
    }

    #[test]
    fn function_rule_numbers_keys_left_to_right() -> Result<()> {
        let rule = fake_keyboard()?.rule(TopRowMode::Function);
        assert!(rule.contains("KERNELS==\"ec@0:keyboard-controller\""));
        assert!(rule.contains("ENV{KEYBOARD_KEY_02}=\"f1\""));
        assert!(rule.contains("ENV{KEYBOARD_KEY_04}=\"f10\""));
        assert!(rule.ends_with("RUN{builtin}+=\"keyboard\"\n"));
        Ok(())
    }

    #[test]
    fn media_rule_restores_every_device_tree_keycode() -> Result<()> {
        let rule = fake_keyboard()?.rule(TopRowMode::Media);
        for (scancode, code) in MAGNETON {
            assert!(rule.contains(&format!("ENV{{KEYBOARD_KEY_{scancode:02x}}}=\"{code}\"")));
        }
        assert!(!rule.contains("\"f1\""));
        Ok(())
    }

    #[test]
    fn mode_is_function_only_when_every_key_is_mapped() -> Result<()> {
        let keyboard = fake_keyboard()?;
        let all = MAGNETON
            .iter()
            .zip(1..)
            .map(|((s, _), n)| format!("KEYBOARD_KEY_{s:02x}=f{n}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(keyboard.mode_from_properties(&all), TopRowMode::Function);
        let partial = all.replace("KEYBOARD_KEY_04=f10", "KEYBOARD_KEY_04=115");
        assert_eq!(keyboard.mode_from_properties(&partial), TopRowMode::Media);
        assert_eq!(keyboard.mode_from_properties(""), TopRowMode::Media);
        Ok(())
    }

    #[test]
    fn rejects_malformed_sysfs_data() {
        assert!(parse_physmap("").is_err());
        assert!(parse_physmap("02 zz").is_err());
        assert!(parse_keymap(&[0, 1, 2], 13).is_err());
        assert!(parse_keymap(&[0, 1, 0, 30], 0).is_err());
    }

    #[test]
    fn mode_arguments_round_trip() {
        for mode in [TopRowMode::Media, TopRowMode::Function] {
            assert_eq!(TopRowMode::from_arg(mode.as_arg()), Some(mode));
        }
        assert_eq!(TopRowMode::from_arg("F-keys"), None);
    }
}
