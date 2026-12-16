// TillyOS Keyboard: Quick Settings toggles for the built-in Chromebook keyboard.
//
// A thin front end, as docs/RUST.md requires for desktop integration: it
// reads state with `tillyos-settings keyboard status` and changes it with
// `pkexec tillyos-settings keyboard <setting> <value>` (no password for the
// user at the machine, by the org.tillyos.settings.keyboard polkit action).
// It watches the stamp the Rust program writes after each change, so changes
// made in TillyOS Settings show here once they have applied.

import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension, gettext as _} from 'resource:///org/gnome/shell/extensions/extension.js';
import {QuickMenuToggle, SystemIndicator} from 'resource:///org/gnome/shell/ui/quickSettings.js';

const PROGRAM = '/usr/bin/tillyos-settings';
// Rewritten by the root command after each change, once the keyboard is
// back. Not the udev rule: that is written before the keyboard is detached,
// and a status read then finds no keyboard.
const CHANGED_STAMP = '/run/tillyos-settings-keyboard';
const DESKTOP_ID = 'org.tillyos.Settings.desktop';
const ICON = 'input-keyboard-symbolic';
const REFRESH_DELAY_MS = 300;

Gio._promisify(Gio.Subprocess.prototype, 'communicate_utf8_async');

/** Run argv; resolve to stdout, or reject with its stderr. */
async function run(argv) {
    const proc = Gio.Subprocess.new(argv,
        Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE);
    const [stdout, stderr] = await proc.communicate_utf8_async(null, null);
    if (!proc.get_successful())
        throw new Error(stderr.trim() || `${argv.join(' ')} failed`);
    return stdout;
}

/** `key=value` lines into an object. */
function parseStatus(text) {
    const status = {};
    for (const line of text.split('\n')) {
        const at = line.indexOf('=');
        if (at > 0)
            status[line.slice(0, at)] = line.slice(at + 1);
    }
    return status;
}

/** A menu switch whose state can be set from code without acting on it. */
function addSwitch(menu, label, onToggled) {
    const item = new PopupMenu.PopupSwitchMenuItem(label, false);
    item._tillyosUpdating = false;
    // setToggleState() also emits 'toggled'; only the user's toggles count.
    item.connect('toggled', (_item, state) => {
        if (!item._tillyosUpdating)
            onToggled(state);
    });
    menu.addMenuItem(item);
    return item;
}

function setSwitch(item, state) {
    item._tillyosUpdating = true;
    item.setToggleState(state);
    item._tillyosUpdating = false;
}

const KeyboardToggle = GObject.registerClass(
class KeyboardToggle extends QuickMenuToggle {
    _init(indicator) {
        super._init({title: _('Keyboard'), iconName: ICON, toggleMode: false});
        this.menu.setHeader(ICON, _('Keyboard'));

        this._functionKeys = addSwitch(this.menu, _('Function Keys'),
            on => indicator.change('top-row', on ? 'function' : 'media'));
        this._capsLock = addSwitch(this.menu, _('Search as Caps Lock'),
            on => indicator.change('search-key', on ? 'caps-lock' : 'search'));

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this.menu.addAction(_('Keyboard Settings'), () => indicator.openSettings());

        // The tile itself switches the top row, the most frequent change.
        this.connect('clicked', () =>
            indicator.change('top-row', this.checked ? 'media' : 'function'));
    }

    /** Show `status` from `tillyos-settings keyboard status`. */
    update(status) {
        const functionKeys = status['top-row'] === 'function';
        const hasSearch = 'search-key' in status;
        const capsLock = status['search-key'] === 'caps-lock';

        this.checked = functionKeys;
        setSwitch(this._functionKeys, functionKeys);
        this._capsLock.visible = hasSearch;
        setSwitch(this._capsLock, capsLock);

        const parts = [functionKeys ? _('Function keys') : _('Media keys')];
        if (capsLock)
            parts.push(_('Caps Lock'));
        this.subtitle = parts.join(', ');
    }
});

const KeyboardIndicator = GObject.registerClass(
class KeyboardIndicator extends SystemIndicator {
    _init() {
        super._init();
        this._busy = false;
        this._refreshId = 0;
        this._reading = false;
        this._stale = false;

        this._icon = this._addIndicator();
        this._icon.iconName = ICON;
        this._icon.visible = false;

        this._toggle = new KeyboardToggle(this);
        this._toggle.visible = false;
        this.quickSettingsItems.push(this._toggle);

        this._monitor = Gio.File.new_for_path(CHANGED_STAMP)
            .monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, null);
        this._monitor.connect('changed', () => this._scheduleRefresh());

        this._refresh();
    }

    /** Apply one setting through the Rust program, then show the result. */
    async change(setting, value) {
        if (this._busy)
            return;
        this._busy = true;
        this._stale = true;
        this._cancelRefresh();
        this._toggle.reactive = false;
        try {
            await run(['pkexec', PROGRAM, 'keyboard', setting, value]);
        } catch (error) {
            Main.notifyError(_('Keyboard setting not changed'), error.message);
        } finally {
            this._busy = false;
            // GNOME disables extensions at the lock screen, possibly while
            // pkexec was still running.
            if (this._toggle) {
                this._toggle.reactive = true;
                await this._refresh();
            }
        }
    }

    openSettings() {
        Main.panel.closeQuickSettings();
        Shell.AppSystem.get_default().lookup_app(DESKTOP_ID)?.activate();
    }

    _cancelRefresh() {
        if (this._refreshId)
            GLib.source_remove(this._refreshId);
        this._refreshId = 0;
    }

    _scheduleRefresh() {
        // A local change always reads back when pkexec exits. External
        // changes can send several move and write events for one stamp.
        if (this._busy || !this._toggle)
            return;
        this._stale = true;
        this._cancelRefresh();
        this._refreshId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, REFRESH_DELAY_MS, () => {
            this._refreshId = 0;
            this._refresh();
            return GLib.SOURCE_REMOVE;
        });
    }

    async _refresh() {
        if (this._busy || !this._toggle)
            return;
        if (this._reading) {
            this._stale = true;
            return;
        }
        this._reading = true;
        this._stale = false;
        let status;
        try {
            status = parseStatus(await run([PROGRAM, 'keyboard', 'status']));
        } catch (error) {
            console.warn(`TillyOS Keyboard: ${error.message}`);
            status = {available: 'false'};
        }
        this._reading = false;
        if (!this._toggle || this._busy)
            return;
        // At most one status helper at a time. If the debounce timer
        // already fired while it was running, catch up once now.
        if (this._stale) {
            if (!this._refreshId)
                await this._refresh();
            return;
        }
        const available = status.available === 'true';
        this._toggle.visible = available;
        if (available)
            this._toggle.update(status);
        this._icon.visible = available;
    }

    destroy() {
        this._cancelRefresh();
        this._monitor.cancel();
        this.quickSettingsItems.forEach(item => item.destroy());
        this._toggle = null;
        super.destroy();
    }
});

export default class TillyOSKeyboardExtension extends Extension {
    enable() {
        this._indicator = new KeyboardIndicator();
        Main.panel.statusArea.quickSettings.addExternalIndicator(this._indicator);
    }

    disable() {
        this._indicator.destroy();
        this._indicator = null;
    }
}
