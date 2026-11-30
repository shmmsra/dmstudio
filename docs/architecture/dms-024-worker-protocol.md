# DMS-024 worker protocol v1

The desktop core and inference worker communicate over the worker's stdin and
stdout. Each frame is a 4-byte unsigned little-endian payload length followed
by that many UTF-8 JSON bytes. Frames are limited to 1 MiB; truncated, oversized,
invalid-JSON, unknown-version, and mismatched-request messages fail closed.
Worker logs and diagnostics go to stderr only.

Every request and event has `protocol_version: "1.0"` and a monotonically
increasing `request_id`. Requests contain a tagged `command`; events contain a
tagged `event`. The worker first sends `ready` with request ID zero and the
backend it selected. The supervisor rejects a worker that reports another
protocol version or backend.

Example request:

```json
{
  "protocol_version": "1.0",
  "request_id": 1,
  "command": {
    "type": "generate",
    "job_id": "job-1",
    "model_path": "/models/model.safetensors",
    "output_path": "/outputs/image.ppm",
    "prompt": "a red paper kite in a blue sky",
    "width": 512,
    "height": 512,
    "steps": 20,
    "seed": 42,
    "offload_to_cpu": false
  }
}
```

DMS-026 added optional, additive generation fields without changing the
protocol version ([ADR-017](../decisions/0017-generation-queue-and-previews.md)).
Omitted fields keep the runtime's model defaults, so earlier v1 requests are
unchanged:

- `negative_prompt`: string.
- `cfg_scale`: finite guidance scale, 0–100.
- `sampler`: one of `euler`, `euler_a`, `heun`, `dpmpp2m`.
- `scheduler`: one of `discrete`, `karras`, `exponential`, `sgm_uniform`,
  `flux`.
- `flow_shift`: optional finite, positive flow-scheduler shift.
- `sigmas`: optional finite, strictly descending sigma values in `[0, 1]`;
  there must be exactly one more value than `steps`.
- `preview_path`: a worker-writable file, distinct from `output_path`, where
  the worker atomically replaces a latent-projection PPM preview and then sends
  a `preview` event.

The bridge writes RGB output as binary PPM (P6), or RGBA output as binary PAM
(P7 with `DEPTH 4`, `MAXVAL 255`, and `TUPLTYPE RGB_ALPHA`). The desktop
checks the header and exact pixel length and preserves alpha when publishing
the output PNG. The filename extension does not determine the format. Mask
compositing rejects RGBA output rather than discarding its alpha. This output
support alone does not enable any additional model family.

Unknown sampler or scheduler names are rejected when the request is parsed.
Requests with either custom schedule field require worker capability
`sampling_schedule_v1` and bridge marker `dms_sd_sampling_schedule_v1`;
older workers and bridges fail with rebuild guidance rather than ignoring
custom values. Qwen-Image 2.1 Turbo's eight-step preset uses the exact nine
sigma values in its pinned runtime guide.

DMS-040 added `components` for models split across several files, again
without changing the protocol version
([ADR-025](../decisions/0025-multi-file-model-components.md)):

- `components`: a list of `{ "slot": ..., "path": ... }` with slots
  `diffusion_model`, `clip_l`, `t5xxl`, and `vae`. Unknown slots are rejected
  when the request is parsed.
- A request names exactly one of `model_path` (a full checkpoint) or
  `components`. Components need unique slots, non-empty paths, and a
  `diffusion_model`. `model_path` is omitted when `components` is used.

DMS-085 groundwork adds `llm`, `llm_vision`, and `tokenizer` component
slots. The supervisor sends these only to workers advertising
`extended_components_v1`; the worker also requires the bridge's
`dms_sd_extended_components_v1` marker before loading such a stack. The
tokenizer must be one file path, not the runtime's multi-file assignment
syntax. These slots are part of the resident-context identity. They do not
enable new model families or replace the resolver's required asset trust and
checksum validation.
- The worker reports a missing component file by role (`model_load_failed`)
  and keeps a model resident only while the whole file set is unchanged.

```json
"components": [
  { "slot": "diffusion_model", "path": "/models/flux1-schnell-q8_0.gguf" },
  { "slot": "clip_l", "path": "/models/clip_l.safetensors" },
  { "slot": "t5xxl", "path": "/models/t5xxl_fp16.safetensors" },
  { "slot": "vae", "path": "/models/ae.safetensors" }
]
```

DMS-020 uses a separate command for adapter-aware work
([ADR-033](../decisions/0033-lora-integration.md)). A `ready` event may
advertise `capabilities: ["lora_v1"]`; an absent capability is treated as
unsupported, while ordinary `generate` remains compatible with older workers.
The capability indicates protocol support, not that the configured native
bridge already has the required LoRA ABI; an incompatible bridge fails the
job explicitly.

