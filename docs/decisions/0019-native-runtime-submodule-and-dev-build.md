# ADR-019: Native Runtime as a Git Submodule with a Fixed Development Build

**Date**: 2026-10-31
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (approved DMS-041 plan, 2026-10-31)

## Context

Since DMS-021, the pinned stable-diffusion.cpp checkout lived in
`tmp/dms021-sdcpp` and the bridge was built into ticket-named folders such as
`tmp/dms026-build-mac`. `tmp/` is for disposable test evidence, so cleaning it
broke generation. Debug desktop builds only found the bridge through
`DMS_SD_BRIDGE`, so plain `npm run tauri dev` reported the image engine as
missing. The pinned commit was hard-coded in the worker's `CMakeLists.txt` and
fetched by hand-copied README commands.

## Decision

- Track stable-diffusion.cpp as a shallow git submodule at
  `third_party/stable-diffusion.cpp`. The submodule commit that git records is
  the only pin.
- `make native-source` initialises it plus only its `ggml` submodule. The
  WebP, WebM, and server-frontend submodules are unused because
  `SD_WEBP`/`SD_WEBM` are off and examples are not built. `make native` also
  builds the bridge into `target/native/bin/` and the debug worker into
  `target/debug/`. It uses Metal on macOS and CUDA with Ninja on Windows (run
  from an x64 Visual Studio developer prompt). Other hosts are rejected.
- The worker `CMakeLists.txt` defaults `SDCPP_SOURCE_DIR` to the patched build
  copy under `target/native/sdcpp-src`. It verifies, without fetching or
  changing anything, that the checkout matches the pin in the repository
  index, its `ggml` matches stable-diffusion.cpp's own pin, and each required
  stable-diffusion.cpp patch is present. `make native-source` applies
  `patches/stable-diffusion.cpp/` and `patches/ggml/` to separate generated
  copies, refreshing each when its pin or patch set changes. The submodules
  remain untouched; see [ADR-033](0033-lora-integration.md).
- Debug desktop builds look for the bridge in `<repo>/target/native/bin/`;
  `DMS_SD_BRIDGE` still overrides. Release lookup (resource directory) is
  unchanged and remains DMS-030's packaging concern.

## Rationale

The source is C++ with no Cargo or npm package. Wrapping it in a Cargo
`build.rs` would compile the GPU runtime on every `cargo build`, `make check`,
and CI run, and require CUDA/Metal toolchains in CI. A submodule records the
exact commit in git history, makes pin bumps ordinary reviewable commits, and
needs no custom fetch script. Ordinary clones and CI checkouts do not fetch
submodules, so `make check` is unaffected. Putting all built output under
`target/` keeps one ignored build root; `cargo clean` removes the native
build too, and `make native` rebuilds it (about a minute on the M3 Max
baseline).

## Alternatives rejected

- **Custom fetch script plus a pin file**: duplicates what git submodules
  already provide.
- **CMake FetchContent**: automatic, but the pin lives outside git and the
  source would be deleted with the build directory.
- **Cargo-built `-sys` crate**: forces native GPU builds into every Rust build
  and into CI.
- **Keep `tmp/` and `DMS_SD_BRIDGE`**: fragile and undiscoverable (the
  problem being solved).
- **A build root outside `target/`** (for example `build/native/`): survives
  `cargo clean`, but the owner preferred all build output under `target/`.

## Consequences

- New developers run `make native` once before generating in
  `npm run tauri dev`; no environment variable is needed.
- Rebuilding the bridge changes its SHA-256 unless the build is
  byte-identical. In practice it is not: build paths are embedded. The first
  `make native` bridge (`032e184a…`) differs from the measured DMS-026 bridge
  (`29422be8…`), so the optional "Measured on this device" reference profile
  stops matching and is hidden. Advisory estimates are unaffected, and
  re-measurement is optional (ADR-018). `DMS_SD_BRIDGE` can select a retained
  measured bridge only if it supports all ABI requirements of the current
  worker. As of DMS-082, bridges lacking `dms_sd_sampling_progress_v1`
  must be rebuilt or replaced even when they match an older fit profile.
- Bumping stable-diffusion.cpp means updating the submodule commit, which
  changes the bridge digest and needs native re-verification.
- Native test harnesses (`native_smoke`, `windows_fit`) still require an
  explicit `DMS_SD_BRIDGE`.

**DMS-082 amendment (2026-11-15)**: The stable-diffusion.cpp patch set also
adds a sampling-specific progress callback. CMake verifies both the LoRA and
sampling patches in the generated copy; the pinned submodule stays unchanged.
