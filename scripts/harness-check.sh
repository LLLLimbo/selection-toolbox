#!/usr/bin/env sh
# Cross-platform POSIX wrapper for selection-toolbox verification harness.
# Usage:
#   ./scripts/harness-check.sh [fast|full] [--strict] [--allow-skill-drift] [--skip-rust] [--skip-frontend]
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec node "$SCRIPT_DIR/harness.mjs" "$@"
