#!/usr/bin/env bash
set -euo pipefail
exec ./solara-server --config-dir . "$@"
