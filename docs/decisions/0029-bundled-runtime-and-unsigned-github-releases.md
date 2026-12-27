# ADR-029: Bundled Runtime and Unsigned GitHub Releases

**Date**: 2026-11-04
**Status**: Accepted
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-030 proposal)

**DMS-020 amendment**: Installing an older app does not downgrade registry
schema v15. Older versions refuse the upgraded database; rollback requires a
consistent pre-upgrade SQLite backup, and restoring it loses later registry
changes. Preserve backups privately because they can contain catalog
credentials. PNGs remain on disk, but older versions cannot faithfully re-run
v2 adapter metadata. See [ADR-033](0033-lora-integration.md).

## Context

[ADR-005](0005-rust-tauri-inference-worker.md) and the product vision
(NFR-2, NFR-5, and the backend-distribution row) assumed signed binaries,
Developer ID notarization, and a pinned GPU backend downloaded and verified on
first run. DMS-023 settled that DM Studio would not have a standalone public
launch, so it has no signing identity or download host. The project is
source-available under PolyForm Strict 1.0.0 as of DMS-094 ([ADR-045](0045-polyform-strict-license.md)).
The owner asked for a simpler model: GitHub Releases, a version controlled by
one file, automatic tagging on a version bump, a one-line install/update
script, and self-contained bundles for macOS and Windows.

On Windows the bridge links the CUDA runtime, cuBLAS, and cuBLASLt. The NVIDIA
driver provides only `nvcuda.dll`; the other libraries come from the CUDA
Toolkit, which most users do not have.

## Decision

- **Version**: the root `VERSION` file is the only file edited for a release.
  `make version-sync` copies it into Cargo, npm, and Tauri manifests and
  lockfiles; `make check` fails if they drift.
- **Release**: a merge to `main` that changes `VERSION` tags `vX.Y.Z` and
  dispatches `release.yml`. That workflow builds macOS arm64 (Metal) and
  Windows x64 (CUDA) bundles with `make bundle` and publishes them to a GitHub
  Release under fixed asset names. Publication requires both ZIPs to contain
  the tagged project's exact `LICENSE` and the applicable native runtime
  notices, including the NVIDIA EULA on Windows.
- **Bundle**: the release worker, native bridge, and license texts are Tauri
  resources beside the app. The Windows bundle also ships `cudart64_*`,
  `cublas64_*`, and `cublasLt64_*` from the CUDA Toolkit, with NVIDIA's EULA.
  Nothing is downloaded on first run. Release bridges are built with
  `GGML_NATIVE=OFF` (x64 baseline AVX2) and a macOS 13.3 deployment target.
- **Install/update**: `scripts/install.sh` (macOS) and `scripts/install.ps1`
  (Windows) download the latest release (or `DMSTUDIO_VERSION`) and replace
  the installed app. Re-running is the update path; installing an older tag
  is the rollback. App data is never touched.
- **Signing**: none. The macOS app is ad-hoc signed; the installer clears
  quarantine. Windows ships a zip of `dmstudio.exe` with the runtime beside
  it (amended 2026-11-05, replacing a per-user NSIS installer); the script
  extracts it per user and adds a Start menu shortcut.

## Rationale

The owner has no signing certificates or separate download host. GitHub
Releases plus stable asset URLs need no update service.
Bundling the runtime avoids a second download/verification path for one
backend per platform. Bundling CUDA libraries lets any NVIDIA driver user run
generation without installing the CUDA Toolkit.

## Alternatives rejected

- **Signed, notarized builds and first-run backend download (ADR-005/NFR-2/5)**:
  needs paid identities and a download host; deferred until the project has
  them.
- **Relying on a user-installed CUDA Toolkit**: most NVIDIA users have only the
  driver, so generation would fail.
- **Vulkan on Windows**: smaller and vendor-neutral, but not yet validated;
  the owner will evaluate it separately.
- **In-app updater**: requires update signing keys and a manifest; the script
  is sufficient for now.

## Consequences

- The Windows download is several hundred MB because of cuBLAS/cuBLASLt,
  exceeding NFR-2's 150 MB target. This is a recorded deviation.
- Windows inference still requires an NVIDIA GPU and a driver that supports
  the bundled CUDA 12.x runtime (527.41 or later). Windows PCs without an NVIDIA
  GPU cannot generate.
- Unsigned builds trigger Gatekeeper on macOS if downloaded manually through a
  browser, and SmartScreen on Windows. The scripts avoid the browser download
  path.
- Only macOS arm64 and Windows x64 are published. Linux and Intel Macs are not
  released.
- Signing, notarization, update signing, and Vulkan remain future work; adding
  them should supersede the relevant parts of this ADR.
