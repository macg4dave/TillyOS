.PHONY: help check test preflight docker-build build validate-image clean hardware-report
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
