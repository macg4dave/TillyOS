# Installs TillyOS Settings: the program, its polkit actions, the power
# profile units and udev rule, its menu entry and icon, the first-run
# wizard's autostart entry, and the GNOME Shell extensions.
# Debian packaging calls this with DESTDIR; `sudo make install` installs it
# on a development machine (polkit's password rules apply only to the installed /usr/bin path,
# and GNOME on Wayland finds a new extension only after the next login).

PREFIX ?= /usr
DESTDIR ?=
BINARY ?= ../../target/release/tillyos-settings
ICON = data/org.tillyos.Settings.svg
EXTENSION = tillyos-settings@tillyos.org
POWER_EXTENSION = tillyos-power@tillyos.org
TOUCHPAD_EXTENSION = tillyos-touchpad@tillyos.org
EXTENSIONS = $(DESTDIR)$(PREFIX)/share/gnome-shell/extensions
PLASMOID = org.tillyos.keyboard
PLASMOIDS = $(DESTDIR)$(PREFIX)/share/plasma/plasmoids
AUTOSTART = $(DESTDIR)/etc/xdg/autostart/org.tillyos.FirstRun.desktop
XFCE_POWER = $(DESTDIR)$(PREFIX)/share/tillyos-settings/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-power-manager.xml
XFCE_BLANK = $(DESTDIR)/etc/xdg/autostart/tillyos-xfce-blank.desktop
ENVIRONMENT = $(DESTDIR)$(PREFIX)/lib/environment.d/50-tillyos-autostart.conf
XSESSION = $(DESTDIR)/etc/X11/Xsession.d/55tillyos-autostart
SYSTEMD = $(DESTDIR)$(PREFIX)/lib/systemd/system
UDEV = $(DESTDIR)$(PREFIX)/lib/udev/rules.d
POWER_UNITS = tillyos-power.service tillyos-power-auto.service tillyos-power-resume.service tillyos-power-sync.path tillyos-power-sync.service
SCHEMA_CHECK = ../../build/tillyos-settings-schema-check

.PHONY: install uninstall check

install:
	install -D -m0755 $(BINARY) $(DESTDIR)$(PREFIX)/bin/tillyos-settings
	install -D -m0644 data/org.tillyos.settings.policy $(DESTDIR)$(PREFIX)/share/polkit-1/actions/org.tillyos.settings.policy
	install -D -m0644 -t $(SYSTEMD) $(addprefix data/systemd/,$(POWER_UNITS))
	install -D -m0644 data/systemd/tillyos-critical.conf $(SYSTEMD)/upower.service.d/tillyos-critical.conf
	install -D -m0644 data/90-tillyos-power.rules $(UDEV)/90-tillyos-power.rules
	install -D -m0644 data/org.tillyos.Settings.desktop $(DESTDIR)$(PREFIX)/share/applications/org.tillyos.Settings.desktop
	install -D -m0644 data/org.tillyos.Keyboard.desktop $(DESTDIR)$(PREFIX)/share/tillyos-settings/org.tillyos.Keyboard.desktop
	install -D -m0644 data/org.tillyos.FirstRun.desktop $(AUTOSTART)
	install -D -m0644 data/xfce4-power-manager.xml $(XFCE_POWER)
	install -D -m0644 data/tillyos-xfce-blank.desktop $(XFCE_BLANK)
	install -D -m0644 data/environment.d/50-tillyos-autostart.conf $(ENVIRONMENT)
	install -D -m0644 data/Xsession.d/55tillyos-autostart $(XSESSION)
	install -D -m0644 $(ICON) $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/org.tillyos.Settings.svg
	install -D -m0644 -t $(EXTENSIONS)/$(EXTENSION) gnome-shell/$(EXTENSION)/metadata.json gnome-shell/$(EXTENSION)/extension.js
	install -D -m0644 -t $(EXTENSIONS)/$(POWER_EXTENSION) gnome-shell/$(POWER_EXTENSION)/metadata.json gnome-shell/$(POWER_EXTENSION)/extension.js gnome-shell/$(POWER_EXTENSION)/batteryIcon.js
	install -D -m0644 -t $(EXTENSIONS)/$(TOUCHPAD_EXTENSION) gnome-shell/$(TOUCHPAD_EXTENSION)/metadata.json gnome-shell/$(TOUCHPAD_EXTENSION)/extension.js
	install -D -m0644 plasma/$(PLASMOID)/metadata.json $(PLASMOIDS)/$(PLASMOID)/metadata.json
	install -D -m0644 plasma/$(PLASMOID)/contents/ui/main.qml $(PLASMOIDS)/$(PLASMOID)/contents/ui/main.qml
	install -D -m0644 data/20_tillyos-settings.gschema.override $(DESTDIR)$(PREFIX)/share/glib-2.0/schemas/20_tillyos-settings.gschema.override
	install -D -m0644 data/org.tillyos.power-indicator.gschema.xml $(DESTDIR)$(PREFIX)/share/glib-2.0/schemas/org.tillyos.power-indicator.gschema.xml
	# Debian enables the power units with debhelper; a direct install must.
	if [ -z "$(DESTDIR)" ]; then systemctl daemon-reload && systemctl enable tillyos-power.service tillyos-power-auto.service tillyos-power-resume.service tillyos-power-sync.path; fi
	# Debian compiles schemas from a dpkg trigger; a direct install must do it.
	if [ -z "$(DESTDIR)" ]; then glib-compile-schemas $(PREFIX)/share/glib-2.0/schemas; fi
	# Debian writes the KDE-only autostart copies from a dpkg trigger too.
	if [ -z "$(DESTDIR)" ]; then $(PREFIX)/bin/tillyos-settings autostart update; fi

