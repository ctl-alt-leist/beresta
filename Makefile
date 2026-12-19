# Everyday commands. Rust is built by cargo; the Python package by maturin through uv.

.PHONY: build test lint format python install install-app apple clean

# The extension module's build script finds Python through PYO3_PYTHON; point it at
# the project's interpreter rather than whatever python3 is first on the PATH.
export PYO3_PYTHON := $(CURDIR)/.venv/bin/python

build:
	cargo build --release

# The tests never read the writer's own configuration or state folders.
test: export PINAX_CONFIG_DIR = $(CURDIR)/target/no-config
test: export PINAX_STATE_DIR = $(CURDIR)/target/no-state
test:
	cargo test
	uv run pytest

lint: python
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings
	uv run ruff check src/bindings/python tests/python
	uv run ruff format --check src/bindings/python tests/python

format:
	cargo fmt
	uv run ruff format src/bindings/python tests/python

python:
	uv sync

install:
	cargo install --path src/programs/cli

# The app: on macOS, /Applications/pinax.app, replaced in place.
install-app:
	tools/install-app.sh

# The iPad's Xcode project, platforms/apple/pinax.xcodeproj, from its
# project.yml, with the engine built for the simulator and its Swift bindings
# generated, so the project opens whole. Xcode builds the engine again for
# whichever destination it runs on.
apple:
	platforms/apple/build-engine.sh
	cd platforms/apple && xcodegen generate --quiet

clean:
	cargo clean
	rm -rf .venv
