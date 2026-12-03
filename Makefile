.PHONY: help build check rust-check test packages docker-build docker-test hardware-report candidate-download images image-verify image-decompress installer-download installer-build
.DEFAULT_GOAL := help
PYTHON ?= python3
TILLYOS = cargo run --locked --quiet --release --bin tillyos --

help:
	@printf '%s\n' 'make build           Build the release CLI for the current architecture' 'make check / test    Safe static and regression checks (includes cargo fmt/clippy/test)' 'make docker-build    Build the Debian development container' 'make docker-test     Run the safe checks in the development container' 'make hardware-report Read-only hardware summary (review before sharing)'
	@printf '%s\n' 'make packages      Build the TillyOS .deb files the installer puts on every install' 'make installer-download  Acquire pinned official Debian d-i input' 'make installer-build OUTPUT=build/images/tillyos-installer  Build and validate installer media'
	@printf '%s\n' 'make candidate-download / images' 'make image-verify / image-decompress DIRECTORY=build/images/<candidate>' 'Windows: python tools/images.py --help'

build:
	cargo build --release --workspace --locked

check:
	bash tools/check.sh

rust-check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked

test: check rust-check
	$(MAKE) -s -C branding check-wallpapers
	python3 tests/artifact-reports-test.py
	python3 tests/images-test.py

docker-build:
	docker compose build dev

docker-test:
	docker compose run --rm -T dev make test

hardware-report:
	@$(TILLYOS) hardware report

# Windows: python tools/images.py <action>; these targets use the same manager.
candidate-download:
	$(PYTHON) tools/images.py download

images:
	$(PYTHON) tools/images.py list

image-verify:
	$(PYTHON) tools/images.py validate "$(DIRECTORY)"

image-decompress:
	$(PYTHON) tools/images.py decompress "$(DIRECTORY)"

# The TillyOS .deb files every installation gets, with no opt-out; the
# installer build requires all of them at the debian/changelog version.
# dpkg-buildpackage writes into the parent directory; move them into build/.
PACKAGES_DIR = build/packages
packages:
	dpkg-buildpackage -b -us -uc
	rm -rf $(PACKAGES_DIR) && mkdir -p $(PACKAGES_DIR)
	version=$$(dpkg-parsechangelog -S Version); version=$${version#*:}; \
	mv ../tillyos*_$${version}_*.deb $(PACKAGES_DIR)/ && \
	rm -f ../tillyos_$${version}_*.buildinfo ../tillyos_$${version}_*.changes

# Official Debian Depthcharge installer input; no device writes.
installer-download:
	$(TILLYOS) installer acquire

# Regular files only, in the Debian development container.
# INSTALLER_FLAGS: --diagnostic or --text (see tillyos --help).
installer-build:
	$(TILLYOS) installer build $(INSTALLER_FLAGS) "$(OUTPUT)"
