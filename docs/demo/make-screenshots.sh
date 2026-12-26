#!/usr/bin/env bash
# Regenerate the book's screenshots from made-up demo data.
#
#   docs/demo/make-screenshots.sh            # uses `tomatui` on PATH
#   TOMATUI_BIN=target/release/tomatui docs/demo/make-screenshots.sh
#
# Needs: python3, vhs (which needs ttyd + ffmpeg). Never touches your real
# database or a TUI you have running: the demo uses its own database and
# its own IPC socket.
#
# "Today" in the shots is whatever today is where you run it, so run it in
# the daytime, or borrow one: TZ=Asia/Tokyo docs/demo/make-screenshots.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
# A fixed, short path: it shows up in the Settings screenshot.
work=/tmp/tomatui-demo
rm -rf "$work" && mkdir -p "$work"
trap 'rm -rf "$work"' EXIT

bin="${TOMATUI_BIN:-tomatui}"
bindir="$(cd "$(dirname "$(command -v "$bin")")" && pwd)"

export DEMO_DB="$work/tomatui.db"
export TOMATUI_SOCK="$work/demo.sock"
export TOMATUI_NO_HOOKS=1
export PATH="$bindir:$PATH"

python3 docs/demo/seed.py "$DEMO_DB" --bin "$bin"
mkdir -p docs/src/images
vhs docs/demo/screenshots.tape
echo "screenshots written to docs/src/images/"
