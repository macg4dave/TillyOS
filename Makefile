.PHONY: help check test docker-build hardware-report candidate-download images image-verify image-decompress installer-download installer-build
.DEFAULT_GOAL := help
PYTHON ?= python3

help:
	@printf '%s\n' 'make check / test    Safe static and regression checks' 'make docker-build    Build unprivileged Debian development container' 'make hardware-report Read-only hardware summary (review before sharing)'
	@printf '%s\n' 'make installer-download  Acquire pinned official Debian d-i input' 'make installer-build OUTPUT=build/images/tillyos-installer  Adapt d-i with Debian container tools'
	@printf '%s\n' 'make candidate-download / images' 'make image-verify / image-decompress DIRECTORY=build/images/<candidate>' 'Windows: python tools/images.py --help'

check:
	bash tools/check.sh

test: check
	bash tests/doctor-smoke.sh
	bash tests/board-check.sh
	python3 tests/artifact-reports-test.py
	python3 tests/images-test.py
	python3 tests/installer-media-test.py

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
	$(PYTHON) tools/images.py installer

# Unprivileged adapter: regular files only, using the Debian tools container.
installer-build:
	/usr/bin/python3 tools/installer-media.py "$(OUTPUT)"
