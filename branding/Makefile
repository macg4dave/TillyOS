# Build and install the TillyOS branding packages' files.
# The SVG masters stay in ../images; PNG exports are generated here and never
# committed. Called by debian/rules; usable on its own with DESTDIR.
RSVG_CONVERT ?= rsvg-convert
GLIB_COMPILE_SCHEMAS ?= glib-compile-schemas
SYSTEM_SCHEMAS ?= /usr/share/glib-2.0/schemas
IMAGES := ../images
OUT ?= ../build/branding
DESTDIR ?=

THEME := /usr/share/desktop-base/tillyos-theme
VENDOR := /usr/share/tillyos/vendor-logos
EMBLEMS := /usr/share/tillyos/emblems
HICOLOR := /usr/share/icons/hicolor
PLYMOUTH := /usr/share/plymouth/themes/tillyos
BACKGROUNDS := /usr/share/backgrounds/tillyos
PLASMA_UPDATES := /usr/share/plasma/shells/org.kde.plasma.desktop/contents/updates

# The default light and dark wallpapers, installed by tillyos-branding as the
# desktop-base theme pack. Every other wallpaper is listed in wallpapers.list.
DEFAULT_LIGHT := ../themes/light/background/tillyos-iris.svg
DEFAULT_DARK := ../themes/dark/background/tillyos-amethyst.svg

ICON_SIZES := 16 24 32 48 64 128 256 512
LOGO_SIZES := 64 128 256
EMBLEM_VARIANTS := emblem-tillyos:lavender emblem-tillyos-symbolic:symbolic emblem-tillyos-white:white

# Square icons are rendered by size, lockups by height (keeping aspect).
ICON_PNGS := $(foreach s,$(ICON_SIZES),$(OUT)/icons/tillyos-$(s).png)
EMBLEM_PNGS := $(foreach s,$(LOGO_SIZES),$(foreach v,lavender symbolic white,$(OUT)/emblems/$(v)-$(s).png))
LOGO_PNGS := $(foreach s,$(LOGO_SIZES),$(OUT)/logos/logo-$(s).png $(OUT)/logos/logo-text-$(s).png $(OUT)/logos/logo-text-version-$(s).png)
PLYMOUTH_PNG := $(OUT)/plymouth/logo.png

.PHONY: all check check-wallpapers install-branding install-wallpapers install-plymouth clean
all: $(ICON_PNGS) $(EMBLEM_PNGS) $(LOGO_PNGS) $(PLYMOUTH_PNG)

$(OUT)/icons/tillyos-%.png: $(IMAGES)/icons/tillyos-lavender.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w $* -h $* $< -o $@

$(OUT)/emblems/lavender-%.png: $(IMAGES)/icons/tillyos-lavender.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w $* -h $* $< -o $@
$(OUT)/emblems/symbolic-%.png: $(IMAGES)/icons/tillyos-symbolic.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w $* -h $* $< -o $@
$(OUT)/emblems/white-%.png: $(IMAGES)/icons/tillyos-white.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w $* -h $* $< -o $@

# desktop-base's vendor-logos names: logo (mark), logo-text (lockup for light
# backgrounds) and logo-text-version (lockup for dark backgrounds; GDM's
# default greeter shows logo-text-version-64.png on its dark background).
$(OUT)/logos/logo-%.png: $(IMAGES)/icons/tillyos-lavender.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w $* -h $* $< -o $@
$(OUT)/logos/logo-text-%.png: $(IMAGES)/logos/tillyos-light.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -h $* $< -o $@
$(OUT)/logos/logo-text-version-%.png: $(IMAGES)/logos/tillyos-dark.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -h $* $< -o $@

$(PLYMOUTH_PNG): $(IMAGES)/logos/tillyos-dark.svg
	@mkdir -p $(@D)
	$(RSVG_CONVERT) -w 600 $< -o $@

