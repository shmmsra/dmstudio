# ADR-036: Reference Image Formats and Retained Sources

**Date**: 2026-11-08
**Status**: Accepted; native owner walkthrough pending
**Decider**: Shivam Mishra + Copilot (owner-approved DMS-063 follow-up)

## Context

Image-to-image originally accepted only opaque PNGs up to 16 MiB. The owner
requested other common reference-image formats and approved JPEG/JPG and BMP,
with a 64 MiB limit for both the selected file and retained source. Existing
outputs and older workers must continue to identify and use retained PNGs
without silently dropping a source or changing its identity.

## Decision

Detect PNG, JPEG, and BMP from their content, not their filename. Accept only
opaque images of at most 16 Mi pixels (16,777,216 pixels); reject encoded
selected files or retained PNGs over 64 MiB. Preserve accepted PNG bytes and
their SHA-256 identity unchanged. Decode JPEG and BMP into opaque RGB PNG,
applying JPEG EXIF orientation before retaining the image. Keep the original file
untouched; the normalized PNG contains no original EXIF, ICC, or other source
metadata. Preview, generation, Gallery, and re-runs use the SHA-256 of that
retained PNG. Generated-image metadata still records only the retained source
identity and strength, not the original path or source pixels.

Use the locked `image` crate with only JPEG and BMP codecs, plus the locked
`jpeg-decoder` crate to reject missing end markers and other decoder-detected
JPEG errors before conversion. This does not guarantee detection of every
malformed scan. Bound the file read, dimensions, decoded output and retained
PNG writing. The `image` decoder's allocation limit is best-effort; pixel
limits also bound image dimensions and decoded output before allocation.
Validate 16-bit PNG alpha at full precision before downconverting colors for
the worker.

Workers accepting retained PNGs larger than 16 MiB advertise the additive
`image_to_image_large_source_v1` capability. A worker without it still receives
sources up to 16 MiB; a larger source fails with rebuild/reinstall guidance
before either image-only or combined image-and-LoRA dispatch. No metadata
schema, existing command shape, or native bridge ABI changes.

## Rationale

Normalization keeps the worker and Gallery contract PNG-only while accepting
common local source files. Preserving PNG bytes avoids invalidating older
content-addressed references. Capability negotiation lets an updated desktop
use an older worker within its original limit without asking it to process a
larger image it cannot handle. The validation pass rejects ordinary truncated
JPEGs that the permissive `image` JPEG decoder otherwise accepts.

## Alternatives rejected

- **Require users to convert every JPEG/BMP externally**: inconvenient and
  inconsistent with selecting common local images.
- **Send JPEG/BMP directly to workers**: changes the runtime contract and
  risks older workers interpreting formats differently.
- **Normalize existing PNGs**: changes their hashes and breaks existing
  Gallery references.
- **Accept larger sources on old workers**: their 16 MiB decoder limit would
  make requests fail after dispatch without the intended recovery guidance.
- **Add GIF or TIFF**: animation and multipage selection need separate UX and
  behavior decisions. WebP, HEIC/HEIF, and AVIF also remain unsupported.

## Consequences

JPEG color profiles are not color-managed; wide-gamut inputs may look different
from color-managed viewers. Normalization can increase stored size and consume
substantial temporary memory, and validating then decoding JPEGs adds processing
time. PNG previews still move encoded bytes through the existing desktop IPC,
which can amplify temporary memory use for large images. The limit is a bound,
not a guarantee that every supported device has enough memory.

Native evidence is limited to the tested inputs and macOS/Metal app path; the
owner desktop walkthrough remains pending. Other platform and model-family
boundaries remain unchanged. The retained-source and Gallery downgrade
constraints in ADRs 021, 034, and 035 continue to apply.
