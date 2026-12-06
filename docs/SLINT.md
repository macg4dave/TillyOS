# Slint standards

TillyOS's graphical tools use [Slint](https://slint.dev). These rules apply to
every change to a `.slint` file, to UI text, and to the Rust code that connects
a model to the UI, whether a person or an AI agent writes it. They add to the
Rust rules in [RUST.md](RUST.md); where both apply, both hold.

Rules marked **MUST** or **MUST NOT** are not optional. Breaking one is a
failed change even if the program works.

## Version and build

- Slint is pinned to its minor release, `~1.19.1`, because Slint can change
  behaviour between minor releases. Slint 1.19 needs Rust 1.95; TillyOS builds
  with Debian 13's `rustc-web` 1.96 (`rust-version` in the workspace, see
  [RUST.md](RUST.md#build-ci-and-packaging)). Move to a new Slint minor release
  as its own change, and test TillyOS Settings on the Chromebook.
  The workspace uses Cargo's resolver 3, which picks dependency versions that
  support `rust-version`. If a dependency claims support it does not have (as
  `fontdue` 0.9.5 did), pin the last working version with
  `cargo update <crate> --precise <version>` and note it in the change.
- Check that a Slint API or widget exists in 1.19 before using it. Newer
  documentation describes features 1.19 does not have.
- The UI is compiled by `build.rs` with `slint-build`, never the `slint!`
  macro, so UI errors fail the build.
- Backend: `backend-winit` with `renderer-femtovg` (OpenGL ES), and
  `renderer-software` as the fallback. Default features stay off. MUST NOT add
  `backend-qt` (it pulls in a Qt build dependency) or other features without a
  reason given in the change.
- Style: `cosmic` as the base, under TillyOS's own libadwaita-style
  components. TillyOS's desktop is GNOME, so apps follow the
  [GNOME HIG](https://developer.gnome.org/hig/) and look like libadwaita
  apps: a sidebar, a centred page no wider than 600 px, preferences groups
  and boxed lists, Adwaita colours with the purple TillyOS accent, light and
  dark from the desktop setting. Title-case headings, sentence-case
  descriptions, as in GNOME Settings.

## Generated code and lints

- `src/ui.rs` holds only `slint::include_modules!()` and its lint exemption
  (`unsafe_code`, `clippy::all`, `clippy::unwrap_used`, `clippy::expect_used`).
  It is the only exemption in the crate. MUST NOT put other code in that
  module or copy its exemption elsewhere.
- A Slint crate cannot inherit the workspace lints: the workspace forbids
  unsafe code, and `forbid` refuses the generated code's local allow. Its
  `Cargo.toml` repeats the workspace lints with `unsafe_code = "deny"`. Keep
  the two lists in step when the workspace lints change.
- `unsafe` stays out of hand-written code.

## Layout of a Slint crate

```text
build.rs                 compiles ui/app-window.slint
ui/app-window.slint      the window; re-exports the globals Rust uses
ui/theme.slint           global Theme: every size, spacing and font size
ui/state.slint           globals and enums shared with Rust
ui/first-run.slint       the first-run wizard around the pages
ui/pages/pages.slint     the page list (Pages, PageView) both modes use
ui/pages/<area>.slint    one page per settings area
ui/components/*.slint    Adwaita-style pieces, one per file
ui/icons/*.svg           16 px symbolic icons, tinted with `colorize`
src/ui.rs                generated code only
src/app.rs               connects the UI to the model
```

- Sizes, spacing, font sizes and colours (light and dark) come from `Theme`,
  which follows `Palette.color-scheme`. MUST NOT scatter literal sizes or
  colours through components.
- Visible controls come from the Adwaita-style components in
  `ui/components/` (`Sidebar`, `PreferencesGroup`, `BoxedList`, `SwitchRow`,
  `AdwSwitch`). Add a new one (for example a combo row) in the same style
  when a page needs it; MUST NOT mix in `std-widgets` controls, which look
  different. Non-visual `std-widgets` (`Palette`, `ScrollView`) are fine.
- Every custom control sets its `accessible-role`, label and state, and
  works from the keyboard (focus ring, Space/Enter).
- One component per concern, in its own file. Reuse an existing component
  before writing a variant. Keep a component under about 200 lines; past
  that, split it by responsibility.

## Pages and the first-run wizard

TillyOS Settings has two modes in one program and one window: the settings
window (`tillyos-settings`) and the first-run wizard (`tillyos-settings
first-run`), which an XDG autostart entry opens once per user at their first
login. Both show the same page components, so every setting added to
TillyOS Settings is also offered at first login, unless it is advanced.
A few first-login choices (light or dark style) belong to the desktop's own
settings app afterwards and are not in TillyOS Settings.

- A page is a value of `SettingsPage` (`ui/state.slint`), a title and icon
  in `Pages` and an arm in `PageView` (`ui/pages/pages.slint`), and an entry
  in `ALL_PAGES` with `is_available`, `in_settings` and `in_first_run` arms
  (`src/app.rs`). MUST NOT show a page any other way.
- A page is in both modes unless there is a reason. `in_first_run` is false
  for settings most people should not meet at first login, such as the
  Advanced page's firmware settings, which also stay out of desktop
  integrations (the top-bar menu). `in_settings` is false for a setting the
  desktop's own settings app already has, such as Appearance (light or dark
  style): it is offered once at first login and then left to GNOME Settings.
- A page works the same in both modes: it applies each change at once and
  reads it back, so Back, Next and closing the wizard never lose a choice.
  MUST NOT add wizard-only state or an "apply at the end" step.
- The settings window lists every page, and an unavailable one says why.
  The wizard skips pages `is_available` rules out, so it never asks about
  hardware the computer does not have.
- Finishing or closing the wizard writes a stamp for the active desktop under
  `~/.config/tillyos/first-run/`. Delete that desktop's stamp to see the wizard again.

## Rust owns the data; Slint presents it

- Rust reads and changes system state. Slint shows the values Rust gives it
  and raises callbacks; it decides nothing about the system.
- State Rust and Slint share lives in a `global` in `ui/state.slint`, with
  `in` properties for values Rust sets and callbacks for user actions. Purely
  visual state (hover, scroll position, which page is open) may stay in Slint.
- Closed sets cross the boundary as Slint `enum`s (for example
  `ApplyState`), never as strings or magic numbers.
- After a change, Rust reads the setting back and shows what the system
  actually applied, not what was asked for. A failed or cancelled change must
  not leave the UI showing it as done.
- In callbacks, capture `window.as_weak()` and upgrade it. MUST NOT capture a
  strong component handle in its own callback (that makes a reference cycle).
- MUST NOT block the UI thread on I/O, external programs or a password prompt.
  Run the work on a thread and send the result back with
  `Weak::upgrade_in_event_loop`.

## Text and translation

- Every visible or accessible string goes through `@tr("…")`, so the text can
  be extracted for translation (`slint-tr-extractor`). Values go in as
  arguments (`@tr("F1–F{}", count)`); MUST NOT build sentences by
  concatenation.
- Wording is written in the `.slint` files, never built in Rust. Rust sends
  numbers and enums and the UI words them. The one exception is technical
  detail from a failure (an error message from a tool), which is shown as
  given under translated wording.
- British English, plain and short. Say what the setting does in terms of
  what the user sees ("the keys do what is printed on them"), not
  implementation terms (udev, scancodes, GBB).
- Every interactive element has an `accessible-label` if its visible text
  does not already name it.

## Desktop integration

Top-bar indicators, Quick Settings toggles and similar desktop pieces cannot be
Slint: GNOME and KDE accept only their own languages there. Write them in the
language the desktop needs (GJS for GNOME Shell, QML for Plasma), as thin
front ends over the same Rust commands the window uses. See the language
boundaries in [RUST.md](RUST.md#language-boundaries).

## Privileged changes

TillyOS Settings changes system settings, which needs root. The window never
runs as root.

- The window runs the same program through `pkexec` as
  `tillyos-settings <area> <setting> <value>` (for example
  `keyboard top-row media`). The root side matches its arguments exactly
  against closed sets and refuses anything else.
- Each area has one polkit action in `data/org.tillyos.settings.policy`,
  matched by `exec.path` (`/usr/bin/tillyos-settings`) and `exec.argv1` (the
  area). Pick its password policy like GNOME Settings does: hardware
  preferences (keyboard) are `yes` for the active local user; firmware and
  anything that weakens security is `auth_admin_keep` (one password, then a
  few minutes without asking). MUST NOT ask for a password on every change.
- The polkit rules apply only to the installed binary. A build run from
  `target/` falls back to pkexec's generic action and asks every time;
  test password behaviour with `sudo make -C crates/tillyos-settings install`.
- One root subcommand per setting, doing the smallest write that setting
  needs. MUST NOT add a general "run this" or "write this file" subcommand.
- Root-side code goes through the workspace helpers: `tillyos::process::Cmd`
  for external tools (status checked, stderr kept) and
  `tillyos::fsutil::replace_file` for atomic writes.
- A setting must apply without a reboot where the system allows it, and the
  UI must say when one is needed.
- Firmware settings (such as the boot-screen delay) MUST warn the user before
  any step that needs them to press a key or button, and wait until they say
  they are ready. Show the prompts in the window, not only in a log.

## Testing and checking

- Model logic (parsing sysfs and device-tree data, generating rules, reading
  the applied state) has unit tests against fake trees in a temporary
  directory. Tests return `Result` and use `?`; the workspace denies
  `unwrap` and `expect` even in tests.
- The gate in [TESTING.md](../TESTING.md) (`cargo fmt`, `cargo clippy -D
  warnings`, `cargo test`) applies to Slint crates too.
- A UI change is checked by running the program and looking at it, in light
  and dark. MUST ask the owner before starting it on their desktop. If it was
  not looked at, say so in the change.
- A root-side change is checked on hardware: apply each value, read the
  applied state back, and leave the machine as it was found.
