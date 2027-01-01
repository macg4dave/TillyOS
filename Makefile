.PHONY: help build check rust-check test packages apps-packages shellmate-package games-package docker-build docker-test hardware-report candidate-download images image-verify image-decompress installer-download installer-build test-image release
.DEFAULT_GOAL := help
TILLYOS = cargo run --locked --release --bin tillyos --

help:
	@printf '%s\n' 'make build           Build the release CLI and Settings app' 'make check           Check required files, shell syntax and documentation links' 'make test            Run static checks and the regression suites' 'make docker-build    Build the Debian development container' 'make docker-test     Run the safe checks in the development container' 'make hardware-report Read-only hardware summary (review before sharing)'
	@printf '%s\n' 'make packages      Build the TillyOS .deb files the installer puts on every install' 'make apps-packages Build the optional application collection packages' 'make shellmate-package Build shellmate from the latest ShellMate release' 'make games-package Download the latest TillyOS Game Pack release' 'make installer-download  Acquire pinned official Debian d-i input' 'make installer-build OUTPUT=build/images/tillyos-installer  Build and validate installer media'
	@printf '%s\n' 'make candidate-download / images' 'make image-verify / image-decompress DIRECTORY=build/images/<candidate>' 'Windows: cargo run --locked --bin tillyos -- image --help'
	@printf '%s\n' 'make test-image    Incremental test image from this checkout (build/images/tillyos-test)'
	@printf '%s\n' 'make release VERSION=X.Y.Z  Local fallback; releases normally use the GitHub Release workflow (docs/RELEASING.md)'

build:
	cargo build --release --workspace --locked

check:
	cargo run --locked --bin tillyos -- repo check

rust-check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked

test: check
	$(MAKE) -s -C branding check-wallpapers
	sh tests/magneton-keyboard-test.sh
	sh tests/installer-panel.sh
	$(MAKE) rust-check

docker-build:
	docker compose build dev

docker-test:
	docker compose run --rm -T dev make test

hardware-report:
	@$(TILLYOS) hardware report

candidate-download:
	$(TILLYOS) image download

images:
	$(TILLYOS) image list

image-verify:
	$(TILLYOS) image validate "$(DIRECTORY)"

image-decompress:
	$(TILLYOS) image decompress "$(DIRECTORY)"

# The TillyOS .deb files every installation gets, with no opt-out; the
# installer build requires all of them at the debian/changelog version.
# dpkg-buildpackage writes into the parent directory; move them into build/.
PACKAGES_DIR = build/packages
# PACKAGE_ARCH=arm64 cross-builds the arch-specific packages (cross-packages
# service in compose.yaml); left empty, they are built for this machine.
PACKAGE_ARCH ?=
packages:
	dpkg-buildpackage $(if $(PACKAGE_ARCH),--host-arch=$(PACKAGE_ARCH)) -b -us -uc
	rm -rf $(PACKAGES_DIR) && mkdir -p $(PACKAGES_DIR)
	version=$$(dpkg-parsechangelog -S Version); version=$${version#*:}; \
	mv ../tillyos*_$${version}_*.deb $(PACKAGES_DIR)/ && \
	rm -f ../tillyos_$${version}_*.buildinfo ../tillyos_$${version}_*.changes

# Optional application collections (apps/debian): a separate source package,
# never part of the installer's package set. See docs/APPS.md.
APPS_PACKAGES_DIR = build/apps-packages
apps-packages:
	set -e; arch="$(PACKAGE_ARCH)"; arch=$${arch:-$$(dpkg --print-architecture)}; \
	target=$$(dpkg-architecture -a "$$arch" -qDEB_HOST_GNU_CPU)-unknown-$$(dpkg-architecture -a "$$arch" -qDEB_HOST_GNU_SYSTEM); \
	if [ "$$arch" != "$$(dpkg --print-architecture)" ]; then \
	    linker=$$(printf '%s' "$$target" | tr '[:lower:]-' '[:upper:]_'); \
	    export "CARGO_TARGET_$${linker}_LINKER=$$(dpkg-architecture -a "$$arch" -qDEB_HOST_GNU_TYPE)-gcc"; \
	fi; \
	cargo build --locked --release --bin tillyos-apps --bin tillyos-software --target-dir build/target-apps --target "$$target"; \
	bin="$(CURDIR)/build/target-apps/$$target/release"; \
	cd apps && TILLYOS_APPS_BINARY="$$bin/tillyos-apps" TILLYOS_SOFTWARE_BINARY="$$bin/tillyos-software" dpkg-buildpackage --host-arch="$$arch" -b -us -uc
	rm -rf $(APPS_PACKAGES_DIR) && mkdir -p $(APPS_PACKAGES_DIR)
	version=$$(dpkg-parsechangelog -l apps/debian/changelog -S Version); \
	mv tillyos-apps*_$${version}_*.deb tillyos-repo-*_$${version}_all.deb $(APPS_PACKAGES_DIR)/ && \
	rm -f tillyos-apps_$${version}_*.buildinfo tillyos-apps_$${version}_*.changes

# ShellMate (shellmate/): the latest stable upstream release, packaged with
# shellmate/debian. SHELLMATE_TAG=vX.Y.Z picks a release. See docs/SHELLMATE.md.
SHELLMATE_PACKAGE_DIR = build/shellmate-package
shellmate-package:
	rm -rf $(SHELLMATE_PACKAGE_DIR)
	$(TILLYOS) package shellmate build $(SHELLMATE_PACKAGE_DIR)

# TillyOS Game Pack: the latest stable release, as its own workflow built it.
GAMES_PACKAGE_DIR = build/games-package
games-package:
	rm -rf $(GAMES_PACKAGE_DIR)
	$(TILLYOS) package games download $(GAMES_PACKAGE_DIR)

# Official Debian Depthcharge installer input; no device writes.
installer-download:
	$(TILLYOS) installer acquire

# Regular files only, in the Debian development container.
# Local test builds include log capture. Release builds set DEBUGVOL=.
DEBUGVOL ?= --debugvol
# INSTALLER_FLAGS: --diagnostic or --text (see tillyos --help).
installer-build:
	$(TILLYOS) installer build $(INSTALLER_FLAGS) $(filter-out $(INSTALLER_FLAGS),$(DEBUGVOL)) "$(OUTPUT)"

# Incremental test image from the working tree, on the host (Docker). Not
# for releases: those build from a clean clone (make release).
test-image:
	$(TILLYOS) dev test-image

# Runs on the host (Docker and gh), not in the development container.
release:
	$(TILLYOS) release "$(VERSION)" $(if $(DRY_RUN),--dry-run)
