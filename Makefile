.PHONY: help check test preflight docker-build build validate-image clean hardware-report local-build candidate-download images image-verify image-decompress local-clean installer-download
.DEFAULT_GOAL := help
PYTHON ?= python3

help:
	@printf '%s\n' 'make check / test    Safe static and regression checks' 'make preflight       Native ARM64 disposable VM checks, including virtual disk probe' 'make docker-build    Build unprivileged Debian development container' 'make build           Construct and validate legacy Magneton image in disposable VM' 'make validate-image IMAGE=/absolute/path/image.img' 'make clean           Remove empty transient directories only' 'make hardware-report Read-only hardware summary (review before sharing)'
	@printf '%s\n' 'make local-build     Build through the isolated local ARM64 system VM' 'make candidate-download / images / local-clean' 'make image-verify / image-decompress DIRECTORY=build/images/<candidate>' 'Windows: python tools/images.py --help'
	@printf '%s\n' 'make installer-download  Acquire pinned official Debian d-i input' 'make installer-build OUTPUT=build/images/tillyos-installer  Adapt d-i with Debian container tools'

check:
	bash tools/check.sh

test: check
	bash tests/doctor-smoke.sh
	bash tests/args-check.sh
	bash tests/build-runtime.sh
	bash tests/corsola-policy.sh
	bash tests/board-check.sh
	python3 tests/artifact-reports-test.py
	python3 tests/images-test.py
	python3 tests/installer-media-test.py

preflight:
	bash tools/preflight.sh

docker-build:
	docker compose build dev

build:
	bash tools/build.sh

validate-image:
	bash tools/validate-image.sh "$(IMAGE)"

clean:
	bash tools/clean.sh

hardware-report:
	@bash tools/magneton-doctor.sh

# Windows: python tools/images.py <action>; these targets use the same manager.
local-build:
	$(PYTHON) tools/images.py build

candidate-download:
	$(PYTHON) tools/images.py download

images:
	$(PYTHON) tools/images.py list

image-verify:
	$(PYTHON) tools/images.py validate "$(DIRECTORY)"

image-decompress:
	$(PYTHON) tools/images.py decompress "$(DIRECTORY)"

local-clean:
	$(PYTHON) tools/images.py clean

# Official, unmodified Debian Depthcharge research candidate; no device writes.
installer-download:
	$(PYTHON) tools/images.py installer

# Unprivileged adapter: regular files only, using the Debian tools container.
.PHONY: installer-build
installer-build:
	/usr/bin/python3 tools/installer-media.py "$(OUTPUT)"