uninstall:
	rm -f $(XFCE_POWER) $(XFCE_BLANK)
	if [ -z "$(DESTDIR)" ]; then systemctl disable --now tillyos-power.service tillyos-power-auto.service tillyos-power-resume.service tillyos-power-sync.path || true; fi
	rm -f $(DESTDIR)$(PREFIX)/bin/tillyos-settings \
	  $(DESTDIR)$(PREFIX)/share/polkit-1/actions/org.tillyos.settings.policy \
	  $(DESTDIR)$(PREFIX)/share/applications/org.tillyos.Settings.desktop \
	  $(DESTDIR)$(PREFIX)/share/tillyos-settings/org.tillyos.Keyboard.desktop \
	  $(AUTOSTART) $(ENVIRONMENT) $(XSESSION) \
	  $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/org.tillyos.Settings.svg \
	  $(SYSTEMD)/upower.service.d/tillyos-critical.conf \
	  $(addprefix $(SYSTEMD)/,$(POWER_UNITS)) $(UDEV)/90-tillyos-power.rules
	rm -rf $(EXTENSIONS)/$(EXTENSION) $(EXTENSIONS)/$(POWER_EXTENSION) $(EXTENSIONS)/$(TOUCHPAD_EXTENSION)
	rm -rf $(PLASMOIDS)/$(PLASMOID)
	if [ -z "$(DESTDIR)" ]; then rm -rf /var/lib/tillyos/xdg; fi
	rm -f $(DESTDIR)$(PREFIX)/share/glib-2.0/schemas/20_tillyos-settings.gschema.override $(DESTDIR)$(PREFIX)/share/glib-2.0/schemas/org.tillyos.power-indicator.gschema.xml
	if [ -z "$(DESTDIR)" ]; then glib-compile-schemas $(PREFIX)/share/glib-2.0/schemas; fi

check:
	# The daemon starts after the target that pulls in our boot service.
	! grep -Eq '^After=.*power-profiles-daemon[.]service' data/systemd/tillyos-power.service
	xmllint --noout data/xfce4-power-manager.xml data/org.tillyos.settings.policy
	sh -n data/Xsession.d/55tillyos-autostart
	desktop-file-validate data/tillyos-xfce-blank.desktop data/org.tillyos.Settings.desktop data/org.tillyos.FirstRun.desktop data/org.tillyos.Keyboard.desktop
	# At the configured delay even continuous changes must fit the start budget.
	awk -F= '\
		/^StartLimitIntervalSec=/ { interval=$$2+0 } \
		/^StartLimitBurst=/ { burst=$$2 } \
		/^ExecStartPre=\/usr\/bin\/sleep / { split($$2, args, " "); delay=args[2] } \
		END { exit !(interval > 0 && burst * delay > interval) }' data/systemd/tillyos-power-sync.service
	# The override must name an existing key and a valid value; a typo would
	# otherwise be ignored silently on the installed system.
	rm -rf $(SCHEMA_CHECK) && mkdir -p $(SCHEMA_CHECK)
	cp /usr/share/glib-2.0/schemas/*.xml $(SCHEMA_CHECK)/
	# Separate, to replace the installed copy of our own schema.
	cp data/org.tillyos.power-indicator.gschema.xml data/20_tillyos-settings.gschema.override $(SCHEMA_CHECK)/
	glib-compile-schemas --strict --dry-run $(SCHEMA_CHECK)
	gjs -c 'JSON.parse(new TextDecoder().decode(imports.gi.GLib.file_get_contents("gnome-shell/$(EXTENSION)/metadata.json")[1]))'
	gjs -c 'JSON.parse(new TextDecoder().decode(imports.gi.GLib.file_get_contents("gnome-shell/$(POWER_EXTENSION)/metadata.json")[1]))'
	gjs -c 'JSON.parse(new TextDecoder().decode(imports.gi.GLib.file_get_contents("gnome-shell/$(TOUCHPAD_EXTENSION)/metadata.json")[1]))'
	# Outside GNOME Shell its imports cannot resolve; only a syntax error fails.
	! gjs -m gnome-shell/$(EXTENSION)/extension.js 2>&1 | grep SyntaxError
	! gjs -m gnome-shell/$(POWER_EXTENSION)/extension.js 2>&1 | grep SyntaxError
	! gjs -m gnome-shell/$(POWER_EXTENSION)/batteryIcon.js 2>&1 | grep SyntaxError
	! gjs -m gnome-shell/$(TOUCHPAD_EXTENSION)/extension.js 2>&1 | grep SyntaxError
