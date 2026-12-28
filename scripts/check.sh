#!/usr/bin/env bash
# What GitHub checks for every pull request, on this computer, before a push.
#
# Usage: scripts/check.sh [here] [linux] [--repeat N]
#   here    this system: formatting, Clippy, unit tests and (where the code has
#           them) the recorded scenarios and the frame benchmark's cases (that
#           they work; no times). On Windows run it in Git Bash.
#   linux   the same on Ubuntu in a container, and Clippy for Windows. Needs a
#           running Docker (macOS: `brew install colima docker`, `colima start
#           --cpu 6 --memory 10`).
#   Neither named: here, and linux too when this is not Linux.
#   --repeat N   plays every scenario N times (1 when left out).
#
# Checks the files as they are, committed or not. What each step printed is in
# target/check/. What was not checked is always named at the end.
# Exit code: 0 every step passed, 1 one failed, 2 one that was asked for could
# not run.
#
# The steps are those of .github/workflows/ci.yml: change both together.
set -uo pipefail

cd "$(dirname "$0")/.." || exit 2
readonly PASS=0 FAILED=1 NOT_RUN=2
readonly WINDOWS_TARGET=x86_64-pc-windows-gnu
readonly LOGS="target/check"
readonly SHOWN_LINES=40
# Tries at fetching the dependencies before it counts as not possible.
readonly FETCH_TRIES=3 FETCH_PAUSE_SECONDS=5

repeat=1
parts=()
while [ $# -gt 0 ]; do
  case "$1" in
    here | linux) parts+=("$1") ;;
    --repeat)
      repeat=${2:-}
      case "$repeat" in '' | *[!0-9]* | 0) echo "--repeat needs a number" >&2; exit "$NOT_RUN" ;; esac
      shift
      ;;
    -h | --help) sed -n '2,/^set /p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown: $1 (see scripts/check.sh --help)" >&2; exit "$NOT_RUN" ;;
  esac
  shift
done

system=$(uname -s)
case "$system" in
  Darwin) here=macOS ;;
  Linux) here=Linux ;;
  MINGW* | MSYS*) here=Windows ;;
  *) here=$system ;;
esac
if [ ${#parts[@]} -eq 0 ]; then
  parts=(here)
  [ "$here" = Linux ] || parts+=(linux)
fi

mkdir -p "$LOGS" || exit "$NOT_RUN"
outcome=$PASS
not_checked=()

worst() { [ "$1" -le "$outcome" ] || outcome=$1; }

# step NAME COMMAND...: runs it, keeps what it prints, shows the end of a failure.
step() {
  local name=$1 log="$LOGS/$here-${1// /-}.log" from=$SECONDS
  shift
  if "$@" >"$log" 2>&1; then
    echo "✓ $here: $name ($((SECONDS - from)) s)"
  else
    echo "✗ $here: $name ($((SECONDS - from)) s), all of it in $log"
    # What failed first, where the tool says so; then how it ended.
    grep -nE '^(error|FAILED |test .* FAILED|thread .* panicked)' "$log" | head -n "$SHOWN_LINES"
    tail -n "$SHOWN_LINES" "$log" | sed 's/^/    /'
    [ "$outcome" -eq "$NOT_RUN" ] || outcome=$FAILED
  fi
}

has_scenarios() { grep -q '^testkit = ' Cargo.toml; }
has_frame_bench() { [ -f tests/frame_bench.rs ]; }

has_windows_target() {
  local installed
  # Not a pipe into grep -q: under pipefail that can fail although it matched.
  installed=$(rustup target list --installed 2>/dev/null) || return 1
  grep -qx "$WINDOWS_TARGET" <<<"$installed"
}

# The dependencies, before any step needs them: a network failure in the
# middle of one would read as that step failing. Only those of the systems it
# builds for: offline, there may be no others.
fetch() {
  local try log="$LOGS/$here-fetch.log" targets
  targets=(--target "$(rustc -vV | sed -n 's/^host: //p')")
  if [ "$here" = Linux ] && has_windows_target; then targets+=(--target "$WINDOWS_TARGET"); fi
  for try in $(seq "$FETCH_TRIES"); do
    cargo fetch "${targets[@]}" >"$log" 2>&1 && return 0
    [ "$try" = "$FETCH_TRIES" ] || sleep "$FETCH_PAUSE_SECONDS"
  done
  echo "– $here: could not run: the dependencies could not be fetched, see $log"
  tail -n "$SHOWN_LINES" "$log" | sed 's/^/    /'
  return 1
}

check_here() {
  step "formatting" cargo fmt --check
  if ! fetch; then
    worst "$NOT_RUN"
    not_checked+=("everything on $here that needs the dependencies")
    return
  fi
  step "Clippy" cargo clippy --all-targets -- -D warnings
  if has_scenarios; then
    step "Clippy with the scenarios" cargo clippy --all-targets --features testkit -- -D warnings
  fi
  if [ "$here" = Linux ] && has_windows_target; then
    local with=()
    if has_scenarios; then with=(--features testkit); fi
    step "Clippy for Windows" cargo clippy --target "$WINDOWS_TARGET" --all-targets ${with[@]+"${with[@]}"} -- -D warnings
  fi
  step "unit tests" cargo test
  if has_scenarios; then
    step "scenario harness" cargo test --features testkit --lib testkit
    if has_frame_bench; then
      step "frame benchmark cases" cargo test --features testkit --test frame_bench
    fi
    step "scenarios" cargo test --features testkit --test scenarios -- --repeat "$repeat"
  fi
}

check_linux() {
  bash scripts/check/linux.sh --repeat "$repeat"
  worst $?
}

for part in "${parts[@]}"; do
  "check_$part"
done

ran=" ${parts[*]} "
[ "$here" = Linux ] || case "$ran" in *" linux "*) ;; *) not_checked+=("Linux") ;; esac
[ "$here" = Windows ] || not_checked+=("tests on Windows (run this script there, in Git Bash)")
[ "$here" = macOS ] || not_checked+=("macOS")
case "$ran" in *" here "*) ;; *) not_checked+=("$here") ;; esac
# In the container the script outside says what is left.
if [ -z "${CHECK_IN_CONTAINER:-}" ]; then
  echo
  for what in ${not_checked[@]+"${not_checked[@]}"}; do echo "– not checked: $what"; done
  case $outcome in
    "$PASS") echo "Every step above passed." ;;
    "$FAILED") echo "Not ready: something failed." ;;
    *) echo "Not ready: something could not run." ;;
  esac
fi
exit "$outcome"
