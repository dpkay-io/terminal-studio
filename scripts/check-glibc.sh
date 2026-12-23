#!/usr/bin/env bash
# Fail when a Linux binary strictly needs a newer glibc than <max>.
#
# Usage: scripts/check-glibc.sh <binary> <max>, e.g. ... terminal-studio 2.31
# Weak references (objdump's "w" flag) are skipped: the binary checks for
# those at run time and works without them. Reads both objdump -T formats:
# binutils 2.38+ prints the version in parentheses, older ones don't.
# OBJDUMP names another objdump (the tests use a fake one).
set -euo pipefail

BIN=${1:?usage: check-glibc.sh <binary> <max>}
MAX=${2:?usage: check-glibc.sh <binary> <max>}
OBJDUMP=${OBJDUMP:-objdump}

# Fields: address, flags (with "w" when weak), section, size, version, name.
too_new=$("$OBJDUMP" -T "$BIN" | awk -v max="$MAX" '
  function newer(a, b,   x, y, n, i) {
    n = split(a, x, "."); split(b, y, ".")
    for (i = 1; i <= n || i in y; i++) {
      if ((x[i] + 0) != (y[i] + 0)) return (x[i] + 0) > (y[i] + 0)
    }
    return 0
  }
  /\*UND\*/ && /GLIBC_[0-9.]+/ {
    weak = ($2 == "w")
    match($0, /GLIBC_[0-9.]+/)
    version = substr($0, RSTART + 6, RLENGTH - 6)
    if (!weak && newer(version, max)) print "GLIBC_" version " " $NF
  }' | sort -u)

if [ -n "$too_new" ]; then
  echo "$BIN needs a glibc newer than $MAX for:"
  echo "$too_new"
  exit 1
fi
echo "$BIN needs glibc $MAX or older"
