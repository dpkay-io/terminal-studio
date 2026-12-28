#!/usr/bin/env bash
# Start the Linux build on this distribution and check that it stays up.
#
# Usage: scripts/linux-smoke.sh <dir>
#   <dir> holds terminal-studio-linux and terminal-studio-linux-amd64.deb.
# Runs as root inside a fresh distribution container (CI's `smoke` job).
#
# Installs the package the way the README tells users to (apt systems: the
# .deb with apt, nothing recommended, so a missing Depends shows; others: the
# bare binary), then a virtual X server, then starts the app:
#   required: default renderer order, --renderer=glow
#   informative: --renderer=wgpu (no GPU here, so it may fail; glow covers it)
# A run passes when the app is still alive after ALIVE_SECS and no thread
# panicked (the panic hook writes "PANIC" to crash.log). A renderer that
# failed and was replaced by the next one is reported, not failed: that is
# the fallback doing its job.
# Exit 0 = every required run passed.
set -euo pipefail

DIR=${1:?usage: linux-smoke.sh <dir>}
DIR=$(cd "$DIR" && pwd)
DEB="$DIR/terminal-studio-linux-amd64.deb"
BIN="$DIR/terminal-studio-linux"
APP=/usr/bin/terminal-studio
DISPLAY_NUM=99
ALIVE_SECS=10
# How long the virtual screen may take to come up on a busy machine.
SCREEN_WAIT_SECS=60
SCREEN=1280x800x24
# Libraries the window system code opens at run time (dlopen), so neither
# ldd nor the package manager knows the app needs them.
RUNTIME_LIBS=(libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libxcb.so.1
  libxkbcommon.so.0 libxkbcommon-x11.so.0 libwayland-client.so.0
  libwayland-cursor.so.0 libwayland-egl.so.1 libEGL.so.1 libGL.so.1 libvulkan.so.1)

section() { printf '\n==== %s ====\n' "$*"; }

install_app() {
  # shellcheck disable=SC1091
  . /etc/os-release
  section "installing on $PRETTY_NAME"
  if command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y --no-install-recommends "$DEB"
    apt-get install -y --no-install-recommends xvfb libgl1-mesa-dri libegl1 procps
  elif command -v dnf >/dev/null; then
    # No weak dependencies, like apt's --no-install-recommends.
    dnf install -y -q --setopt=install_weak_deps=False --setopt=max_parallel_downloads=10 \
      xorg-x11-server-Xvfb mesa-dri-drivers mesa-libEGL libX11-xcb \
      libXcursor libXi libxkbcommon-x11 procps-ng
    install -m 755 "$BIN" "$APP"
  else
    echo "no apt-get or dnf on this image" >&2
    exit 2
  fi
}

report_libraries() {
  section "run-time libraries"
  local lib
  for lib in "${RUNTIME_LIBS[@]}"; do
    if ldconfig -p | grep -q "^[[:space:]]*$lib "; then
      echo "found    $lib"
    else
      echo "MISSING  $lib"
    fi
  done
  section "glibc"
  ldd --version 2>&1 | sed -n 1p
  ldd "$APP" || true
}

# run_app <label> [args...]: prints the result; returns 0 when it passed.
run_app() {
  local label=$1
  shift
  local home
  home=$(mktemp -d)
  local log="$home/stderr.txt"
  local crash="$home/.config/terminal-studio/crash.log"
  section "run: $label"
  env -u WAYLAND_DISPLAY -u XDG_CONFIG_HOME HOME="$home" DISPLAY=":$DISPLAY_NUM" \
    "$APP" --no-singleton "$@" >"$log" 2>&1 &
  local pid=$!
  sleep "$ALIVE_SECS"
  local verdict=PASS code=running
  if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  else
    wait "$pid" && code=0 || code=$?
    verdict=FAIL
  fi
  if [ -f "$crash" ] && grep -q "PANIC" "$crash"; then
    verdict=FAIL
  fi
  echo "result: $verdict (exit: $code)"
  echo "--- stderr"
  tail -n 40 "$log" || true
  echo "--- crash.log"
  cat "$crash" 2>/dev/null || echo "(none)"
  rm -rf "$home"
  [ "$verdict" = PASS ]
}

install_app
report_libraries

section "starting Xvfb :$DISPLAY_NUM"
# It writes its number to -displayfd once it takes connections.
SCREEN_READY=$(mktemp)
Xvfb ":$DISPLAY_NUM" -displayfd 3 -screen 0 "$SCREEN" -nolisten tcp \
  3>"$SCREEN_READY" >/tmp/xvfb.log 2>&1 &
for ((waited = 0; waited < SCREEN_WAIT_SECS; waited++)); do
  if [ -s "$SCREEN_READY" ] || ! kill -0 $! 2>/dev/null; then break; fi
  sleep 1
done
if [ ! -s "$SCREEN_READY" ]; then
  echo "the virtual screen did not come up (waited $waited s)"
  cat /tmp/xvfb.log
  exit 2
fi

failed=0
run_app "default renderer order" || failed=1
run_app "glow" --renderer=glow || failed=1
run_app "wgpu (informative)" --renderer=wgpu || echo "(wgpu alone failing is not a failure)"

section "summary"
if [ "$failed" = 0 ]; then
  echo "every required run stayed up"
else
  echo "a required run failed"
fi
exit "$failed"
