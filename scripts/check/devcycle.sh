#!/usr/bin/env bash
# Runs scripts/check.sh for devcycle (devcycle.yaml) and writes the report it
# reads to $DEVCYCLE_RESULT.
#
# Usage: scripts/check/devcycle.sh here|linux
set -uo pipefail

cd "$(dirname "$0")/../.." || exit 2
part=${1:?usage: devcycle.sh here|linux}
result=${DEVCYCLE_RESULT:?devcycle says where the report goes}

said=$(mktemp)
trap 'rm -f "$said"' EXIT
bash scripts/check.sh "$part" | tee "$said"
case ${PIPESTATUS[0]} in
  0) status=pass ;;
  1) status=fail ;;
  *) status=not_run ;;
esac

# As a JSON string: a step's name and a path hold nothing else to escape.
quoted() { sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/.*/"&"/'; }

passed=$(grep -c '^✓' "$said")
failures=$(sed -n 's/^✗ //p' "$said" | quoted | sed "s/.*/{\"at\":\"scripts\/check.sh $part\",\"what\":&}/" | paste -sd, -)
reason=$(sed -n 's/^✗ //p' "$said" | paste -sd';' - | quoted)
[ "$status" != pass ] || reason='""'
[ -n "$reason" ] || reason='"scripts/check.sh could not run"'
printf '{"status":"%s","reason":%s,"counts":{"steps passed":%d},"failures":[%s],"links":[]}\n' \
  "$status" "$reason" "$passed" "$failures" >"$result"
