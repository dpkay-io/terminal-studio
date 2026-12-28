#!/usr/bin/env bash
# Runs scripts/check.sh on Ubuntu in a container, with the files of this
# checkout as they are (called by scripts/check.sh linux; same arguments and
# exit codes). Only the container's own copy is written to. Two volumes keep
# the build between runs, so the next one takes a fraction of the first:
# `docker volume rm terminal-studio-check-src terminal-studio-check-target`
# starts over.
#
# Recordings that differ, or are new, are put in target/check/recorded/linux:
# read what changed, and if it is meant to, copy them to tests/recordings/linux.
set -uo pipefail

cd "$(dirname "$0")/../.." || exit 2
readonly NOT_RUN=2
readonly NAME=terminal-studio-check
readonly RECORDED="target/check/recorded"

give_up() {
  echo "✗ Linux: not checked: $1"
  exit $NOT_RUN
}

command -v docker >/dev/null || give_up "there is no docker command (scripts/check.sh --help)"
docker info >/dev/null 2>&1 || give_up "Docker is not running (macOS: colima start)"
if [ -n "$(docker ps -q --filter "name=^$NAME\$")" ]; then
  give_up "another check is using the container; wait for it to end"
fi

mkdir -p target/check
log=target/check/Linux-container.log
# The toolchain is all it needs from here.
if ! COPYFILE_DISABLE=1 tar -cf - rust-toolchain.toml -C scripts/check linux.Dockerfile |
  docker build -q -t "$NAME" -f linux.Dockerfile - >"$log" 2>&1; then
  tail -n 20 "$log"
  give_up "the container could not be made ($log)"
fi

# Tracked and new files, without ignored and deleted ones.
files() {
  git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' file; do
    if [ -e "$file" ] || [ -L "$file" ]; then printf '%s\0' "$file"; fi
  done
}

# rsync by content: a file keeps its time while it stays the same, and gets a
# new one when it changes, also to an older version; that is how cargo tells.
# Some tests look at the repository they run in, so there is one.
readonly TAKE_OVER='
set -e
rm -rf /tmp/in && mkdir /tmp/in && tar -xf - -C /tmp/in
rsync -rlpc --delete --exclude /.git /tmp/in/ /work/src/
rm -rf /tmp/in /work/target/tmp/scenarios
[ -d .git ] || git init -q
git rev-parse -q --verify HEAD >/dev/null ||
  git -c user.name=check -c user.email=check@localhost commit -q --allow-empty -m "Checked files"'

run() {
  docker run --rm -i --init --name "$NAME" \
    -v "$NAME-src:/work/src" -v "$NAME-target:/work/target" \
    -v "$NAME-registry:/home/runner/.cargo/registry" "$NAME" "$@"
}

files | COPYFILE_DISABLE=1 tar --null -T - -cf - | run bash -c "$TAKE_OVER" ||
  give_up "the files could not be copied into the container"
run bash scripts/check.sh here "$@" </dev/null
outcome=$?
run tar -cf - target/check </dev/null | tar -xf -

# Everything the scenarios recorded that is not what the checkout holds.
readonly DIFFERENT='
cd /work/target/tmp/scenarios 2>/dev/null || exit 0
find linux -name "*.txt" | while IFS= read -r file; do
  cmp -s "$file" "/work/src/tests/recordings/$file" || printf "%s\0" "$file"
done | tar --null -T - -cf -'
rm -rf "$RECORDED" && mkdir -p "$RECORDED"
run bash -c "$DIFFERENT" </dev/null | tar -xf - -C "$RECORDED" 2>/dev/null
count=$(find "$RECORDED" -name '*.txt' | wc -l | tr -d ' ')
[ "$count" = 0 ] || echo "  $count recordings differ from tests/recordings: see $RECORDED/linux"
exit $outcome
