# Installs TillyOS Settings: the program, its polkit action, its menu entry
# and icon. Debian packaging calls this with DESTDIR; `sudo make install`
# installs it on a development machine (polkit's password rules apply only
# to the installed /usr/bin path).

PREFIX ?= /usr
DESTDIR ?=
BINARY ?= ../../target/release/tillyos-settings
ICON = ../../images/logos/tillyos-dark.svg

.PHONY: install uninstall check

install:
	install -D -m0755 $(BINARY) $(DESTDIR)$(PREFIX)/bin/tillyos-settings
	install -D -m0644 data/org.tillyos.settings.policy $(DESTDIR)$(PREFIX)/share/polkit-1/actions/org.tillyos.settings.policy
	install -D -m0644 data/org.tillyos.Settings.desktop $(DESTDIR)$(PREFIX)/share/applications/org.tillyos.Settings.desktop
	install -D -m0644 $(ICON) $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/org.tillyos.Settings.svg

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/tillyos-settings \
	  $(DESTDIR)$(PREFIX)/share/polkit-1/actions/org.tillyos.settings.policy \
	  $(DESTDIR)$(PREFIX)/share/applications/org.tillyos.Settings.desktop \
	  $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/org.tillyos.Settings.svg

check:
	xmllint --noout data/org.tillyos.settings.policy
	desktop-file-validate data/org.tillyos.Settings.desktop
