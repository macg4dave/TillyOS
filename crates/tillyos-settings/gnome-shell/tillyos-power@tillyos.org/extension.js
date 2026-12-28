// TillyOS Battery Indicator: the charge and time remaining in the top bar, with
// a menu to change the TillyOS power mode. Replaces GNOME's battery icon.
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

import {aspectRatio, drawBattery} from './batteryIcon.js';

const PROGRAM = '/usr/bin/tillyos-settings';
const DESKTOP_ID = 'org.tillyos.Settings.desktop';
const RESTART_DELAY_S = 30;

// Whether the user has been told about the slow charger now plugged in. Kept
// here because GNOME Shell disables the extension while the screen is locked,
// and unlocking must not tell them again.
let slowChargerNotified = false;

// A function, because an extension's gettext works only once GNOME Shell has
// loaded the extension.
const getModes = () => ({
    automatic: _('Automatic'),
    normal: _('Normal'),
    balanced: _('Balanced'),
    extreme: _('Extreme'),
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

/**
 * The time for the top bar, empty if there is none, and the full sentence for
 * the menu.
 */
function describe({state, percent, time, limit}) {
    const charge = percent === undefined ? '' : `${percent}%`;
    const withCharge = text => charge ? `${text} · ${charge}` : text;
    switch (state) {
    case 'discharging':
        return time
            ? [time, withCharge(_('%s remaining').format(time))]
            : ['', withCharge(_('Estimating time remaining…'))];
    case 'draining': {
        const text = _('Plugged in, but still draining');
        return time
            ? [time, withCharge(`${text} · ${_('%s remaining').format(time)}`)]
            : ['', withCharge(text)];
    }
    case 'charging':
        if (time) {
            return [time, withCharge(limit
                ? _('%s until %s').format(time, `${limit}%`)
                : _('%s until full').format(time))];
        }
        return ['', withCharge(_('Charging'))];
    case 'full':
        return ['', withCharge(_('Fully charged'))];
    case 'holding':
        return ['', withCharge(_('Plugged in, not charging'))];
    default:
        return ['', withCharge(_('Battery time unavailable'))];
    }
}

const ARROWS = {charging: 'up', discharging: 'down', draining: 'down'};
// As tall as GNOME's own panel icons, in em so that it follows the text size.
const ICON_HEIGHT = 1.091;

const BatteryIcon = GObject.registerClass(
class BatteryIcon extends St.DrawingArea {
    _init() {
        super._init({y_align: Clutter.ActorAlign.CENTER});
        this.update({});
    }

    /** Draws again only if something it shows has changed. */
    update({state, percent}) {
        const charge = percent === undefined ? null : Number(percent);
        const arrow = ARROWS[state] ?? null;
        if (charge === this._percent && arrow === this._arrow)
            return;
        this._percent = charge;
        this._arrow = arrow;
        const width = ICON_HEIGHT * aspectRatio(arrow !== null);
        this.style = `width: ${width.toFixed(3)}em; height: ${ICON_HEIGHT}em;`;
        this.queue_repaint();
    }

    vfunc_repaint() {
        const cr = this.get_context();
        const [, height] = this.get_surface_size();
        const node = this.get_theme_node();
        const {red, green, blue, alpha} = node.get_foreground_color();
        drawBattery(cr, height, {percent: this._percent, arrow: this._arrow},
            [red, green, blue, alpha].map(value => value / 255), node.get_font());
        cr.$dispose();
    }
});

const PowerIndicator = GObject.registerClass(
class PowerIndicator extends PanelMenu.Button {
    _init(settings) {
        super._init(0.5, _('TillyOS Battery Indicator'));
        this._settings = settings;
        this._status = null;
        this._modeNames = getModes();
        this._busy = false;
        this._restartId = 0;
        this._cancellable = new Gio.Cancellable();

        this._label = new St.Label({y_align: Clutter.ActorAlign.CENTER});
        this._icon = new BatteryIcon();
        this._warning = new St.Icon({
            icon_name: 'dialog-warning-symbolic',
            style_class: 'system-status-icon',
            // Without the space GNOME puts around its panel icons.
            style: 'margin: 0; padding: 0;',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        const box = new St.BoxLayout({style: 'spacing: 0.4em;'});
        // Before the battery, whose drawing starts with the arrow.
        box.add_child(this._warning);
        box.add_child(this._icon);
        box.add_child(this._label);
        this.add_child(box);

        this._summary = new PopupMenu.PopupMenuItem('', {reactive: false});
        this.menu.addMenuItem(this._summary);

        this._modes = new PopupMenu.PopupMenuSection();
        this._modes.addMenuItem(new PopupMenu.PopupSeparatorMenuItem(_('Power Mode')));
        this._items = {};
        for (const [mode, name] of Object.entries(this._modeNames)) {
            this._items[mode] = this._modes.addAction(name, () => this._choose(mode));
        }
        this.menu.addMenuItem(this._modes);

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        this.menu.addAction(_('TillyOS Settings'), () =>
            Shell.AppSystem.get_default().lookup_app(DESKTOP_ID)?.activate());

        this._slowCharger = new PopupMenu.PopupImageMenuItem('',
            'dialog-warning-symbolic', {activate: false, hover: false, can_focus: false});
        // Clicking it does nothing, but it must not be dimmed like the summary.
        this._slowCharger.remove_style_class_name('popup-inactive-menu-item');
        this._slowCharger.visible = false;
        this.menu.addMenuItem(this._slowCharger);

        this.visible = false;
        this._settings.connectObject('changed', () => this._layout(), this);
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
                console.warn(`TillyOS Battery Indicator: ${error.message}`);
        }
        if (cancellable.is_cancelled())
            return;
        this._process?.force_exit();
        // Never leave an old estimate on screen.
        this._status = null;
        this._layout();
        this._restartId = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, RESTART_DELAY_S, () => {
            this._restartId = 0;
            this._watch();
            return GLib.SOURCE_REMOVE;
        });
    }

    _update(status) {
        const {mode, profile} = status;
        this._status = status;
        this._layout();

        const [, full] = describe(status);
        this._summary.label.text = full;

        const active = this._modeNames[profile];
        this._modes.actor.visible = active !== undefined;
        for (const [name, item] of Object.entries(this._items)) {
            item.setOrnament(name === mode
                ? PopupMenu.Ornament.CHECK : PopupMenu.Ornament.NONE);
        }
        // As on the Power page: Automatic also names the mode in use.
        this._items.automatic.label.text = mode === 'automatic' && active
            ? `${this._modeNames.automatic} · ${active}` : this._modeNames.automatic;
        const slow = this._updateSlowCharger(status);
        this.accessible_name = [full, active, slow].filter(Boolean).join(', ');
    }

    /** Warn about a slow charger. Returns the warning, or null. */
    _updateSlowCharger({state, slow_charger: watts}) {
        const slow = watts !== undefined;
        this._warning.visible = slow;
        this._slowCharger.visible = slow;
        if (!slow) {
            // Only unplugging allows another notification. The warning also
            // goes away for a moment when the helper restarts.
            if (state === 'discharging')
                slowChargerNotified = false;
            return null;
        }
        const text = _('Slow charger (%s W). Try another cable or charger.').format(watts);
        this._slowCharger.label.text = text;
        if (!slowChargerNotified) {
            slowChargerNotified = true;
            Main.notify(_('Slow charger'),
                _('Only %s W. Try another cable or charger.').format(watts));
        }
        return text;
    }

    /**
     * Show the parts the user wants. A hidden part takes no space, and neither
     * does the gap beside it.
     */
    _layout() {
        const status = this._status;
        const showIcon = this._settings.get_boolean('show-icon');
        const showTime = this._settings.get_boolean('show-time');
        // With nothing to show there must be no empty button.
        if (!status || status.state === 'none' || (!showIcon && !showTime)) {
            this.visible = false;
            return;
        }

        this._icon.update(status);
        this._icon.visible = showIcon;

        const [time] = describe(status);
        // Without the icon, the charge stands in while there is no time.
        const charge = status.percent === undefined ? _('Battery') : `${status.percent}%`;
        this._label.text = time || (showIcon ? '' : charge);
        this._label.visible = showTime && this._label.text !== '';
        this.visible = true;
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

    // Not destroy(): at logout GNOME Shell destroys the panel without calling
    // it, and the next line from the program would update destroyed widgets.
    _onDestroy() {
        this._cancellable.cancel();
        if (this._restartId)
            GLib.source_remove(this._restartId);
        this._restartId = 0;
        this._process?.force_exit();
        this._process = null;
        super._onDestroy();
    }
});

/**
 * Keeps one part of GNOME's quick settings hidden. `find` returns it, or
 * undefined while GNOME Shell is still loading its indicators. `sync` has
 * GNOME decide again whether to show it.
 */
class HiddenPart {
    constructor(find, sync) {
        this._settings = Main.panel.statusArea.quickSettings;
        this._find = find;
        this._sync = sync;
        if (this._hide())
            return;
        this._indicators = this._settings?._indicators;
        this._addedId = this._indicators?.connect('child-added', () => {
            if (this._hide())
                this._stopWaiting();
        });
    }

    _hide() {
        this._actor = this._settings ? this._find(this._settings) : null;
        if (!this._actor)
            return false;
        // GNOME shows it again whenever what it displays changes.
        this._visibleId = this._actor.connect('notify::visible', actor => {
            if (actor.visible)
                actor.hide();
        });
        this._actor.hide();
        return true;
    }

    _stopWaiting() {
        if (this._addedId)
            this._indicators.disconnect(this._addedId);
        this._addedId = 0;
    }

    restore() {
        this._stopWaiting();
        if (!this._actor)
            return;
        this._actor.disconnect(this._visibleId);
        this._sync(this._actor);
        this._actor = null;
    }
}

// GNOME's battery icon and percentage in the top bar.
const hideBattery = () => new HiddenPart(
    settings => settings._system,
    indicator => indicator._syncIndicatorsVisible());

// TillyOS keeps power-profiles-daemon at Balanced, so GNOME's Power Mode tile
// would only ever show that.
const hidePowerMode = () => new HiddenPart(
    settings => settings._powerProfiles?.quickSettingsItems[0],
    tile => tile._sync());

export default class TillyOSPowerExtension extends Extension {
    enable() {
        this._indicator = new PowerIndicator(this.getSettings());
        // GNOME's battery is hidden only while this one shows, so there is
        // always one: the helper may fail or not have reported yet.
        this._indicator.connect('notify::visible', () => this._syncBattery());
        Main.panel.addToStatusArea(this.uuid, this._indicator);
        this._powerMode = hidePowerMode();
        this._syncBattery();
    }

    _syncBattery() {
        if (this._indicator.visible) {
            this._battery ??= hideBattery();
        } else {
            this._battery?.restore();
            this._battery = null;
        }
    }

    disable() {
        this._powerMode.restore();
        this._powerMode = null;
        this._battery?.restore();
        this._battery = null;
        this._indicator.destroy();
        this._indicator = null;
    }
}
