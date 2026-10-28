# DMS-010 Hardware-Fit Evidence

**Status:** Exploratory only; no production profile accepted

**Date:** 2026-10-28

## Scope and implementation checkpoint

DMS-010 introduces platform-neutral memory snapshots, exact-match fit
classification, visible hardware reporting, and measured-profile-gated
CPU-offload behavior. The desktop core's measured-profile registry is
intentionally empty. The fit classifier is not a substitute for native
measurements, and no fit or OOM-rate claim is made for any production
configuration.

The current reference UI check is SD 1.5 at 512x512 with quantization
unspecified. Because the registered profile set is empty, the expected result
is `Unknown`. Hardware reporting can identify Apple Silicon as unified memory
and display the Metal working-set limit; it does not call unified memory VRAM.
Windows NVIDIA reporting uses `nvidia-smi`; unavailable data is surfaced as a
warning.

## Initial system-wide-only native run

- **Host:** macOS 26.6.2, Apple M3 Max, 48 GB unified memory, Metal.
- **Runtime/recipe:** pinned stable-diffusion.cpp bridge; SD 1.5, 512x512,
  20 steps, batch one. Five sequential samples each in standard and CPU
  parameter-offload modes; seeds varied by sample.
- **Sampler:** sampled system-wide available memory every 20 ms while each
  generation ran. The recorded delta is the difference between available
  memory at start and its minimum during generation. It is not process RSS or
  GPU allocation, and can include unrelated system activity, allocator/cache
  behavior, and changes in other applications.
- **Artifacts:** generated PPMs and rerun logs belong under ignored
  `tmp/dms010-memory-profile/`.

Exploratory per-run system-wide deltas:

| Mode | Sample deltas (bytes) | Maximum observed delta |
|---|---|---:|
| Standard | 7,999,619,072; 0; 0; 0; 164,675,584 | 7,999,619,072 |
| CPU parameter offload | 2,123,464,704; 366,444,544; 1,230,372,864; 1,355,939,840; 1,339,375,616 | 2,123,464,704 |

The large first standard-mode delta followed by near-zero samples, and the
variable offload deltas, show that the sampler is not measuring a stable,
isolated inference peak. The native log reports 2,784.45 MB of standard model
parameters in GPU memory, a 127.68 MB UNet compute buffer, and a 1,664.06 MB
VAE compute buffer; in offload mode it reports 2,784.45 MB of model parameters
in RAM while retaining GPU compute buffers. Offload teardown reports 2,719.24
MB of parameter-backend buffers in RAM. These separate runtime values do not
establish total peak requirements or a safe threshold.

## Worker-attributed macOS footprint rerun

- **Host:** macOS 26.6.2, Apple M3 Max, 48 GB unified memory, Metal.
- **Method:** Rebuilt the native bridge with a macOS-only wrapper around
  `proc_pid_rusage(RUSAGE_INFO_V4)`, using the SDK-defined `rusage_info_v4`
  structure. Each execution mode used one worker process for five sequential
  SD 1.5 512x512, 20-step generations. The worker reported current physical
  footprint and `ri_lifetime_max_phys_footprint` after each generation. The
  lifetime maximum is cumulative across worker startup/model load and all five
  trials; it is not an individual-run peak.
- **Artifacts:** `tmp/dms010-memory-profile/run.log` and the separate
  `standard-worker-stderr.log` / `cpu-offload-worker-stderr.log` files, all
  ignored by git.

| Mode | Worker lifetime max physical footprint (bytes) | Current footprint after final sample (bytes) | Max system-wide available-memory drop (bytes) |
|---|---:|---:|---:|
| Standard | 5,182,771,736 | 3,111,734,176 | 9,521,545,216 |
| CPU parameter offload | 6,687,020,456 | 3,252,653,056 | 4,005,904,384 |

The worker-attributed values are materially more useful than global memory
deltas, but remain one exploratory run on one Mac. The physical-footprint
metric does not separate CPU and Metal allocations, and the lifetime maximum
includes model load and all five sequential trials. System-wide deltas still
vary independently and are retained only as context. These measurements do
not establish repeatability, a safe fit threshold, or an offload advantage.

## Decision and limitations

Do not convert either run into a fit profile. The latest run measures a
macOS worker process footprint, not isolated GPU memory or an individual
generation's peak, and was collected on only one device. The native OOM
classifier and recovery path have not been exercised with a real OOM. No
Windows native DMS-010 test or per-configuration §13 OOM
denominator/numerator exists.

The implementation therefore abstains for the current unmeasured reference
configuration. Future profile registration requires reviewed, repeatable,
attributable peak measurements for the exact hardware, recipe, quantization,
resolution, and execution mode. A §13 claim additionally requires attempted
generation counts and OOM outcomes separated by fit class and hardware.

## Owner desktop check

On 2026-10-28, the owner confirmed the Models-panel reference check displayed
`Unknown`, no measured peak, and the no-exact-profile explanation. The panel
identified Apple M3 Max, labeled memory as unified/shared, and displayed the
Metal working-set limit and system-wide memory values. The reported snapshot
was 37.4 GiB working-set limit, 21.9 GiB system memory in use, 26.1 GiB
available, and 48.0 GiB total, with the per-app attribution warning. This is a
transient UI snapshot, not fit or peak-memory evidence.

## Rerun

The worker-attributed native sampling rerun passed on 2026-10-28 and its output
is retained at `tmp/dms010-memory-profile/run.log`. Follow
[DMS-010 hardware fit and offload](../manual-testing.md#dms-010-hardware-fit-and-offload)
for the native sampling and desktop UI commands. The test verifies five
nonzero, monotonic lifetime-peak samples per mode and rejects current footprint
values above the reported lifetime maximum. The persisted results remain
exploratory and are not accepted as a profile.
