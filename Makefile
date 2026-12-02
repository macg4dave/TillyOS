.PHONY: help check rust-check test docker-build hardware-report candidate-download images image-verify image-decompress installer-download installer-build
.DEFAULT_GOAL := help
PYTHON ?= python3
TILLYOS = cargo run --quiet --release --bin tillyos --

help:
	@printf '%s\n' 'make check / test    Safe static and regression checks (includes cargo fmt/clippy/test)' 'make docker-build    Build unprivileged Debian development container' 'make hardware-report Read-only hardware summary (review before sharing)'
	@printf '%s\n' 'make installer-download  Acquire pinned official Debian d-i input' 'make installer-build OUTPUT=build/images/tillyos-installer  Build and validate installer media'
	@printf '%s\n' 'make candidate-download / images' 'make image-verify / image-decompress DIRECTORY=build/images/<candidate>' 'Windows: python tools/images.py --help'

check:
	bash tools/check.sh

rust-check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked

test: check rust-check
	bash tests/doctor-smoke.sh
	bash tests/board-check.sh
	python3 tests/artifact-reports-test.py
	python3 tests/images-test.py

docker-build:
	docker compose build dev

hardware-report:
	@bash tools/magneton-doctor.sh

# Windows: python tools/images.py <action>; these targets use the same manager.
candidate-download:
	$(PYTHON) tools/images.py download

images:
	$(PYTHON) tools/images.py list

image-verify:
	$(PYTHON) tools/images.py validate "$(DIRECTORY)"

image-decompress:
	$(PYTHON) tools/images.py decompress "$(DIRECTORY)"

# Official Debian Depthcharge installer input; no device writes.
installer-download:
	$(TILLYOS) installer acquire

# Regular files only, in the Debian development container.
installer-build:
	$(TILLYOS) installer build "$(OUTPUT)"
