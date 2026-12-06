# ADR-040: Reusable Generation Setups with Exact-Stack Compatibility

**Date**: 2026-11-18
**Status**: Accepted; owner closed DMS-086 with detailed walkthrough and broader curation evidence unreported
**Decider**: Owner-approved DMS-086 implementation plan

## Context

Bundled recipes already bind pinned files, settings and optional LoRAs.
Recognized complete checkpoints use family settings. Neither flow provides
editable, persistent named configurations. Catalog categories and detected
family names are insufficient evidence that arbitrary companions or adapters
work together. ADR-023's bundled recipe trust boundary must remain intact.

## Decision

Store custom setup configurations in SQLite schema 18, separately from bundled
recipes. A setup has a random stable identity and increasing optimistic revision,
a name, a pinned bundled recipe or family profile, checksum/role associations,
bounded generation defaults, weighted LoRAs and named test prompts. Updates and
deletion reject stale revisions. Cloning creates a separate configuration,
never another copy of model weights. Deletion affects configuration only.

Owner-approved review refinement (2026-11-29): optional plain-text subtitle
(up to 160 characters) and description (up to 2,000 characters) are part of the
custom configuration. Missing fields deserialize as empty strings, preserving
schema-18 configurations without a new database migration. Clones preserve
metadata; metadata edits use the same optimistic revisions as file/default
edits. Bundled recipe files and their trust locks are not changed.

Custom setups cannot supply recipe YAML, arbitrary URLs, detection rules,
runtime flags, bounds or executable content. Bundled profiles remain the source
of runtime constraints. Family-based standalone checkpoints require detected,
supported architecture/variant evidence. Multi-file companions must match the
exact pinned role identities of a trusted bundled recipe. Optional LoRAs must
be declared by a bundled recipe with the same complete base stack. Unknown
matches are unavailable, not accepted on family labels or filename guesses.
The existing explicitly reviewed, less restrictive direct-file LoRA workflow
remains available separately.

Setup readiness and editor choices use registered-file presence and expected
size without hashing model weights. Generation verifies component checksums
before loading them, using the existing verification cache and file stamps.
Missing or conflicting required slots can be saved as drafts but cannot run.
A base change retains companions and adapters for explicit review rather than
silently replacing them. Component choices only offer present matches admitted
by trusted-stack checks; current presence is checked by registered size, with
exact checksums verified before generation. Missing bundled components link
to the existing Models download review and confirmation flow; downloads are
never automatic.

Create lists custom configurations as setups alongside immutable bundled
setups and complete standalone checkpoints. Saving is explicit in Manage
setups in Models, My models, through each setup preview; New setup lives in
the Setups header. Create selects and runs setups, and its model-name link
opens the matching Models preview rather than an editor. Confirmed Clone actions
live on bundled/custom rows, and confirmed Delete actions only on custom rows.
Cancel performs no write. The editor has a right-side Save-only CTA.
Previews include a header Manage action, direct purpose descriptions without
a redundant visible heading, and
clickable positive/negative prompt rows plus Create before required files.
Bundled presentation copy is keyed to existing recipe IDs and grounded in
their configuration/provenance, without new quality claims or recipe-lock edits.
Bundled copies inherit this editable subtitle/description; existing custom
notes remain authoritative.
Create overrides do not write saved defaults. An edited or deleted selected
configuration requires explicit reselection, not fallback to another model.
The existing Advanced reset restores a custom setup's saved generation settings
and LoRA weights; there is no duplicate Use saved defaults button. Its existing
negative-prompt clearing/random-seed behavior is unchanged. Transient completion
notices use the app-wide toasts in ADR-041; blocking errors remain inline.
Quick trials require
a saved unchanged configuration, and enqueue ordinary text-to-image jobs.
Image-to-image sources, masks and seeds remain per-generation inputs.

Generation model IDs include the custom revision, so stale forms cannot
silently run a newly edited file stack. Jobs already snapshot all resolved
components, adapter weights and effective settings by value. Portable PNG
metadata retains the stable settings identity and revision. Gallery keeps
recorded settings when an exact component set is available; otherwise its
existing explicit replacement warnings and blocking checks apply. No worker
protocol or PNG metadata schema change is necessary.

The catalog multi-select is discovery, not compatibility validation. CivitAI
supports native Checkpoint, VAE and LoRA categories; diffusion weights and
text encoders have no corresponding supported category in this integration.
Hugging Face discovery combines explicit category tags with bounded config/
SafeTensors header inspection. Unknown categories may be omitted. Provider
limitations remain accessible through a hover/focus/click info icon and offline
Help rather than a permanently expanded block or silently broadened search.

## Rationale

Separating editable configurations from trusted profiles preserves the recipe
lock and runtime bounds while supporting persistent customization. Exact-stack
allowlisting is conservative: fewer files are selectable, but a plausible
family name cannot authorize an unverified companion or adapter combination.
Existing job and image snapshots already preserve reproducibility.

## Alternatives rejected

- **Store edited recipes in the bundled recipe registry**: confuses custom
  provenance with the trusted, immutable bundled index.
- **Allow all files with a matching family**: does not establish component,
  variant or adapter compatibility.
- **Silently fix stacks after a base swap**: changes the user's reviewed file
  choices without consent.
- **Copy model files when cloning**: wastes storage and breaks shared identity.
- **Claim new best-in-class curated selections without measurements**: neither
  catalog popularity nor metadata is native quality/performance evidence.

## Consequences

Schema 18 is a one-way migration. Back up app data before testing a downgrade.
Existing files and bundled setups need no destructive migration; direct-file
generation remains available. Older or unavailable profile revisions need an
explicit current-base selection rather than automatic substitution.

The editor intentionally does not make arbitrary downloaded encoders, VAEs
or LoRAs selectable. Expanding verified combinations requires reviewed
artifact/structural evidence and native validation. Existing curated files,
licenses, access restrictions and evidence remain unchanged. The owner closed
DMS-086 with the existing choices; detailed native walkthrough results and
broader comparative per-family curation evidence were not reported as complete.
DMS-085 adds new families separately and must extend this contract for any new
required roles, not bypass it. DMS-044/049/050/066 remain open for their
remaining scope; DMS-019 still owns remote recipe trust.

Owner-approved refinement (2026-12-06): setup display uses the shared
size-checked local inventory rather than re-hashing each custom setup's
multi-gigabyte weights. Same-size file edits may remain marked present in the
setup preview; generation-time checksum verification still rejects changed
content before it is loaded.
