#!/usr/bin/env bash
#
# Install the project's pre-commit hook. Run once after cloning: make setup-hooks

set -euo pipefail

if ! REPO_ROOT="$(git rev-parse --show-toplevel 2>/dev/null)"; then
  echo "error: not inside a git repository" >&2
  exit 1
fi

HOOKS_DIR="${REPO_ROOT}/.git/hooks"
PRE_COMMIT="${HOOKS_DIR}/pre-commit"

mkdir -p "${HOOKS_DIR}"
cat > "${PRE_COMMIT}" <<'HOOK'
#!/usr/bin/env bash

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "${REPO_ROOT}"

echo "Running make check (pre-commit)..."
make check
HOOK

chmod +x "${PRE_COMMIT}"
echo "Installed pre-commit hook at ${PRE_COMMIT}"
