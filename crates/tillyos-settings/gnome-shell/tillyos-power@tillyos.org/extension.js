// TillyOS Battery Time: the battery time remaining in the top bar, with a
// menu to change the TillyOS power mode.
//
// A thin front end, as docs/RUST.md requires for desktop integration: it
// shows the lines printed by one `tillyos-settings power watch` process,
// which does the timing and estimating, and changes the mode with
// `tillyos-settings power choose <mode>`, as TillyOS Settings does.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension, gettext as _} from 'resource:///org/gnome/shell/extensions/extension.js';

const PROGRAM = '/usr/bin/tillyos-settings';
const DESKTOP_ID = 'org.tillyos.Settings.desktop';
const RESTART_DELAY_S = 30;

// GNOME's own power mode icons. A function, because an extension's gettext
// works only once GNOME Shell has loaded the extension.
const getModes = () => ({
    automatic: {name: _('Automatic')},
    normal: {name: _('Normal'), icon: 'power-profile-performance-symbolic'},
    balanced: {name: _('Balanced'), icon: 'power-profile-balanced-symbolic'},
    extreme: {name: _('Extreme'), icon: 'power-profile-power-saver-symbolic'},
});

Gio._promisify(Gio.Subprocess.prototype, 'communicate_utf8_async');

/**
 * The next line as text, or null at the end. Not with Gio._promisify: GNOME
 * Shell has already done that for this method, with the variant that returns
 * bytes, and the first caller's choice applies to everyone.
 */
function readLine(stream, cancellable) {
    return new Promise((resolve, reject) => {
        stream.read_line_async(GLib.PRIORITY_DEFAULT, cancellable, (_stream, result) => {
            try {
                resolve(stream.read_line_finish_utf8(result)[0]);
            } catch (error) {
                reject(error);
            }
        });
    });
}

/** One line of tab-separated `key=value` fields into an object. */
function parseLine(line) {
    return Object.fromEntries(line.split('\t').map(field => {
        const at = field.indexOf('=');
        return [field.slice(0, at), field.slice(at + 1)];
    }));
}

/** The short text for the top bar and the full sentence for the menu. */
function describe({state, percent, time}) {
    const charge = percent === undefined ? '' : `${percent}%`;
    const withCharge = text => charge ? `${text} · ${charge}` : text;
    switch (state) {
    case 'discharging':
        return time
            ? [time, withCharge(_('%s remaining').format(time))]
            : [charge, withCharge(_('Estimating time remaining…'))];
    case 'charging':
        return [charge ? _('Charging %s').format(charge) : _('Charging'),
            withCharge(_('Charging'))];
    case 'full':
        return [_('Full'), _('Fully charged')];
    case 'holding':
        return [charge || _('Plugged in'), withCharge(_('Plugged in, not charging'))];
    default:
        return [charge, withCharge(_('Battery time unavailable'))];
    }
}

const PowerIndicator = GObject.registerClass(
class PowerIndicator extends PanelMenu.Button {
    _init() {
        super._init(0.5, _('TillyOS Battery Time'));
        this._modeInfo = getModes();
        this._busy = false;
        this._restartId = 0;
        this._cancellable = new Gio.Cancellable();

        const box = new St.BoxLayout({style_class: 'panel-status-indicators-box'});
        this._icon = new St.Icon({style_class: 'system-status-icon'});
        this._label = new St.Label({y_align: Clutter.ActorAlign.CENTER});
        box.add_child(this._icon);
        box.add_child(this._label);
        this.add_child(box);

        this._summary = new PopupMenu.PopupMenuItem('', {reactive: false});
        this.menu.addMenuItem(this._summary);

        this._modes = new PopupMenu.PopupMenuSection();
        this._modes.addMenuItem(new PopupMenu.PopupSeparatorMenuItem(_('Power Mode')));
        this._items = {};
        for (const [mode, {name}] of Object.entries(this._modeInfo)) {
            this._items[mode] = this._modes.addAction(name, () => this._choose(mode));
        }
        this.menu.addMenuItem(this._modes);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this.menu.addAction(_('TillyOS Settings'), () =>
            Shell.AppSystem.get_default().lookup_app(DESKTOP_ID)?.activate());

        this.visible = false;
        this._watch();
    }

    /** Show each line from the Rust program until it ends. */
    async _watch() {
        const cancellable = this._cancellable;
        try {
            this._process = Gio.Subprocess.new([PROGRAM, 'power', 'watch'],
                Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE);
            const lines = new Gio.DataInputStream({
                base_stream: this._process.get_stdout_pipe(),
            });
            for (;;) {
                // eslint-disable-next-line no-await-in-loop
                const line = await readLine(lines, cancellable);
                if (line === null)
                    break;
                this._update(parseLine(line));
            }
        } catch (error) {
            if (!cancellable.is_cancelled())
                console.warn(`TillyOS Battery Time: ${error.message}`);
        }
        if (cancellable.is_cancelled())
            return;
        this._process?.force_exit();
        // Never leave an old estimate on screen.
        this.visible = false;
        this._restartId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, RESTART_DELAY_S, () => {
            this._restartId = 0;
            this._watch();
            return GLib.SOURCE_REMOVE;
        });
    }

    _update(status) {
        const {state, mode, profile} = status;
        this.visible = state !== 'none';

        const [short, full] = describe(status);
        this._label.text = short;
        this._label.visible = short !== '';
        this._summary.label.text = full;

        const active = this._modeInfo[profile];
        this._modes.actor.visible = active !== undefined;
        this._icon.icon_name = active?.icon ?? 'battery-symbolic';
        for (const [name, item] of Object.entries(this._items)) {
            item.setOrnament(name === mode
                ? PopupMenu.Ornament.CHECK : PopupMenu.Ornament.NONE);
        }
        // As on the Power page: Automatic also names the mode in use.
        this._items.automatic.label.text = mode === 'automatic' && active
            ? `${this._modeInfo.automatic.name} · ${active.name}` : this._modeInfo.automatic.name;
        this.accessible_name = active ? `${full}, ${active.name}` : full;
    }

    async _choose(mode) {
        if (this._busy)
            return;
        this._setBusy(true);
        try {
            const process = Gio.Subprocess.new([PROGRAM, 'power', 'choose', mode],
                Gio.SubprocessFlags.STDERR_PIPE);
            const [, stderr] = await process.communicate_utf8_async(null, null);
            if (!process.get_successful())
                throw new Error(stderr.trim());
        } catch (error) {
            Main.notifyError(_('Power mode not changed'), error.message);
        }
        // GNOME disables extensions at the lock screen, possibly meanwhile.
        if (!this._cancellable.is_cancelled())
            this._setBusy(false);
    }

    _setBusy(busy) {
        this._busy = busy;
        for (const item of Object.values(this._items))
            item.setSensitive(!busy);
    }

    destroy() {
        this._cancellable.cancel();
        if (this._restartId)
            GLib.source_remove(this._restartId);
        this._restartId = 0;
        this._process?.force_exit();
        this._process = null;
        super.destroy();
    }
});

export default class TillyOSPowerExtension extends Extension {
    enable() {
        this._indicator = new PowerIndicator();
        Main.panel.addToStatusArea(this.uuid, this._indicator);
    }

    disable() {
        this._indicator.destroy();
        this._indicator = null;
    }
}