# The override must name existing keys and valid values; a typo would
# otherwise be ignored silently on the installed system.
check: check-wallpapers
	rm -rf $(OUT)/schemas
	mkdir -p $(OUT)/schemas
	cp $(SYSTEM_SCHEMAS)/*.xml gnome/20_tillyos-branding.gschema.override $(OUT)/schemas/
	$(GLIB_COMPILE_SCHEMAS) --strict --dry-run $(OUT)/schemas

install-branding: all
	install -D -m0644 $(DEFAULT_LIGHT) $(DESTDIR)$(THEME)/wallpaper/contents/images/1920x1080.svg
	install -D -m0644 $(DEFAULT_DARK) $(DESTDIR)$(THEME)/wallpaper/contents/images_dark/1920x1080.svg
	# Xfce's chooser browses the directory containing the selected background.
	install -d $(DESTDIR)$(BACKGROUNDS)
	ln -sfn ../../desktop-base/tillyos-theme/wallpaper/contents/images/1920x1080.svg $(DESTDIR)$(BACKGROUNDS)/tillyos-iris.svg
	ln -sfn ../../desktop-base/tillyos-theme/wallpaper/contents/images_dark/1920x1080.svg $(DESTDIR)$(BACKGROUNDS)/tillyos-amethyst.svg
	install -m0644 theme/wallpaper/gnome-background.xml theme/wallpaper/metadata.json $(DESTDIR)$(THEME)/wallpaper/
	install -d $(DESTDIR)/usr/share/wallpapers
	ln -sfn ../desktop-base/tillyos-theme/wallpaper $(DESTDIR)/usr/share/wallpapers/TillyOS
	install -D -m0644 theme/lockscreen/gnome-background.xml $(DESTDIR)$(THEME)/lockscreen/gnome-background.xml
	install -d $(DESTDIR)$(THEME)/login
	ln -sf ../wallpaper/contents/images_dark/1920x1080.svg $(DESTDIR)$(THEME)/login/background.svg
	# SDDM's Debian Breeze theme reads background-nologo.svg; with only
	# background.svg it showed no TillyOS wallpaper.
	ln -sf ../wallpaper/contents/images_dark/1920x1080.svg $(DESTDIR)$(THEME)/login/background-nologo.svg
	install -D -m0644 sddm/theme.conf.user $(DESTDIR)/usr/share/sddm/themes/debian-breeze/theme.conf.user
	# KDE Plasma: every all-SVG wallpaper pair as a wallpaper package, and a
	# random one of them (or the default pair) on desktops still showing
	# Plasma's default. Other wallpapers are packaged by install-wallpapers.
	@set -eu; \
	ids=$$(grep -v '^#' wallpapers.list | grep -v '^$$' | while IFS='|' read -r name light dark; do \
	    case "$$light|$$dark" in *.svg\|*.svg|-\|*.svg|*.svg\|-) ;; *) continue ;; esac; \
	    printf ', "%s"' "$$(sh kde-wallpaper.sh "$(DESTDIR)" "$$name" "$$light" "$$dark")"; \
	done); \
	case "$$ids" in *'""'*) echo 'kde-wallpaper.sh failed' >&2; exit 1 ;; esac; \
	install -d $(DESTDIR)$(PLASMA_UPDATES); \
	sed "s|@WALLPAPERS@|\"TillyOS\"$$ids|" kde/tillyos-default-wallpaper.js \
	    >$(DESTDIR)$(PLASMA_UPDATES)/tillyos-default-wallpaper.js; \
	chmod 0644 $(DESTDIR)$(PLASMA_UPDATES)/tillyos-default-wallpaper.js
	# Keep desktop-base's GRUB artwork usable when this theme is selected.
	ln -sfn ../ceratopsian-theme/grub $(DESTDIR)$(THEME)/grub
	install -D -m0644 $(IMAGES)/icons/tillyos-lavender.svg $(DESTDIR)$(VENDOR)/logo.svg
	install -m0644 $(IMAGES)/logos/tillyos-light.svg $(DESTDIR)$(VENDOR)/logo-text.svg
	install -m0644 $(IMAGES)/logos/tillyos-dark.svg $(DESTDIR)$(VENDOR)/logo-text-version.svg
	install -m0644 $(LOGO_PNGS) $(DESTDIR)$(VENDOR)/
	for s in $(LOGO_SIZES); do \
	    for pair in $(EMBLEM_VARIANTS); do \
	        install -D -m0644 $(OUT)/emblems/$${pair#*:}-$$s.png $(DESTDIR)$(EMBLEMS)/$${s}x$$s/$${pair%%:*}.png || exit 1; \
	    done; \
	done
	for pair in $(EMBLEM_VARIANTS); do \
	    install -D -m0644 $(IMAGES)/icons/tillyos-$${pair#*:}.svg $(DESTDIR)$(EMBLEMS)/scalable/$${pair%%:*}.svg || exit 1; \
	done
	for s in $(ICON_SIZES); do \
	    install -D -m0644 $(OUT)/icons/tillyos-$$s.png $(DESTDIR)$(HICOLOR)/$${s}x$$s/apps/tillyos.png || exit 1; \
	done
	install -D -m0644 $(IMAGES)/icons/tillyos-lavender.svg $(DESTDIR)$(HICOLOR)/scalable/apps/tillyos.svg
	install -D -m0644 $(IMAGES)/icons/tillyos-symbolic.svg $(DESTDIR)$(HICOLOR)/symbolic/apps/tillyos-symbolic.svg
	install -D -m0644 gnome/tillyos.xml $(DESTDIR)/usr/share/gnome-background-properties/tillyos.xml
	install -D -m0644 gnome/20_tillyos-branding.gschema.override $(DESTDIR)/usr/share/glib-2.0/schemas/20_tillyos-branding.gschema.override

# Every wallpaper in the repository is either the default pair or listed in
# wallpapers.list, every listed file exists, and installed names are unique.
check-wallpapers:
	@set -eu; \
	listed=$$(grep -v '^#' wallpapers.list | grep -v '^$$' | cut -d'|' -f2,3 | tr '|' '\n' | grep -vx -- - | tr '\n' ' '); \
	for file in $$listed; do test -f "../$$file" || { echo "wallpapers.list: missing $$file" >&2; exit 1; }; done; \
	dups=$$(for file in $$listed; do basename "$$file"; done | sort | uniq -d); \
	test -z "$$dups" || { echo "wallpapers.list: duplicate file names: $$dups" >&2; exit 1; }; \
	if grep -v '^#' wallpapers.list | cut -d'|' -f1 | grep -q '[&<>"]'; then \
	    echo 'wallpapers.list: names must not contain & < > or "' >&2; exit 1; fi; \
	for file in ../themes/*/background/* ../images/wallpapers/*; do \
	    case " $$listed $(DEFAULT_LIGHT:../%=%) $(DEFAULT_DARK:../%=%) " in \
	    *" $${file#../} "*) ;; \
	    *) echo "$${file#../} is not in wallpapers.list" >&2; exit 1;; \
	    esac; \
	done; \
	echo "wallpapers.list covers $$(echo $$listed | wc -w) files plus the default pair."

# Files and a GNOME background list of light and dark pairs, generated from
# wallpapers.list, and KDE Plasma wallpaper packages of the wallpapers that
# are not all-SVG (tillyos-branding packages those).
install-wallpapers: check-wallpapers
	@set -eu; \
	install -d $(DESTDIR)$(BACKGROUNDS) $(DESTDIR)/usr/share/gnome-background-properties; \
	xml=$(DESTDIR)/usr/share/gnome-background-properties/tillyos-wallpapers.xml; \
	{ echo '<?xml version="1.0" encoding="UTF-8"?>'; \
	  echo '<!DOCTYPE wallpapers SYSTEM "gnome-wp-list.dtd">'; \
	  echo '<wallpapers>'; } >"$$xml"; \
	grep -v '^#' wallpapers.list | grep -v '^$$' | while IFS='|' read -r name light dark; do \
	    case "$$light|$$dark" in \
	        *.svg\|*.svg|-\|*.svg|*.svg\|-) ;; \
	        *) sh kde-wallpaper.sh "$(DESTDIR)" "$$name" "$$light" "$$dark" >/dev/null ;; \
	    esac; \
	    [ "$$light" != - ] || light=$$dark; \
	    [ "$$dark" != - ] || dark=$$light; \
	    install -m0644 "../$$light" $(DESTDIR)$(BACKGROUNDS)/; \
	    [ "$$dark" = "$$light" ] || install -m0644 "../$$dark" $(DESTDIR)$(BACKGROUNDS)/; \
	    { echo '  <wallpaper deleted="false">'; \
	      echo "    <name>$$name</name>"; \
	      echo "    <filename>$(BACKGROUNDS)/$$(basename "$$light")</filename>"; \
	      echo "    <filename-dark>$(BACKGROUNDS)/$$(basename "$$dark")</filename-dark>"; \
	      echo '    <options>zoom</options>'; \
	      echo '    <shade_type>solid</shade_type>'; \
	      echo '    <pcolor>#F7F3FA</pcolor>'; \
	      echo '    <scolor>#211A29</scolor>'; \
	      echo '  </wallpaper>'; } >>"$$xml"; \
	done; \
	echo '</wallpapers>' >>"$$xml"

install-plymouth: $(PLYMOUTH_PNG)
	install -D -m0644 plymouth/tillyos.plymouth $(DESTDIR)$(PLYMOUTH)/tillyos.plymouth
	install -m0644 plymouth/tillyos.script $(PLYMOUTH_PNG) $(DESTDIR)$(PLYMOUTH)/

clean:
	rm -rf $(OUT)
