.PHONY: check whitespace version-check version-sync scripts-test rust-check frontend-check native-source native-bridge native bundle setup-hooks help

# Recipes use POSIX sh. On Windows, GNU make falls back to cmd.exe when sh.exe
# is not on PATH, so use the sh.exe bundled with Git for Windows (short path,
# since make cannot handle spaces in SHELL).
ifeq ($(OS),Windows_NT)
ifneq ($(shell echo $$OS),Windows_NT)
GIT_SH := $(shell for /f "delims=" %%G in ('git --exec-path') do @for %%S in ("%%G\..\..\..\usr\bin\sh.exe") do @if exist %%~sS echo %%~sS)
ifneq ($(GIT_SH),)
SHELL := $(subst \,/,$(GIT_SH))
export PATH := $(PATH);$(patsubst %/sh.exe,%,$(SHELL))
endif
else ifneq ($(shell test -x "$(subst /bin/sh.exe,/usr/bin/sh.exe,$(SHELL))" && echo yes),)
SHELL := $(subst /bin/sh.exe,/usr/bin/sh.exe,$(SHELL))
endif
endif

help:
	@echo "Available targets: check, whitespace, version-check, version-sync, scripts-test, rust-check, frontend-check, native-source, native, bundle, setup-hooks"

# Root entry point; npm forwards frontend checks to apps/desktop.
# Keep local checks and CI aligned.
check: whitespace version-check scripts-test rust-check frontend-check

whitespace:
	git show --check --format= HEAD
	git diff --check --cached
	git diff --check

# ── Release version (DMS-030) ─────────────────────────────────────────────────
# VERSION is the only file edited for a release; version-sync copies it into
# the Cargo, npm, and Tauri manifests and lockfiles.

version-check:
	node scripts/version.mjs check

version-sync:
	node scripts/version.mjs sync

scripts-test:
	node --test scripts/version.test.mjs scripts/stage-runtime.test.mjs scripts/install.test.mjs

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

NATIVE_FLAGS ?=

ifeq ($(OS),Windows_NT)
NATIVE_BACKEND := -G Ninja -DSD_CUDA=ON
else ifeq ($(shell uname -s),Darwin)
NATIVE_BACKEND := -DSD_METAL=ON
BUNDLE_NATIVE_FLAGS := -DCMAKE_OSX_DEPLOYMENT_TARGET=13.3
endif

