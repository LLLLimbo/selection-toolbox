#!/usr/bin/env bash
set -euo pipefail
MODE="${1:-fast}"
shift || true
exec cargo xtask harness "$MODE" "$@"
