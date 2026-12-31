#!/usr/bin/env bash
# Game benchmark harness: the same cube-grid scene on Fabr's exported player and Godot 4
# (Forward+ / Vulkan). Run from the repo root: tools/bench_games.sh [grid] [frames]
# Env: GODOT=/path/to/godot (default `godot`), BENCH_OUT=/tmp/fabr-bench.
set -euo pipefail

GRID="${1:-20x20x25}"
FRAMES="${2:-600}"
GODOT_BIN="${GODOT:-godot}"
OUT="${BENCH_OUT:-/tmp/fabr-bench}"
ROOT="$(pwd)"
# Headless Xvfb by default; BENCH_NO_XVFB=1 runs on the real display (vsync off / mailbox).
if [ "${BENCH_NO_XVFB:-0}" = "1" ]; then
  XVFB=()
  UNSET=()
else
  XVFB=(xvfb-run -a -s '-screen 0 1440x900x24')
  UNSET=(-u WAYLAND_DISPLAY -u DISPLAY)
fi

cargo build -q -p fabr_build
mkdir -p "$OUT"
SCENE="$OUT/scenes/bench-$GRID.ember"
./target/debug/fabr_scene_gen "$SCENE" "$GRID" 1.5

echo "== Fabr (Vulkan player, release) =="
PKG="$OUT/fabr-$GRID"
./target/debug/fabr_build "$SCENE" "$PKG" | tail -2
( cd "$PKG" && env "${UNSET[@]}" \
    FABR_PLAYER_BENCH=1 FABR_PLAYER_BENCH_NOSYNC=1 FABR_PLAYER_BENCH_FRAMES="$FRAMES" \
    "${XVFB[@]}" ./fabr_player 2>&1 | grep -E 'renderer:|BENCH' )

if command -v "$GODOT_BIN" >/dev/null 2>&1; then
  echo "== Godot (Forward+ / Vulkan) =="
  GPROJ="$ROOT/tools/bench_godot"
  GOUT="$OUT/godot-$GRID/FabrBench.x86_64"
  LOG="$OUT/godot-$GRID.log"
  mkdir -p "$(dirname "$GOUT")"
  # Prefer an exported Linux player when export templates are installed; fall back to the editor.
  "$GODOT_BIN" --headless --path "$GPROJ" --import >/dev/null 2>&1 || true
  "$GODOT_BIN" --headless --path "$GPROJ" --export-release "Linux" "$GOUT" >/dev/null 2>&1 || true
  if [ -x "$GOUT" ]; then
    echo "godot build: exported player $(stat -c%s "$GOUT") bytes"
    ( cd "$(dirname "$GOUT")" && env "${UNSET[@]}" BENCH_GRID="$GRID" \
        "${XVFB[@]}" ./FabrBench.x86_64 --rendering-driver vulkan \
        > "$LOG" 2>&1 ) &
  else
    echo "godot build: no export templates, running editor binary"
    ( cd "$GPROJ" && env "${UNSET[@]}" BENCH_GRID="$GRID" \
        "${XVFB[@]}" "$GODOT_BIN" --path . --rendering-driver vulkan \
        > "$LOG" 2>&1 ) &
  fi
  XPID=$!
  MAX=0
  while kill -0 "$XPID" 2>/dev/null; do
    for p in $(pgrep -P "$XPID" 2>/dev/null) $(pgrep -P $(pgrep -P "$XPID" 2>/dev/null) 2>/dev/null); do
      v=$(grep VmRSS "/proc/$p/status" 2>/dev/null | awk '{print $2}' || true)
      if [ -n "${v:-}" ] && [ "$v" -gt "$MAX" ]; then MAX=$v; fi
    done
    sleep 0.05
  done
  wait "$XPID" 2>/dev/null || true
  grep -E 'Vulkan 1|BENCH' "$LOG" || true
  echo "godot max_rss_mb=$((MAX / 1024))"
else
  echo "Godot not found (set GODOT=/path/to/godot); skipping Godot run"
fi
