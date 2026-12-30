// TillyOS Touchpad: swipe up with three fingers to show the overview.
//
// GNOME Shell reverses its three-finger swipes when natural scrolling is
// off, TillyOS's default, so swiping down opens the overview and up does
// nothing. This makes the overview's swipe always act as it does with
// natural scrolling. Scrolling and the sideways workspace swipe do not change.

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

export default class TillyOSTouchpadExtension extends Extension {
    enable() {
        // Private to GNOME Shell (ui/overview.js, ui/swipeTracker.js): check
        // these when adding a shell-version.
        const gesture = Main.overview._swipeTracker?._touchpadGesture;
        const settings = gesture?._touchpadSettings;
        if (!settings) {
            console.warn('TillyOS Touchpad: the overview swipe was not found');
            return;
        }
        this._gesture = gesture;
        this._settings = settings;
        // The gesture reads only this setting, on every movement.
        gesture._touchpadSettings = {
            get_boolean: key => key === 'natural-scroll' || settings.get_boolean(key),
        };
    }

    disable() {
        if (this._gesture)
            this._gesture._touchpadSettings = this._settings;
        this._gesture = null;
        this._settings = null;
    }
}
