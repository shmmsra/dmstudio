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
    "seed": 42
  }
}
```

Events for a generation use that request ID and include:

- `progress`: `job_id`, completed `step`, and `total_steps`.
- `completed`: `job_id` and `output_path`.
- `failed`: `job_id`, stable error `code`, and human-readable `message`.

The worker also accepts a `shutdown` command. Cancellation is a supervisor
operation rather than a worker command: it terminates the isolated worker
process, freeing the resident model before the next job starts. A request
timeout, worker exit, malformed event, backend mismatch, or inference failure
likewise tears down the worker; failures are surfaced to the caller and are not
automatically retried. Jobs are serialized per worker. The worker keeps one model resident and
reuses it for subsequent jobs using that model; a different model replaces it.
After the configured idle TTL, the supervisor terminates the worker process to
release model memory.

Backend selection is explicit and has no fallback: Metal on macOS and CUDA on
Windows. Other platforms and unknown backend names are rejected. Hardware
detection, fit estimates, and OOM offload profiles remain in DMS-010; there is
no automatic OOM retry.

The worker executable dynamically loads the locally built bridge for development.
The supervisor accepts only a configured executable and bridge path; a
frontend-provided command or executable path is never accepted. This ticket
does not implement signed artifact publishing, first-run downloads, or artifact
verification. Those remain DMS-030 work; the current local build is not a
distributable or verified release artifact.