```json
{
  "type": "generate_with_loras",
  "generation": {
    "type": "generate",
    "job_id": "job-1",
    "model_path": "/models/model.safetensors",
    "output_path": "/outputs/image.ppm",
    "prompt": "a red paper kite in a blue sky",
    "width": 512,
    "height": 512,
    "steps": 20,
    "seed": 42,
    "offload_to_cpu": false
  },
  "loras": [
    { "path": "/models/adapter.safetensors", "sha256": "<64 hex characters>", "weight": 1.0 }
  ]
}
```

`loras` contains one to eight entries with unique paths and SHA-256 identities
and finite weights in `[-2.0, 2.0]`. The worker validates the command, hashes
the files, and checks their bounded headers before calling the bridge. The
desktop also snapshots and rechecks the base and component identities for
adapter-aware jobs. A text-only, no-adapter job uses the original command,
including an edited re-run whose recorded v2 list is empty. Adapter jobs cannot
use base-only measured fit or offload profiles.

DMS-063 adds the distinct `generate_with_image` command for image-to-image,
negotiated via `image_to_image_v1`. Combining a source and adapters requires
`generate_with_image_and_loras`, negotiated via `image_to_image_lora_v1` as
well as the individual image and LoRA capabilities
([ADR-035](../decisions/0035-lora-image-to-image.md)). It contains one nested
ordinary `generate` command, one `image`, and the same nonempty `loras` list:

```json
{
  "type": "generate_with_image_and_loras",
  "generation": {
    "type": "generate",
    "job_id": "job-1",
    "model_path": "/models/model.safetensors",
    "output_path": "/outputs/image.ppm",
    "prompt": "a red paper kite in a blue sky",
    "width": 512,
    "height": 512,
    "steps": 20,
    "seed": 42,
    "offload_to_cpu": false
  },
  "image": {
    "path": "/app-data/sources/<sha256>.png",
    "sha256": "<64 hex characters>",
    "strength": 0.25
  },
  "loras": [
    { "path": "/models/adapter.safetensors", "sha256": "<64 hex characters>", "weight": 1.0 }
  ]
}
```

The image-only command has the same `generation` and `image` fields without
`loras`. The image filename must be its SHA-256 plus `.png`; the worker
rechecks the checksum and decodes an opaque PNG no larger than 64 MiB or 16
Mi pixels. The desktop preserves existing PNGs and normalizes selected JPEGs
and BMPs before this boundary ([ADR-036](../decisions/0036-reference-image-formats.md)).
Workers with the 64 MiB bound advertise `image_to_image_large_source_v1`.
Without that flag, the supervisor permits retained PNGs up to the original
16 MiB limit but rejects larger ones with `source_image_worker_too_old` before
dispatch, for both image commands. The source limit applies to the retained
PNG, not the original JPEG/BMP size. Strength must be finite and in
`[0.05, 1.0]`. Image jobs cannot
use measured base-only fit or offload profiles. A combined job additionally
requires the native bridge's `dms_sd_generate_with_image_and_loras` export;
missing capability or ABI support fails explicitly. If a re-run explicitly
removes every adapter, it uses `generate_with_image`, not the combined command,
while preserving the empty recorded selection in its metadata.

DMS-085 adds a separate `generate_with_reference` command, negotiated via
`reference_image_v1`. Its `image` contains a content-addressed PNG `path` and
`sha256`, but no strength; the worker applies the same bounded opaque-source
validation before passing the reference separately to
`dms_sd_generate_with_reference_v1`. It does not combine with masks or LoRAs.
This is worker groundwork, not a desktop editing workflow.

DMS-064 adds `generate_with_mask` and the distinct
`generate_with_mask_and_loras` command. The latter contains a nested
`generate`, an `image`, a `mask`, and a nonempty `loras` list:

```json
{
  "type": "generate_with_mask_and_loras",
  "generation": {
    "type": "generate",
    "job_id": "job-1",
    "model_path": "/models/model.safetensors",
    "output_path": "/outputs/image.ppm",
    "prompt": "a red paper kite",
    "width": 512,
    "height": 512,
    "steps": 20,
    "seed": 42,
    "offload_to_cpu": false
  },
  "image": {
    "path": "/app-data/sources/<sha256>.png",
    "sha256": "<64 hex characters>",
    "strength": 0.75
  },
  "mask": {
    "path": "/app-data/masks/<sha256>.png",
    "sha256": "<64 hex characters>",
    "feather": 12,
    "placement": "inside"
  },
  "loras": [
    { "path": "/models/adapter.safetensors", "sha256": "<64 hex characters>", "weight": 1.0 }
  ]
}
```

