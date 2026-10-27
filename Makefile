.PHONY: check whitespace rust-check frontend-check setup-hooks help

help:
	@echo "Available targets: check, whitespace, rust-check, frontend-check, setup-hooks"

# Root entry point; npm forwards frontend checks to apps/desktop.
# Keep local checks and CI aligned.
check: whitespace rust-check frontend-check

whitespace:
	git show --check --format= HEAD
	git diff --check --cached
	git diff --check

rust-check:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace --all-targets
	cargo check --workspace

frontend-check:
	npm run format:check
	npm run lint
	npm run typecheck
	npm test
	npm run build

# ── Hook installation ─────────────────────────────────────────────────────────

setup-hooks:
	bash scripts/setup-hooks.sh
