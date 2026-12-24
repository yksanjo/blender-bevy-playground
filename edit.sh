#!/bin/sh
# Opens a game's level in Blender with export-on-save switched on.
# Usage: ./edit.sh [islands|siege|race|fps]
set -e
cd "$(dirname "$0")"
BLENDER="${BLENDER:-/Applications/Blender.app/Contents/MacOS/Blender}"
LEVEL="art/${1:-islands}.blend"
[ -f "$LEVEL" ] || { echo "No $LEVEL. Available:"; ls art/*.blend; exit 1; } >&2
exec "$BLENDER" "$LEVEL" --python tools/live_export.py
