.PHONY: check whitespace rust-check frontend-check native-source native setup-hooks help

help:
	@echo "Available targets: check, whitespace, rust-check, frontend-check, native-source, native, setup-hooks"

# Root entry point; npm forwards frontend checks to apps/desktop.
# Keep local checks and CI aligned.
check: whitespace rust-check frontend-check

whitespace:
	git show --check --format= HEAD
	git diff --check --cached
	git diff --check

rust-check:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace --all-targets
	cargo check --workspace

frontend-check:
	npm run format:check
	npm run lint
	npm run typecheck
	npm test
	npm run build

# ── Native runtime (DMS-041) ──────────────────────────────────────────────────
# Fetches the pinned stable-diffusion.cpp submodule (only its ggml dependency)
# and builds the development bridge into target/native/bin/ plus the debug
# worker. Debug desktop builds find the bridge there; DMS_SD_BRIDGE overrides.
# Windows: run from an x64 Visual Studio developer prompt with the CUDA Toolkit.

SDCPP_DIR := third_party/stable-diffusion.cpp
NATIVE_BUILD_DIR := target/native

ifeq ($(OS),Windows_NT)
NATIVE_BACKEND := -G Ninja -DSD_CUDA=ON
else ifeq ($(shell uname -s),Darwin)
NATIVE_BACKEND := -DSD_METAL=ON
endif

native-source:
	git submodule update --init $(SDCPP_DIR)
	git -C $(SDCPP_DIR) submodule update --init --depth 1 ggml

native: native-source
ifndef NATIVE_BACKEND
	$(error make native supports macOS (Metal) and Windows (CUDA) only)
endif
	cmake -S apps/inference-worker/native -B $(NATIVE_BUILD_DIR) $(NATIVE_BACKEND) \
		-DSD_WEBP=OFF -DSD_WEBM=OFF -DCMAKE_BUILD_TYPE=Release
	cmake --build $(NATIVE_BUILD_DIR) --target dmstudio-sdcpp-bridge --parallel
	cargo build -p dmstudio-inference-worker --locked

# ── Hook installation ─────────────────────────────────────────────────────────

setup-hooks:
	bash scripts/setup-hooks.sh