GGML_PATCHES := $(sort $(wildcard patches/ggml/*.patch))
GGML_PATCHED_DIR := $(NATIVE_BUILD_DIR)/ggml-src
SDCPP_PATCHES := $(sort $(wildcard patches/stable-diffusion.cpp/*.patch))
SDCPP_PATCHED_DIR := $(NATIVE_BUILD_DIR)/sdcpp-src
NATIVE_CMAKE_DIR := $(NATIVE_BUILD_DIR)/build

# Local fixes to the pinned runtime (DMS-062) are applied to a copy of ggml in
# $(GGML_PATCHED_DIR), so the submodule stays clean. The copy is refreshed only
# when the ggml pin or a patch changes.
native-source:
	git submodule update --init $(SDCPP_DIR)
	git -C $(SDCPP_DIR) submodule update --init --depth 1 ggml
	@stamp="$$(git -C $(SDCPP_DIR) rev-parse HEAD) $$(cat /dev/null $(SDCPP_PATCHES) | git hash-object --stdin)"; \
	if [ "$$(cat $(SDCPP_PATCHED_DIR)/.dms-patches 2>/dev/null)" != "$$stamp" ]; then \
		echo "preparing patched stable-diffusion.cpp in $(SDCPP_PATCHED_DIR)"; \
		rm -rf $(SDCPP_PATCHED_DIR) && \
		git -C $(SDCPP_DIR) checkout-index -a --prefix=$(CURDIR)/$(SDCPP_PATCHED_DIR)/ && \
		for p in $(SDCPP_PATCHES); do echo "applying $$p"; git apply --directory=$(SDCPP_PATCHED_DIR) $$p || exit 1; done && \
		echo "$$stamp" > $(SDCPP_PATCHED_DIR)/.dms-patches; \
	fi
	@stamp="$$(git -C $(SDCPP_DIR)/ggml rev-parse HEAD) $$(cat /dev/null $(GGML_PATCHES) | git hash-object --stdin)"; \
	if [ "$$(cat $(GGML_PATCHED_DIR)/.dms-patches 2>/dev/null)" != "$$stamp" ]; then \
		echo "preparing patched ggml in $(GGML_PATCHED_DIR)"; \
		rm -rf $(GGML_PATCHED_DIR) && \
		git -C $(SDCPP_DIR)/ggml checkout-index -a --prefix=$(CURDIR)/$(GGML_PATCHED_DIR)/ && \
		for p in $(GGML_PATCHES); do echo "applying $$p"; git apply --directory=$(GGML_PATCHED_DIR) $$p || exit 1; done && \
		echo "$$stamp" > $(GGML_PATCHED_DIR)/.dms-patches; \
	fi

# ggml embeds Metal kernels via .incbin, which neither CMake nor sccache
# tracks: caching is off and embed objects are rebuilt on every Metal build.
native-bridge: native-source
ifndef NATIVE_BACKEND
	$(error make native supports macOS (Metal) and Windows (CUDA) only)
endif
	cmake -S apps/inference-worker/native -B $(NATIVE_CMAKE_DIR) $(NATIVE_BACKEND) \
		-DSD_WEBP=OFF -DSD_WEBM=OFF -DGGML_CCACHE=OFF -DCMAKE_BUILD_TYPE=Release \
		-DSDCPP_SOURCE_DIR=$(CURDIR)/$(SDCPP_PATCHED_DIR) \
		-DSD_GGML_SOURCE_DIR=$(CURDIR)/$(GGML_PATCHED_DIR) \
		-DDMS_RUNTIME_OUTPUT_DIR=$(CURDIR)/$(NATIVE_BUILD_DIR)/bin $(NATIVE_FLAGS)
ifeq ($(NATIVE_BACKEND),-DSD_METAL=ON)
	rm -f $(NATIVE_CMAKE_DIR)/stable-diffusion.cpp/ggml/src/ggml-metal/CMakeFiles/ggml-metal.dir/autogenerated/*.s.o
endif
	cmake --build $(NATIVE_CMAKE_DIR) --target dmstudio-sdcpp-bridge --parallel

native: native-bridge
	cargo build -p dmstudio-inference-worker --locked

# ── Release bundle (DMS-030) ──────────────────────────────────────────────────
# Builds a portable bridge (no host-CPU tuning; AVX2 baseline on x64) in its
# own directory, the release worker, and the unsigned app with the runtime
# staged as resources. Output: target/dist/DMStudio-<os>-<arch>.zip
# On macOS the zip holds DM Studio.app; on Windows it holds a DMStudio folder
# with dmstudio.exe and the runtime beside it (the exe's resource directory).
# Windows needs the same developer prompt as `make native`, plus CUDA_PATH.

RELEASE_NATIVE_DIR := target/native-release
RUNTIME_STAGE_DIR := target/bundle-runtime
DIST_DIR := target/dist

bundle: version-check
	$(MAKE) native-bridge NATIVE_BUILD_DIR=$(RELEASE_NATIVE_DIR) \
		NATIVE_FLAGS="-DGGML_NATIVE=OFF $(BUNDLE_NATIVE_FLAGS)"
	cargo build -p dmstudio-inference-worker --release --locked
	node scripts/stage-runtime.mjs $(RELEASE_NATIVE_DIR)/bin target/release $(RUNTIME_STAGE_DIR)
	rm -rf $(DIST_DIR) && mkdir -p $(DIST_DIR)
ifeq ($(OS),Windows_NT)
	npm run tauri -- build --no-bundle
	mkdir -p $(DIST_DIR)/DMStudio && \
		cp -R $(RUNTIME_STAGE_DIR)/. target/release/dmstudio.exe $(DIST_DIR)/DMStudio/ && \
		powershell -NoProfile -Command "Compress-Archive -Path '$(DIST_DIR)/DMStudio' -DestinationPath '$(DIST_DIR)/DMStudio-windows-x64.zip'" && \
		rm -rf $(DIST_DIR)/DMStudio
else
	npm run tauri -- build --bundles app \
		--config $(CURDIR)/apps/desktop/src-tauri/tauri.bundle.conf.json
	ditto -c -k --keepParent "target/release/bundle/macos/DM Studio.app" $(DIST_DIR)/DMStudio-macos-arm64.zip
endif
	@ls -l $(DIST_DIR)/*.zip

# ── Hook installation ─────────────────────────────────────────────────────────

setup-hooks:
	bash scripts/setup-hooks.sh
