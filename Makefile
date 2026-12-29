.PHONY: build test lint format python install install-app install-ipad apple tidy clean

export PYO3_PYTHON := $(CURDIR)/.venv/bin/python

build:
	cargo build --release

test: export BERESTA_CONFIG_DIR = $(CURDIR)/target/no-config
test: export BERESTA_STATE_DIR = $(CURDIR)/target/no-state
test:
	cargo test
	uv run pytest

lint: python
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings
	uv run ruff check src/bindings/python tests/python tools art
	uv run ruff format --check src/bindings/python tests/python tools art

format:
	cargo fmt
	uv run ruff format src/bindings/python tests/python tools art

python:
	uv sync

install:
	cargo install --path src/programs/cli

install-app:
	tools/install-app.sh

# The iPad app, built and installed on the iPad connected to this Mac.
install-ipad:
	tools/install-ipad.sh

apple:
	platforms/apple/build-engine.sh
	cd platforms/apple && xcodegen generate --quiet

# The check CI runs on a pull request: only the project's files, in one
# form, and the branch's commits folded.
tidy:
	tools/tidy.sh origin/main HEAD

clean:
	cargo clean
	rm -rf .venv
