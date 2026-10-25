.PHONY: check setup-hooks help

help:
	@echo "Available targets: check, setup-hooks"

# Stack and test framework are pending; expand this gate before product code.
check:
	git show --check --format= HEAD
	git diff --check --cached
	git diff --check

# ── Hook installation ─────────────────────────────────────────────────────────

setup-hooks:
	bash scripts/setup-hooks.sh
