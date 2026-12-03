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

ICON_SIZES := 16 24 32 48 64 128 256 512
LOGO_SIZES := 64 128 256
EMBLEM_VARIANTS := emblem-tillyos:lavender emblem-tillyos-symbolic:symbolic emblem-tillyos-white:white

# Square icons are rendered by size, lockups by height (keeping aspect).
ICON_PNGS := $(foreach s,$(ICON_SIZES),$(OUT)/icons/tillyos-$(s).png)
EMBLEM_PNGS := $(foreach s,$(LOGO_SIZES),$(foreach v,lavender symbolic white,$(OUT)/emblems/$(v)-$(s).png))
LOGO_PNGS := $(foreach s,$(LOGO_SIZES),$(OUT)/logos/logo-$(s).png $(OUT)/logos/logo-text-$(s).png $(OUT)/logos/logo-text-version-$(s).png)
PLYMOUTH_PNG := $(OUT)/plymouth/logo.png

.PHONY: all check install-branding install-plymouth clean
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
check:
	rm -rf $(OUT)/schemas
	mkdir -p $(OUT)/schemas
	cp $(SYSTEM_SCHEMAS)/*.xml gnome/20_tillyos-branding.gschema.override $(OUT)/schemas/
	$(GLIB_COMPILE_SCHEMAS) --strict --dry-run $(OUT)/schemas

install-branding: all
	install -D -m0644 $(IMAGES)/wallpapers/tillyos-light.svg $(DESTDIR)$(THEME)/wallpaper/contents/images/1920x1080.svg
	install -D -m0644 $(IMAGES)/wallpapers/tillyos-dark.svg $(DESTDIR)$(THEME)/wallpaper/contents/images_dark/1920x1080.svg
	install -m0644 theme/wallpaper/gnome-background.xml theme/wallpaper/metadata.json $(DESTDIR)$(THEME)/wallpaper/
	install -D -m0644 theme/lockscreen/gnome-background.xml $(DESTDIR)$(THEME)/lockscreen/gnome-background.xml
	install -d $(DESTDIR)$(THEME)/login
	ln -sf ../wallpaper/contents/images_dark/1920x1080.svg $(DESTDIR)$(THEME)/login/background.svg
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

install-plymouth: $(PLYMOUTH_PNG)
	install -D -m0644 plymouth/tillyos.plymouth $(DESTDIR)$(PLYMOUTH)/tillyos.plymouth
	install -m0644 plymouth/tillyos.script $(PLYMOUTH_PNG) $(DESTDIR)$(PLYMOUTH)/

clean:
	rm -rf $(OUT)