Masked adapter requests require `inpainting_lora_v1`, `inpainting_v1`,
`image_to_image_v1`, and `lora_v1`, plus the native bridge export
`dms_sd_generate_with_mask_and_loras_v1`. Around-mask and Fill from
surroundings additionally require `inpainting_region_v1` and
`inpainting_fill_v1`, respectively. Missing capabilities or bridge exports
fail explicitly; an older component cannot silently ignore the mask or
adapter. The worker independently validates source, mask and adapter
identities and checks the selected adapter was applied. A recorded explicit
empty adapter list uses `generate_with_mask`, but remains explicit in v8 PNG
metadata. See [ADR-037](../decisions/0037-mask-based-inpainting.md).

Events for a generation use that request ID and include:

- `stage`: `job_id` and `stage`. The worker sends `loading_model` only when it
  creates a context, then `preparing` before the native generate call. Older
  workers send none; the desktop adds `checking_model` while it hashes files.
- `progress`: `job_id`, sampling `step`, and the runtime's effective
  `total_steps`. The initial sampling update can be step zero; with a source
  image, the effective total can be less than the requested step count.
  Model loading and decoding/tiling do not produce sampling updates.
- `preview`: `job_id`, `step`, and `total_steps`, only when the request set
  `preview_path`. An unrequested preview is a protocol error.
- `completed`: `job_id` and `output_path`.
- `failed`: `job_id`, stable error `code`, and human-readable `message`.
  The worker reports `out_of_memory` only when the native runtime explicitly
  reports a recognized allocation failure; other inference failures use their
  own code. `offload_to_cpu` is an additive optional generation field and
  defaults to `false` for older v1 requests.
- `resident`: `models`, the resident contexts most recently used first. Each
  has the `model_path` or `components` it was loaded from and
  `offload_to_cpu`. A worker advertising `residency_v1` sends it before
  `completed`.

The current worker requires the native bridge to export
`dms_sd_sampling_progress_v1()` returning `1`; an older bridge fails with
`bridge_incompatible` and rebuild guidance rather than reporting non-sampling
progress as steps. This is a bridge ABI requirement, not a new protocol
capability. Older v1 workers remain protocol-compatible but do not guarantee
sampling-only progress.

A `residency_v1` worker also accepts `unload_model` with one `model` from a
`resident` event, and `set_resident_limit` with `max_models` from 1 to 3.
Each replies with a `resident` event for its own request ID. The optional
`--max-resident N` argument sets the starting limit; older workers ignore it.
The supervisor sends these commands only while no generation runs. Without
the capability, unloading stops the worker instead.

The worker also accepts a `shutdown` command. Cancellation is a supervisor
operation rather than a worker command: it terminates the isolated worker
process, freeing the resident model before the next job starts. A request
timeout, worker exit, malformed event, backend mismatch, or inference failure
likewise tears down the worker. When the exact standard profile fits, the
supervisor may retry a generation once with CPU parameter offload after an
explicit `out_of_memory` failure and only when that exact offload profile also
fits. If standard mode is measured not to fit but offload mode does, it starts
with offload rather than attempting the known-insufficient mode. Both paths use
a fresh worker and model context with `params_backend: "*=cpu"`; arbitrary
failures are not retried. Jobs are serialized per worker. The worker reuses a
resident context for jobs with the same model files, backend, and offload
setting. Every context is created for runtime LoRAs, so it serves any adapter
selection and weights, including none. On Metal it keeps up to two contexts
(or the user's limit of one to three) in least-recently-used order while
available memory stays above a gate; CUDA and CPU-offload jobs keep one. See
[ADR-039](../decisions/0039-resident-context-reuse.md).
After the configured idle TTL, the supervisor terminates the worker process to
release model memory.

Backend selection is explicit and has no fallback: Metal on macOS and CUDA on
Windows. Other platforms and unknown backend names are rejected. Hardware
detection, fit estimates, and measured OOM offload profiles are specified by
DMS-010. The production profile registry remains empty until its native
measurements are reviewed; unmeasured configurations do not enable offload.
The internal token binds the hardware identity and exact recipe,
quantization, and resolution query; the supervisor rejects a token that does
not match the generation request.

The worker executable dynamically loads the locally built bridge for development.
The supervisor accepts only a configured executable and bridge path; a
frontend-provided command or executable path is never accepted. This ticket
does not implement signed artifact publishing, first-run downloads, or artifact
verification. Those remain DMS-030 work; the current local build is not a
distributable or verified release artifact.
