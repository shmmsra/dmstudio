# ADR-005: Rust Core, Tauri Desktop Shell, and Isolated Inference Worker

**Date**: 2026-10-27
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (DMS-005)

## Context

DMS-001 through DMS-004 established the first-release product boundary, a
platform-agnostic design, the initial macOS and Windows test matrix, and resolver
success thresholds. DMS-021 demonstrated nonblank SD 1.5 generation through
stable-diffusion.cpp on the native macOS Metal and Windows CPU/CUDA test targets.
The same spike exercised both a CLI worker and a C ABI integration. The FFI path
can keep a model resident and expose progress/cancellation callbacks, while the
CLI is simpler but reloads the model for each invocation. These are feasibility
results, not product validation or a controlled performance ranking.

The product must not require Python, must keep inference crashes/OOMs out of the
UI process, target an installer below 150 MB excluding GPU backend libraries,
and keep platform-specific code behind interfaces. The release-blocking runtime
target is macOS; Windows is a non-blocking test target. Linux remains outside the
initial runtime support matrix, but the selected app stack must build for Linux.
The provisional SDXL 1024x1024/20-step goal of a median at or below 30 seconds on
the M3 Max is unverified and is not a release gate. The matched stable-diffusion.cpp
SDXL comparison was blocked before inference, so it cannot establish that MLX is
necessary or faster.

Desktop options considered:

- **Tauri v2** uses the operating system's WebView and supports native sidecars.
  It aligns with a Rust core and avoids bundling a separate Chromium runtime, but
  brings platform-specific WebView/build dependencies and less ecosystem maturity
  than Electron.
- **Electron** has a large web-application ecosystem and consistent Chromium
  rendering, but ships its own Chromium/Node runtime, making it a poorer fit for
  the installer-size target.
- **Qt 6** is the mature native C++ alternative with broad desktop support.
  Applications must package the Qt libraries/plugins they use and review Qt's
  applicable license obligations. A Rust core plus Qt UI would also introduce
  another language boundary.

No framework is universally best; the decision is based on DM Studio's footprint,
platform, native-worker, and resolver requirements rather than a popularity claim.

## Decision

Use **Rust** for the application core and resolver, with **Tauri v2** as the
desktop shell and a TypeScript web frontend. The frontend library is not selected
by this ADR; DMS-022 will choose it with the test/build toolchain.

Run inference in a separate, persistent worker process implemented in Rust. The
worker integrates the pinned
[stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp/tree/e41fbcf455e0fbb45e08bd535b00d6cba865e921)
runtime through its C API, using a narrow C/C++ ABI adapter. The app and worker
communicate over stdio using versioned, length-prefixed UTF-8 JSON messages. The
worker may keep a model loaded between jobs; the app remains responsible for
supervision, cancellation, and user-facing errors.

Build and publish separate, version-pinned worker/backend artifacts per target.
Download the matching artifact during first-run setup, before model setup is
considered complete, verify its signed manifest and content digest before
execution, and retain it locally so generation can continue offline after both
the model and backend are installed. The initial tested backend targets are
Metal on the macOS test baseline
and CUDA on the Windows test baseline. Linux build support is required, but Linux
inference/backend support is not claimed until native-device validation is
available. MLX remains an experiment, not a required backend.

The Tauri frontend must not launch arbitrary commands. Worker launch and all
filesystem/model operations go through narrow Rust commands with explicit
validation and capability allowlists.

## Rationale

- Rust provides a memory-safe foundation for the resolver and application logic
  that will inspect untrusted model metadata, while existing native inference
  code can remain behind a small C ABI.
- Tauri supports the macOS, Windows, and Linux desktop targets, can use the
  platform WebView, and has native sidecar support. Its smaller bundled-runtime
  footprint is better aligned with the installer target than Electron's bundled
  browser runtime.
- The process boundary isolates UI/core behavior from native inference crashes
  and OOMs. FFI inside the worker retains the resident-model and callback
  capabilities observed in DMS-021 without linking the inference runtime into
  the UI process.
- A versioned framed protocol limits coupling between the Rust supervisor and
  native worker and supports future replacement of the worker implementation.
- First-run backend downloads satisfy NFR-2 without packaging every GPU backend,
  and ensure the backend is present before the user relies on offline generation.
  Pinning and verifying artifacts prevents an unreviewed mutable runtime from
  being executed; local retention supports offline generation after assets are
  installed.
- The MLX trial proved bounded feasibility but not product maturity, family
  coverage, cancellation/isolation, or a matched performance advantage. The
  unverified SDXL target therefore remains a measurement goal, not a reason to
  add a second inference stack now.

## Alternatives rejected

- **Electron**: viable and more established for web UI development, but its
  Chromium/Node runtime is less aligned with the installer-size target.
- **Qt 6 / C++ application core**: viable and mature, but packages Qt runtime
  components and adds licensing/deployment work; C++ is retained only at the
  native inference boundary. Reconsider if project contributors have materially
  stronger Qt/C++ experience or Tauri's WebView constraints prove unacceptable.
- **In-process stable-diffusion.cpp linking**: rejected because a native crash or
  OOM could take down the UI.
- **One CLI invocation per generation**: rejected as the product integration
  because the spike reloads the model for each invocation and exposes a less
  structured callback surface.
- **MLX as a required backend**: rejected because its necessity and performance
  advantage are unproven, and its trial did not validate the product worker
  boundary or required model-family coverage.

## Consequences

- DMS-022 must pin the Rust, Node.js, C/C++, CMake, and Tauri build toolchain;
  select the TypeScript UI library and test runner; and configure the product
  build/test/CI gate before product code is added.
- DMS-024 must specify and test the worker protocol, supervision, cancellation,
  failure reporting, backend selection, and signed artifact verification.
- DMS-023 and DMS-030 must settle release signing, security reporting, artifact
  provenance, packaging, and update/rollback policy before public distribution.
  [ADR-029](0029-bundled-runtime-and-unsigned-github-releases.md) amends this:
  the runtime is bundled (no first-run download) and releases are unsigned.
- Linux is a build target, not a runtime-support claim. No Linux inference
  backend is approved by this ADR.
- No SDXL 1024x1024 performance, FLUX.1 support, broad hardware compatibility,
  or general model-family support is implied by DMS-021.
- The selected design adds a Rust + TypeScript build toolchain and native C++
  worker builds. Tauri's WebView differences require platform CI and manual
  verification on real supported devices.
- Offline operation requires both model assets and the matching worker/backend
  artifact to have been downloaded and verified beforehand.

## References

- [DMS-021 native worker spike](../research/dms-021-native-worker-spike.md)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- [Tauri sidecars](https://v2.tauri.app/develop/sidecar/)
- [Rust platform support](https://doc.rust-lang.org/rustc/platform-support.html)
- [Qt supported platforms](https://doc.qt.io/qt-6/supported-platforms.html) and
  [Qt deployment](https://doc.qt.io/qt-6/deployment.html)
- [Electron process model](https://www.electronjs.org/docs/latest/tutorial/process-model)
