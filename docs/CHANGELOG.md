# DM Studio — Changelog

> Chronological log of what changed in this repo and *why*. The "why" matters more than the "what" — the diff already shows the what.
>
> Update at the end of every session. Newest entries at the top.

---

## 2026-10-25 — DMS-001 first-release product boundary

**What changed**: Recorded the owner's approval of the first user, image workflow, and exclusions in vision §5.5 and the requirements. Selected SD 1.5, SDXL, and FLUX.1 as initial candidate families, subject to runtime and hardware validation. Deferred LoRA application to DMS-020; supported detection should identify LoRA inputs without loading them as standalone models. Updated agent context and ticket acceptance criteria; DMS-001 remains in progress pending documentation review and commit. Clarified recipes and proposed shared multi-family services in vision §7–8 without selecting an implementation structure.

**Why**: Establish a bounded target for feasibility research, resolver fixtures, and recipes without promising universal checkpoint support or prematurely selecting a stack.

**What was rejected**: Including LoRA application in the first release. Broader model-family coverage is not an initial commitment.

**What's next**: Review and commit these documentation changes; then DMS-002 evaluates zig-ai against the approved boundary. Hardware/platform support, success thresholds, and stack selection remain separate decisions.

---

## 2026-10-25 — ai-sdlc-bootstrap scaffold

**What changed**: Bootstrapped the AI-driven SDLC workflow on this repo via the `ai-sdlc-bootstrap` skill. Added agent-config layer (CLAUDE.md, AGENTS.md, GEMINI.md, .cursor/rules/dm-studio.mdc), `docs/agents/` triad, `CONTRIBUTING.md`, `docs/issues.md`, ADR template, language-neutral whitespace check (`make check`), and CI workflow.

**Why**: This project will be developed by humans + multiple AI agents across many sessions. Without the agent-config layer and a strict plan/review/commit-approval workflow, every session would start from zero. The scaffold installs the contract.

**What was rejected**: *(none — first scaffold)*

**What's next**: Begin Phase 1 work as tracked in `docs/issues.md`.

---

*Add new entries above this line. Format: `## YYYY-MM-DD — Short title`, followed by `What / Why / Rejected / Next` sub-headings.*
