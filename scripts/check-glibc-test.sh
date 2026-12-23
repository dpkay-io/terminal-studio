#!/usr/bin/env bash
# Tests for check-glibc.sh against both objdump -T formats: binutils 2.38+
# prints an undefined symbol's version in parentheses, older ones (Ubuntu
# 20.04's 2.34, where the release is built) without.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failures=0

# fake_objdump <name> <lines...>: an objdump printing those lines for -T.
fake_objdump() {
  local name=$1
  shift
  printf '%s\n' '#!/usr/bin/env bash' "cat <<'OUT'" "$@" 'OUT' > "$WORK/$name"
  chmod +x "$WORK/$name"
}

# expect <exit code> <objdump> <max> <what>
expect() {
  local want=$1 tool=$2 max=$3 what=$4 got=0
  OBJDUMP="$WORK/$tool" bash "$HERE/check-glibc.sh" /dev/null "$max" >/dev/null || got=$?
  if [ "$got" = "$want" ]; then
    echo "ok: $what"
  else
    echo "FAIL: $what (exit $got, wanted $want)"
    failures=$((failures + 1))
  fi
}

fake_objdump new \
  '0000000000000000      DF *UND*	0000000000000000 (GLIBC_2.2.5) malloc' \
  '0000000000000000      DF *UND*	0000000000000000 (GLIBC_2.34) dlopen' \
  '0000000000000000  w   DF *UND*	0000000000000000 (GLIBC_2.39) pidfd_spawnp'
fake_objdump old \
  '0000000000000000      DF *UND*	0000000000000000  GLIBC_2.2.5 malloc' \
  '0000000000000000      DF *UND*	0000000000000000  GLIBC_2.34 dlopen' \
  '0000000000000000  w   DF *UND*	0000000000000000  GLIBC_2.39 pidfd_spawnp'

for format in new old; do
  expect 1 "$format" 2.31 "$format format: a strong GLIBC_2.34 fails a 2.31 limit"
  expect 0 "$format" 2.34 "$format format: within the limit passes"
  expect 0 "$format" 2.35 "$format format: a weak GLIBC_2.39 is ignored"
done

[ "$failures" = 0 ]
