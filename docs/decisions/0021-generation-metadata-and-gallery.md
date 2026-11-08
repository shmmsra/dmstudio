# ADR-021: Generation Metadata in Saved PNGs and a File-Backed Gallery

**Date**: 2026-10-31
**Status**: Accepted; re-run substitution amended by [ADR-028](0028-gallery-rerun-fallback.md) (2026-11-02); listing/storage amended by [ADR-032](0032-sqlite-gallery-index.md) (2026-11-05)
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-027 plan and decisions, 2026-10-31)

**DMS-020 amendment**: [ADR-033](0033-lora-integration.md) adds PNG metadata
v2 for adapter-aware text-to-image jobs, including an explicit empty list after
removal. Ordinary text-to-image outputs without adapters remain v1. Older
readers must treat v2 as unsupported rather than re-running without adapters.

**DMS-063 amendment**: Image-to-image outputs without an adapter selection use
v3 to record the retained source checksum and strength. Combined image and
adapter selections use v4, including an explicit empty adapter list after an
edited re-run. See [ADR-034](0034-family-gated-image-to-image.md) and
[ADR-035](0035-lora-image-to-image.md) for the current gate and downgrade-safe
index behavior. [ADR-036](0036-reference-image-formats.md) adds JPEG/BMP
selection while keeping the retained PNG identity and metadata schema.

## Context

DMS-026 saved each finished image as a plain PNG under the app data `outputs/`
directory and kept jobs only in memory, so after a restart nothing recorded how
an image was made. FR-15 asks for a gallery with full generation metadata
embedded in the output and a "re-run with these settings" action. DMS-043 made
each job record the model file checksum and the setup or family settings
revision for this purpose. The pinned runtime does not report its own version
through the worker protocol.

## Decision

1. **Original file-backed listing (amended by ADR-032).** The gallery originally listed `outputs/*.png`
   (ignoring `.partial` files, other names, folders, and links) and reads only
   the chunks before the image data. There is no registry table or migration,
   so images stay self-describing when copied elsewhere and the gallery cannot
   disagree with the files. ADR-032 now serves routine listings from a SQLite
   filename/metadata index with one-time import, app-managed updates, and
   explicit folder synchronization. PNGs still retain all embedded metadata;
   no image bytes are stored in SQLite.
2. **Versioned metadata chunk.** Each new image has an uncompressed iTXt chunk
   with keyword `dmstudio` containing JSON `{schema: "dmstudio.generation",
   version: 1, ...}`: app name and version, creation time, job id, model
   display name, architecture, and component list (`checkpoint` + SHA-256),
   settings source (`setup`/`family`, id, revision), prompt, negative prompt,
   size, steps, CFG, sampler, scheduler, seed, and runtime
   (`stable-diffusion.cpp`, version, backend, bridge SHA-256).
3. **Runtime identity without a protocol change.** The runtime version is the
   commit this repository pins (`PINNED_RUNTIME_VERSION`; a test requires every
   verified bundled setup and family card to name it, and `make native` refuses
   other commits). The digest of the bridge library that ran the job identifies
   the actual binary, cached by file size and modification time.
4. **Interoperability.** An Automatic1111-style `parameters` chunk (tEXt when
   Latin-1, otherwise iTXt) is also written so other tools can show the prompt
   and settings. DM Studio never reads it back.
5. **Original re-run policy (amended by ADR-028).** A backend check matched the recorded model only
   by checksum among models ready now, preferring the recorded settings source.
   A missing model, an unknown sampler or scheduler, or a recorded value outside
   the current allowed ranges blocks re-run with the specific reason. A changed
   setup or family revision, a different settings source for the same file, or
   a different runtime version, backend, or bridge build is explained but
   allowed; the image's own values are reused, not new defaults. Re-run opens
   Create pre-filled (model, prompts, settings, fixed seed); the user selects
   Generate (owner decision). ADR-028 now permits a warned replacement and
   replacement defaults when the exact recorded file set is unavailable.
6. **Older or unreadable images.** Images without the chunk (saved before
   DMS-027), with an unknown schema or version, or with damaged metadata are
   still shown, with an explanation and no re-run.
7. **Delete.** The gallery offers permanent deletion of a saved image after an
   in-app confirmation (owner decision). Names must be plain file names directly
   inside `outputs/`; links are never followed. The OS Trash is not used, to
   avoid a new dependency.

## Rationale

PNG text chunks are the conventional, portable place for generation settings
and need no new storage. A versioned JSON chunk keeps DM Studio's reader strict
and evolvable while the A1111 summary serves other tools. Recording the pinned
commit plus the bridge digest is honest about what is known without changing
the bridge or worker protocol. Matching only by checksum avoids silently making
a different image from the same prompt.

## Alternatives rejected

- **A registry table of outputs**: needs a migration and can drift from the
  files; listing a few hundred PNG headers is fast enough.
- **Bridge-reported runtime version**: requires a bridge and protocol change for
  information the pinned build already provides.
- **Immediate re-run**: owner chose pre-filling Create so settings are visible
  and editable first.
- **Matching models by name or architecture**: would substitute a different
  file without saying so.
- **Moving deleted images to the OS Trash**: needs a new dependency; deletion
  is confirmed in the app instead.

## Consequences

- New images are reproducible records on their own; DM Studio images copied to
  another machine keep their settings.
- Images made before DMS-027 cannot be re-run.
- Thumbnails are full PNGs loaded over IPC on demand, 48 at a time; very large
  galleries may need a thumbnail cache later.
- A bridge built from a modified source with the same pinned commit is
  distinguished only by its digest.
