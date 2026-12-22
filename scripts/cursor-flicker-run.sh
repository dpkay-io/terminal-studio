#!/usr/bin/env bash
# Looks for the cursor flicker of issue #76: the app on three virtual X
# displays (Xvfb + openbox) at once, each holding the pointer still on a
# grid over one part of the window (scripts/cursor-flicker-probe.py).
#
#   scripts/cursor-flicker-run.sh <binary> [app args, e.g. --renderer=glow]
#
# Needs xvfb, openbox, xdotool, python3-xlib. Exits 1 if any point flickered.
# Stops only the processes it started; each app gets its own scratch HOME.
set -uo pipefail

BINARY=$(realpath "${1:?usage: $0 <binary> [app args]}")
shift
APP_ARGS=("$@")
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d)
# How long to wait for the app's window before giving up.
WINDOW_WAIT_S=60
# Regions as "display x0 x1 y0 y1 step": the left sidebar's top closely
# (where #76 was seen), then the whole window more coarsely.
REGIONS=(
  "91 0 320 28 300 20"
  "92 0 1279 0 399 48"
  "93 0 1279 400 799 48"
)

PIDS=()
cleanup() {
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
}
trap cleanup EXIT

scan() {
  local n=$1 x0=$2 x1=$3 y0=$4 y1=$5 step=$6
  local out="$WORK/display-$n"
  # Runs in its own background subshell: it stops what it started itself.
  PIDS=()
  trap cleanup EXIT
  mkdir -p "$out/home"
  Xvfb ":$n" -screen 0 1920x1080x24 -nolisten tcp >"$out/xvfb.log" 2>&1 &
  PIDS+=($!)
  sleep 1
  DISPLAY=":$n" openbox >"$out/openbox.log" 2>&1 &
  PIDS+=($!)
  sleep 1
  env -u WAYLAND_DISPLAY DISPLAY=":$n" HOME="$out/home" XDG_CONFIG_HOME="$out/home/.config" \
    "$BINARY" --no-singleton "${APP_ARGS[@]}" >"$out/app.log" 2>&1 &
  local app=$!
  PIDS+=($app)
  local win
  win=$(DISPLAY=":$n" timeout "$WINDOW_WAIT_S" xdotool search --sync --onlyvisible --pid "$app" | head -1)
  if [ -z "$win" ]; then
    echo "display :$n: no window within ${WINDOW_WAIT_S}s" >"$out/probe.log"
    return 2
  fi
  DISPLAY=":$n" xdotool getwindowgeometry "$win" >"$out/geometry.txt"
  DISPLAY=":$n" python3 "$HERE/cursor-flicker-probe.py" --window "$win" \
    --x0 "$x0" --x1 "$x1" --y0 "$y0" --y1 "$y1" --step "$step" >"$out/probe.log" 2>&1
}

JOBS=()
for region in "${REGIONS[@]}"; do
  # shellcheck disable=SC2086
  scan $region &
  JOBS+=($!)
done
STATUS=0
for job in "${JOBS[@]}"; do
  wait "$job" || STATUS=1
done

for region in "${REGIONS[@]}"; do
  n=${region%% *}
  echo "=== display :$n region ($region)"
  cat "$WORK/display-$n/geometry.txt" 2>/dev/null
  cat "$WORK/display-$n/probe.log"
  grep -iE "panic|error" "$WORK/display-$n/app.log" | head -5
done
echo "logs: $WORK"
exit $STATUS
