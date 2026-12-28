#!/usr/bin/env bash
# Is a frame of the app slower in this checkout than at <ref>?
#
# Usage: scripts/compare-bench.sh <ref>
#
# Builds the frame benchmark (tests/frame_bench.rs) here and at <ref>, runs
# the two in turn, and lets the benchmark judge (src/app/testkit/bench) by the
# variation recorded in scripts/bench-variation.txt. A case that is slower is
# measured a second time. It also counts allocations; more of them a frame is
# slower too. Run it by hand on a quiet machine, not in CI.
#
# Exits with 0, with 1 and the slower cases named, or with 2 when no
# comparison could be made: 1 never means anything else. <ref>'s checkout and build are kept under
# target/compare-bench, so the next comparison only rebuilds what changed.
set -euo pipefail
# Set in git hooks, where they would lead git away from the folders below.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

readonly ROUNDS=5
readonly SLOWER=1
readonly CANNOT=2
readonly BENCH=frame_bench
# What decides which work a case does.
readonly WORK_OF_A_CASE=(src/app/testkit "tests/$BENCH.rs" src/bench_support.rs)

cannot() {
  echo "compare-bench: $*" >&2
  exit "$CANNOT"
}

[ $# = 1 ] || cannot "usage: scripts/compare-bench.sh <ref>"
HERE=$(cd "$(dirname "$0")" && pwd -P) || cannot "can't find the script's folder"
ROOT=$(git -C "$HERE" rev-parse --show-toplevel) || cannot "$HERE is in no checkout"
WORK="$ROOT/target/compare-bench"
TREE="$WORK/tree"
VARIATION="$HERE/bench-variation.txt"

sha=$(git -C "$ROOT" rev-parse --verify --quiet "$1^{commit}") || cannot "no commit $1"
git -C "$ROOT" cat-file -e "$sha:tests/$BENCH.rs" 2>/dev/null ||
  cannot "$1 has no benchmark (tests/$BENCH.rs)"

differs=0
git -C "$ROOT" diff --quiet "$sha" -- "${WORK_OF_A_CASE[@]}" || differs=$?
[ "$differs" -le 1 ] || cannot "can't compare this checkout with $1"
new_files=$(git -C "$ROOT" ls-files --others --exclude-standard -- "${WORK_OF_A_CASE[@]}") ||
  cannot "can't list this checkout's new files"
if [ "$differs" = 1 ] || [ -n "$new_files" ]; then
  echo "note: src/app/testkit or the benchmark differs from $1: the two may do different work"
fi

# Whether $TREE is a checkout of its own. Without this, git would work on the
# checkout around it.
is_checkout() {
  [ -e "$TREE/.git" ] &&
    [ "$(git -C "$TREE" rev-parse --show-toplevel 2>/dev/null)" = "$TREE" ]
}

mkdir -p "$WORK" || cannot "can't make $WORK"
if is_checkout; then
  git -C "$TREE" checkout --quiet --force --detach "$sha" || cannot "can't move $TREE to $1"
  git -C "$TREE" clean --quiet --force -d || cannot "can't clean $TREE"
else
  rm -rf "$TREE" || cannot "can't remove $TREE"
  # --force: a folder deleted before may still be listed.
  git -C "$ROOT" worktree add --quiet --force --detach "$TREE" "$sha" ||
    cannot "can't check $1 out into $TREE"
fi

# build <checkout> <name> [VAR=value]: the path of its benchmark program.
build() {
  local checkout=$1 log="$WORK/$2.build" exe
  shift 2
  (cd "$checkout" && env "$@" cargo test --release --features testkit --test "$BENCH" \
    --no-run --message-format=json-render-diagnostics) >"$log" || return 1
  exe=$(sed -n 's/.*"executable":"\([^"]*\/'"$BENCH"'-[^"]*\)".*/\1/p' "$log" | tail -1)
  [ -x "$exe" ] && echo "$exe"
}

echo "building $1 and this checkout"
base_exe=$(build "$TREE" base "CARGO_TARGET_DIR=$WORK/build") || cannot "$1 does not build"
new_exe=$(build "$ROOT" new) || cannot "this checkout does not build"

# run <program> <results>: one run of every case, added to <results>.
run() {
  "$1" --bench >>"$2" || {
    cat "$2" >&2 || :
    cannot "the benchmark failed: $1"
  }
}

# measure <pass>: ROUNDS runs of each build in turn, the first one changing so
# that neither is always measured after the other.
measure() {
  local round base="$WORK/base.$1" new="$WORK/new.$1"
  : >"$base" || cannot "can't write $base"
  : >"$new" || cannot "can't write $new"
  for round in $(seq "$ROUNDS"); do
    echo "round $round of $ROUNDS"
    if [ $((round % 2)) = 1 ]; then
      run "$base_exe" "$base"
      run "$new_exe" "$new"
    else
      run "$new_exe" "$new"
      run "$base_exe" "$base"
    fi
  done
}

# judge <base> <new> [<base> <new>]: 0, or SLOWER; ends the script otherwise.
judge() {
  local status=0
  "$new_exe" --judge "$ROUNDS" "$VARIATION" "$@" || status=$?
  [ "$status" -le "$SLOWER" ] || cannot "no judgement"
  return "$status"
}

SECONDS=0
measure 1
if ! judge "$WORK/base.1" "$WORK/new.1"; then
  echo "slower: measuring once more"
  measure 2
  judge "$WORK/base.1" "$WORK/new.1" "$WORK/base.2" "$WORK/new.2" || {
    echo "slower twice in a row than $1"
    exit "$SLOWER"
  }
fi
echo "not slower than $1 (measured in $SECONDS s)"
