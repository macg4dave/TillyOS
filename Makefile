.PHONY: help check test preflight docker-build build validate-image clean hardware-report local-build candidate-download images image-verify image-decompress local-clean
.DEFAULT_GOAL := help

help:
	@printf '%s\n' 'make check / test    Safe static and regression checks' 'make preflight       Native ARM64 disposable VM checks, including virtual disk probe' 'make docker-build    Build unprivileged Debian development container' 'make build           Construct and validate Corsola image in disposable VM' 'make validate-image IMAGE=/absolute/path/image.img' 'make clean           Remove empty transient directories only' 'make hardware-report Read-only hardware summary (review before sharing)'

check:
	bash tools/check.sh

test: check
	bash tests/doctor-smoke.sh
	bash tests/args-check.sh
	bash tests/build-runtime.sh
	bash tests/corsola-policy.sh
	bash tests/board-check.sh
	bash tests/hook-loop-check.sh
	python3 tests/artifact-reports-test.py
	python3 tests/images-test.py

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
	python3 tools/images.py build

candidate-download:
	python3 tools/images.py download

images:
	python3 tools/images.py list

image-verify:
	python3 tools/images.py validate "$(DIRECTORY)"

image-decompress:
	python3 tools/images.py decompress "$(DIRECTORY)"

local-clean:
	python3 tools/images.py clean
