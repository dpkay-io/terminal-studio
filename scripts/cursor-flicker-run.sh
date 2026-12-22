#!/usr/bin/env bash
# Looks for the cursor flicker of issue #76: the app on several virtual X
# displays (Xvfb + openbox) at once, each holding the pointer still on a
# grid over one band of a region of the window
# (scripts/cursor-flicker-probe.py).
#
#   scripts/cursor-flicker-run.sh <binary> [app args, e.g. --renderer=glow]
#
# Settings (environment):
#   REGION="x0 x1 y0 y1 step"  window points to scan (default: the left
#                              sidebar's top, where #76 was seen)
#   BANDS=4                    displays, each scanning a band of REGION's rows
#   DWELL=1.5                  seconds the pointer stays at each point (longer
#                              than egui's 0.5 s tooltip delay)
#   TWO_MONITORS=1             a 1920x1080 and a 3840x2160 screen side by side
#                              (Xinerama), as in the report
#   WINDOW_AT="x,y"            move the window there once shown (e.g. "-200,-60":
#                              partly outside the screens, as in the report)
#   STARTUP_ID=1               launched like an app-menu entry (a startup
#                              notification id set)
#
# Needs xvfb, openbox, xdotool, python3-xlib. Exits 1 if any point flickered.
# Stops only the processes it started; each app gets its own scratch HOME.
set -uo pipefail

BINARY=$(realpath "${1:?usage: $0 <binary> [app args]}")
shift
APP_ARGS=("$@")
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d)
read -r X0 X1 Y0 Y1 STEP <<<"${REGION:-0 312 28 292 24}"
BANDS=${BANDS:-4}
DWELL=${DWELL:-1.5}
# The first display number used; one more per band.
FIRST_DISPLAY=91
# How long to wait for the app's window before giving up.
WINDOW_WAIT_S=60
# Time for the window manager to place the window after a move.
MOVE_SETTLE_S=1

if [ "${TWO_MONITORS:-0}" = 1 ]; then
  SCREENS=(+xinerama -screen 0 1920x1080x24 -screen 1 3840x2160x24)
else
  SCREENS=(-screen 0 1920x1080x24)
fi

PIDS=()
cleanup() {
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
}
trap cleanup EXIT

scan() {
  local n=$1 y0=$2 y1=$3
  local out="$WORK/display-$n"
  # Runs in its own background subshell: it stops what it started itself.
  PIDS=()
  trap cleanup EXIT
  mkdir -p "$out/home"
  Xvfb ":$n" "${SCREENS[@]}" -nolisten tcp >"$out/xvfb.log" 2>&1 &
  PIDS+=($!)
  sleep 1
  DISPLAY=":$n" openbox >"$out/openbox.log" 2>&1 &
  PIDS+=($!)
  sleep 1
  local startup=()
  if [ "${STARTUP_ID:-0}" = 1 ]; then
    startup=(DESKTOP_STARTUP_ID="terminal-studio-probe-${n}_TIME$(date +%s)")
  fi
  env -u WAYLAND_DISPLAY DISPLAY=":$n" HOME="$out/home" XDG_CONFIG_HOME="$out/home/.config" \
    "${startup[@]}" "$BINARY" --no-singleton "${APP_ARGS[@]}" >"$out/app.log" 2>&1 &
  local app=$!
  PIDS+=($app)
  local win
  win=$(DISPLAY=":$n" timeout "$WINDOW_WAIT_S" xdotool search --sync --onlyvisible --pid "$app" | head -1)
  if [ -z "$win" ]; then
    echo "display :$n: no window within ${WINDOW_WAIT_S}s" >"$out/probe.log"
    return 2
  fi
  if [ -n "${WINDOW_AT:-}" ]; then
    DISPLAY=":$n" xdotool windowmove "$win" "${WINDOW_AT%,*}" "${WINDOW_AT#*,}"
    sleep "$MOVE_SETTLE_S"
  fi
  DISPLAY=":$n" xdotool getwindowgeometry "$win" >"$out/geometry.txt"
  DISPLAY=":$n" python3 "$HERE/cursor-flicker-probe.py" --window "$win" \
    --x0 "$X0" --x1 "$X1" --y0 "$y0" --y1 "$y1" --step "$STEP" --dwell "$DWELL" \
    >"$out/probe.log" 2>&1
}

# Split REGION's rows into BANDS bands of whole grid rows.
ROWS=$(( (Y1 - Y0) / STEP + 1 ))
PER_BAND=$(( (ROWS + BANDS - 1) / BANDS ))
JOBS=()
DISPLAYS=()
for ((band = 0; band < BANDS; band++)); do
  first=$(( band * PER_BAND ))
  [ "$first" -ge "$ROWS" ] && break
  last=$(( first + PER_BAND - 1 ))
  [ "$last" -ge "$ROWS" ] && last=$(( ROWS - 1 ))
  n=$(( FIRST_DISPLAY + band ))
  scan "$n" $(( Y0 + first * STEP )) $(( Y0 + last * STEP )) &
  JOBS+=($!)
  DISPLAYS+=("$n")
done
STATUS=0
for job in "${JOBS[@]}"; do
  wait "$job" || STATUS=1
done

echo "scenario: two_monitors=${TWO_MONITORS:-0} window_at=${WINDOW_AT:-} startup_id=${STARTUP_ID:-0} dwell=${DWELL}s args=${APP_ARGS[*]:-}"
for n in "${DISPLAYS[@]}"; do
  echo "=== display :$n"
  cat "$WORK/display-$n/geometry.txt" 2>/dev/null
  cat "$WORK/display-$n/probe.log"
  grep -iE "panic|error" "$WORK/display-$n/app.log" | head -5
done
echo "logs: $WORK"
exit $STATUS
