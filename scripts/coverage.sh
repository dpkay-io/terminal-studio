#!/usr/bin/env bash
# List the production lines of a source file that neither a unit test nor a
# scenario runs.
#
# Usage: scripts/coverage.sh [--fresh] <file> [<first>-<last>]
#   <file> is named from the checkout's root or from the current folder.
#   Prints "<file>:<first>-<last>  <fn the range begins in>" per range.
#   A range runs on over lines that hold no code; #[cfg(test)] items are left
#   out. A line no system-specific build compiles is never listed.
#
# Exit code: 0 all covered, 1 uncovered lines, 2 nothing could be measured
# (a failing test or scenario is not coverage).
#
# The first call runs every unit test and scenario; later calls reuse that
# until a source, test or recording is newer (--fresh measures again).
# Needs: cargo install cargo-llvm-cov --locked
#        rustup component add llvm-tools
# Builds under <target>/coverage, so normal builds stay as they are.
set -euo pipefail

usage="usage: coverage.sh [--fresh] <file> [<first>-<last>]"
die() { echo "coverage.sh: $*" >&2; exit 2; }

fresh=0
if [ "${1:-}" = "--fresh" ]; then fresh=1; shift; fi
[ $# -ge 1 ] && [ $# -le 2 ] || die "$usage"

first=1
last=999999999
if [ $# -eq 2 ]; then
  [[ $2 =~ ^([0-9]+)-([0-9]+)$ ]] || die "not a line range: $2; $usage"
  first=${BASH_REMATCH[1]}
  last=${BASH_REMATCH[2]}
  [ "$first" -le "$last" ] || die "the range $2 ends before it begins"
fi

root=$(cd "$(dirname "$0")/.." && pwd -P)
if [ -f "$1" ]; then
  file=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
else
  file=$root/$1
fi
[ -f "$file" ] || die "no such file: $1"
case $file in
  "$root"/*) name=${file#"$root"/} ;;
  *) die "$1 is not in $root" ;;
esac

base=${CARGO_TARGET_DIR:-$root/target}
case $base in /*) ;; *) base=$PWD/$base ;; esac
target=$base/coverage
# Cargo's own folder: cargo must create it, or `clean` refuses to touch it.
build=$target/build
report=$target/coverage.lcov
# Dated when its measurement began, so an edit during one counts as newer.
stamp=$target/measured

stale() {
  [ "$fresh" = 1 ] || [ ! -f "$stamp" ] || [ ! -f "$report" ] ||
    [ -n "$(cd "$root" && find src tests assets scripts/coverage.sh build.rs \
      Cargo.toml Cargo.lock rust-toolchain.toml -newer "$stamp" 2>/dev/null |
      head -n 1)" ]
}

measure() {
  command -v cargo >/dev/null || die "cargo is not on PATH"
  cargo llvm-cov --version >/dev/null 2>&1 ||
    die "cargo-llvm-cov is missing: cargo install cargo-llvm-cov --locked"
  local host tools
  host=$(cd "$root" && rustc -vV | sed -n 's/^host: //p')
  tools=$(cd "$root" && rustc --print sysroot)/lib/rustlib/$host/bin
  [ -n "${LLVM_PROFDATA:-}" ] || [ -x "$tools/llvm-profdata" ] ||
    [ -x "$tools/llvm-profdata.exe" ] ||
    die "llvm-tools is missing: rustup component add llvm-tools"

  mkdir -p "$target"
  rm -f "$report" "$stamp"
  touch "$stamp.tmp"
  # Not `( ... ) || ...`: bash ignores `set -e` in there, and a failed step
  # or test would go unnoticed.
  set +e
  (
    set -e
    cd "$root"
    export CARGO_TARGET_DIR=$build
    env_of_llvm_cov=$(cargo llvm-cov show-env --sh)
    eval "$env_of_llvm_cov"
    # A few files all processes add to: a scenario starts many of them.
    export LLVM_PROFILE_FILE=$build/coverage-%10m.profraw
    # Also old test programs, which would report lines of old sources.
    cargo llvm-cov clean --workspace
    cargo test --features testkit --lib --bins
    cargo test --features testkit --test scenarios
    cargo llvm-cov report --lcov --output-path "$report.tmp"
  ) >"$target/measure.log" 2>&1
  local status=$?
  set -e
  if [ "$status" -ne 0 ]; then
    tail -n 60 "$target/measure.log" >&2
    die "the measurement failed; all of it: $target/measure.log"
  fi
  mv "$report.tmp" "$report"
  mv "$stamp.tmp" "$stamp"
}

if stale; then
  echo "coverage.sh: measuring (unit tests and scenarios)..." >&2
  measure
fi

# The first pass reads the source (which lines are tests, where each fn
# begins), the second the report.
awk -v file="$file" -v name="$name" -v first="$first" -v last="$last" '
  function indent_of(s) { match(s, /^ */); return RLENGTH }
  function flush() {
    if (from) {
      printf "%s:%d-%d  %s\n", name, from, to, at_line(from)
      found = 1
    }
    from = 0
  }
  function at_line(n,   i) {
    for (i = n; i > 0; i--) if (i in fn) return "fn " fn[i]
    return ""
  }
  # The source. An item under #[cfg(test)] ends at its ";" or at the brace
  # that closes it at its own indent (rustfmt puts it there).
  FNR == NR {
    text = $0
    sub(/^ +/, "", text)
    if (match(text, /(^|[ )])fn [A-Za-z0-9_]+/)) {
      word = substr(text, RSTART, RLENGTH)
      sub(/.*fn /, "", word)
      if (text !~ /^\/\//) fn[FNR] = word
    }
    if (closing != "") {
      test[FNR] = 1
      if ($0 == closing || $0 == closing ";") closing = ""
    } else if (pending) {
      test[FNR] = 1
      if (text ~ /^(#\[|\/\/)/) next
      if (opening == "") opening = sprintf("%*s", indent_of($0), "")
      if (text ~ /\{$/) { closing = opening "}"; pending = 0 }
      else if (text ~ /[;,}]$/) pending = 0
    } else if (text ~ /^#\[cfg\((all\()?test[,)]/) {
      test[FNR] = 1
      pending = 1
      opening = ""
    }
    next
  }
  /^SF:/ { ours = (substr($0, 4) == file); if (ours) measured = 1; next }
  ours && /^DA:/ {
    split(substr($0, 4), da, ",")
    line = da[1] + 0
    count[line] = da[2] + 0
    if (line > end) end = line
  }
  END {
    if (!measured) {
      print "coverage.sh: nothing of " name " was compiled, or it holds no code" \
        > "/dev/stderr"
      exit 2
    }
    for (line = first; line <= end && line <= last; line++) {
      if (line in test) { flush(); continue }
      if (!(line in count)) continue
      if (count[line] > 0) { flush(); continue }
      if (!from) from = line
      to = line
    }
    flush()
    exit found ? 1 : 0
  }
' "$file" "$report"
