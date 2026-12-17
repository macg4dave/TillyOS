use super::*;
use std::os::unix::fs::symlink;
use tillyos::fsutil::TempDir;

/// Magneton's top row: physmap order and device-tree media keycodes.
const MAGNETON_TOP_ROW: [(u16, u16); 10] = [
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

/// Magneton's keymap gives Search (KEY_LEFTMETA) to two matrix positions.
const MAGNETON_SEARCH: [u16; 2] = [0x01, 0x30];

fn keymap_cell(scancode: u16, keycode: u16) -> [u8; 4] {
    let [row, column] = [scancode >> 4, scancode & 0xf].map(|v| v.to_be_bytes()[1]);
    let [high, low] = keycode.to_be_bytes();
    [row, column, high, low]
}

fn keymap(search: &[u16]) -> Vec<u8> {
    let mut cells: Vec<[u8; 4]> = MAGNETON_TOP_ROW
        .iter()
        .map(|&(scancode, code)| keymap_cell(scancode, code))
        .collect();
    cells.extend(
        search
            .iter()
            .map(|&scancode| keymap_cell(scancode, KEY_LEFTMETA)),
    );
    cells.push(keymap_cell(0x7c, 30)); // an ordinary key ('a') elsewhere
    cells.concat()
}

/// A fake /sys with a Magneton-like keyboard controller whose keymap has
/// the given Search positions.
fn fake_sys(search: &[u16]) -> Result<TempDir> {
    let sys = TempDir::new("tillyos-settings-test-")?;
    let root = sys.path();
    let plain = root.join("class/input/event0/device/device");
    fs::create_dir_all(&plain).at(&plain)?;
    let controller = root.join("devices/soc/ec@0:keyboard-controller");
    let node = controller.join("of_node");
    fs::create_dir_all(&node).at(&node)?;
    let physmap: Vec<String> = MAGNETON_TOP_ROW
        .iter()
        .map(|(s, _)| format!("{s:02x}"))
        .collect();
    fsutil::write(
        &controller.join("function_row_physmap"),
        physmap.join(" ") + "\n",
    )?;
    fsutil::write(&node.join("keypad,num-columns"), 13u32.to_be_bytes())?;
    fsutil::write(&node.join("linux,keymap"), keymap(search))?;
    // The controller's input devices: buttons first, then the keyboard.
    for (input, event, name) in [
        ("input0", "event0", "cros_ec_buttons"),
        ("input1", "event1", "cros_ec"),
    ] {
        let dir = controller.join("input").join(input);
        fs::create_dir_all(dir.join(event)).at(&dir)?;
        fsutil::write(&dir.join("name"), format!("{name}\n"))?;
        symlink(&controller, dir.join("device")).at(&dir)?;
    }
    let class = root.join("class/input/event1");
    fs::create_dir_all(&class).at(&class)?;
    symlink(controller.join("input/input1"), class.join("device")).at(&class)?;
    Ok(sys)
}

fn keyboard_with(search: &[u16]) -> Result<ChromebookKeyboard> {
    let sys = fake_sys(search)?;
    ChromebookKeyboard::discover(sys.path())?.ok_or_else(|| Error::invalid("no keyboard found"))
}

fn magneton() -> Result<ChromebookKeyboard> {
    keyboard_with(&MAGNETON_SEARCH)
}

fn settings(top_row: TopRowMode, search_key: SearchKeyMode) -> KeyboardSettings {
    KeyboardSettings {
        top_row,
        search_key,
    }
}

/// udev properties as `udevadm info` prints them after `settings` applied.
fn properties(keyboard: &ChromebookKeyboard, settings: KeyboardSettings) -> String {
    keyboard
        .assignments(settings)
        .into_iter()
        .map(|(scancode, value)| format!("KEYBOARD_KEY_{scancode:02x}={value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn finds_the_top_row_and_search_keys() -> Result<()> {
    let keyboard = magneton()?;
    assert_eq!(keyboard.controller, "ec@0:keyboard-controller");
    assert_eq!(keyboard.top_row_len(), 10);
    let top: Vec<(u16, u16)> = keyboard
        .top_row
        .iter()
        .map(|k| (k.scancode, k.default_keycode))
        .collect();
    assert_eq!(top, MAGNETON_TOP_ROW);
    let search: Vec<u16> = keyboard.search.iter().map(|k| k.scancode).collect();
    assert_eq!(search, MAGNETON_SEARCH);
    Ok(())
}

#[test]
fn a_keymap_without_search_has_no_search_setting() -> Result<()> {
    let keyboard = keyboard_with(&[])?;
    assert!(!keyboard.has_search_key());
    let rule = keyboard.rule(settings(TopRowMode::Media, SearchKeyMode::CapsLock));
    assert!(!rule.contains("capslock"));
    Ok(())
}

#[test]
fn finds_the_keyboard_event_node_not_the_buttons() -> Result<()> {
    let sys = fake_sys(&MAGNETON_SEARCH)?;
    let keyboard = ChromebookKeyboard::discover(sys.path())?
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
    assert_eq!(ChromebookKeyboard::discover(sys.path())?, None);
    Ok(())
}

#[test]
fn rule_maps_function_keys_and_caps_lock() -> Result<()> {
    let rule = magneton()?.rule(settings(TopRowMode::Function, SearchKeyMode::CapsLock));
    // Only the keyboard's own input device, never cros_ec_buttons.
    assert!(rule.contains(
        "DEVPATH==\"*/ec@0:keyboard-controller/input/input*/event*\", ATTRS{name}==\"cros_ec\""
    ));
    assert!(!rule.contains("KERNELS=="));
    assert!(rule.contains("ENV{KEYBOARD_KEY_02}=\"f1\""));
    assert!(rule.contains("ENV{KEYBOARD_KEY_04}=\"f10\""));
    assert!(rule.contains("ENV{KEYBOARD_KEY_01}=\"capslock\""));
    assert!(rule.contains("ENV{KEYBOARD_KEY_30}=\"capslock\""));
    assert!(rule.ends_with("RUN{builtin}+=\"keyboard\"\n"));
    Ok(())
}

#[test]
fn default_rule_restores_every_firmware_keycode() -> Result<()> {
    let rule = magneton()?.rule(KeyboardSettings::DEFAULT);
    for (scancode, code) in MAGNETON_TOP_ROW {
        assert!(rule.contains(&format!("ENV{{KEYBOARD_KEY_{scancode:02x}}}=\"{code}\"")));
    }
    for scancode in MAGNETON_SEARCH {
        assert!(rule.contains(&format!("ENV{{KEYBOARD_KEY_{scancode:02x}}}=\"125\"")));
    }
    assert!(!rule.contains("\"f1\"") && !rule.contains("capslock"));
    Ok(())
}

#[test]
fn reads_back_every_combination() -> Result<()> {
    let keyboard = magneton()?;
    for top_row in [TopRowMode::Media, TopRowMode::Function] {
        for search_key in [SearchKeyMode::Search, SearchKeyMode::CapsLock] {
            let applied = settings(top_row, search_key);
            let read = keyboard.settings_from_properties(&properties(&keyboard, applied));
            assert_eq!(read, applied);
        }
    }
    Ok(())
}

#[test]
fn partial_or_missing_mappings_read_as_defaults() -> Result<()> {
    let keyboard = magneton()?;
    let all = properties(
        &keyboard,
        settings(TopRowMode::Function, SearchKeyMode::CapsLock),
    );
    let partial = all
        .replace("KEYBOARD_KEY_04=f10", "KEYBOARD_KEY_04=115")
        .replace("KEYBOARD_KEY_30=capslock", "KEYBOARD_KEY_30=125");
    assert_eq!(
        keyboard.settings_from_properties(&partial),
        KeyboardSettings::DEFAULT
    );
    // The installer's original rule: F-keys only, Search untouched.
    let installer = properties(
        &keyboard,
        settings(TopRowMode::Function, SearchKeyMode::Search),
    )
    .lines()
    .filter(|line| !line.contains("=125"))
    .collect::<Vec<_>>()
    .join("\n");
    assert_eq!(
        keyboard.settings_from_properties(&installer),
        settings(TopRowMode::Function, SearchKeyMode::Search)
    );
    assert_eq!(
        keyboard.settings_from_properties(""),
        KeyboardSettings::DEFAULT
    );
    Ok(())
}

#[test]
fn one_change_keeps_the_other_setting() {
    let start = settings(TopRowMode::Function, SearchKeyMode::Search);
    assert_eq!(
        start.with(KeyboardChange::SearchKey(SearchKeyMode::CapsLock)),
        settings(TopRowMode::Function, SearchKeyMode::CapsLock)
    );
    assert_eq!(
        start.with(KeyboardChange::TopRow(TopRowMode::Media)),
        settings(TopRowMode::Media, SearchKeyMode::Search)
    );
}

#[test]
fn rejects_malformed_sysfs_data() {
    assert!(parse_physmap("").is_err());
    assert!(parse_physmap("02 zz").is_err());
    assert!(parse_keymap(&[0, 1, 2], 13).is_err());
    assert!(parse_keymap(&[0, 1, 0, 30], 0).is_err());
}

#[test]
fn change_arguments_round_trip_and_reject_unknowns() {
    for change in [
        KeyboardChange::TopRow(TopRowMode::Media),
        KeyboardChange::TopRow(TopRowMode::Function),
        KeyboardChange::SearchKey(SearchKeyMode::Search),
        KeyboardChange::SearchKey(SearchKeyMode::CapsLock),
    ] {
        let [setting, value] = change.as_args();
        assert_eq!(KeyboardChange::from_args(setting, value), Some(change));
    }
    assert_eq!(KeyboardChange::from_args("top-row", "caps-lock"), None);
    assert_eq!(KeyboardChange::from_args("search-key", "F-keys"), None);
}

#[test]
fn status_report_names_settings_like_the_root_commands() -> Result<()> {
    let lines = status_lines(
        &magneton()?,
        settings(TopRowMode::Function, SearchKeyMode::CapsLock),
    );
    assert_eq!(
        lines,
        "available=true\nfunction-key-count=10\ntop-row=function\nsearch-key=caps-lock\n"
    );
    let without_search = status_lines(&keyboard_with(&[])?, KeyboardSettings::DEFAULT);
    assert!(!without_search.contains("search-key"));
    assert_eq!(status_report(None)?, "available=false\n");
    Ok(())
}

/// The extension refreshes on the stamp written after a change has applied.
/// It watched the rule, written before the keyboard is detached, and read
/// the keyboard as gone: the Keyboard tile and icon vanished after a change
/// made in the wizard.
#[test]
fn extension_watches_the_stamp_written_after_a_change() {
    let extension = include_str!("../../gnome-shell/tillyos-settings@tillyos.org/extension.js");
    assert!(extension.contains(&format!("const CHANGED_STAMP = '{CHANGED_STAMP}';")));
    assert!(extension.contains("Gio.File.new_for_path(CHANGED_STAMP)"));
    assert!(!extension.contains(RULE_PATH));
}
