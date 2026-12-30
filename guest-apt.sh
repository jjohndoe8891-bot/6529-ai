#!/usr/bin/env bash
# The guest build's Debian steps, before and after #275, with apt's own errors
# shown. The kernel compile is a stand-in. Only for a throwaway runner.
set -uo pipefail
umask 022
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on a throwaway GitHub runner"; exit 1; }
sudo apt-get update -qq >/dev/null 2>&1
sudo apt-get install -y -qq mmdebstrap debian-archive-keyring >/dev/null 2>&1; echo "apt rc=$?"
mmdebstrap --version; apt-get --version | head -1
stat -c '%U %a %n' / /tmp /srv; getfacl -p /tmp 2>/dev/null | grep default; echo "TMPDIR=${TMPDIR:-unset}"
R() { sudo env PATH="$PATH" HOME="$HOME" "$@"; }
OLD=4403a6ac762aa7067d54f3afd85adce75cbd7186
git fetch -q --depth 1 https://github.com/6529-Collections/6529-ai "$OLD"
mkdir -p before && git archive "$OLD" | tar -x -C before
git archive HEAD | (mkdir -p after && tar -x -C after)
for v in before after; do
  python3 - "$v/deploy/guest/build.sh" <<'E'
import re, sys
p = sys.argv[1]; s = open(p).read()
def one(a, b):
    global s
    assert s.count(a) == 1, (p, a, s.count(a)); s = s.replace(a, b)
one('if [ ! -f "$SRC/$KERNEL_FILE" ]; then', 'if false; then')
one('install -m 644 "$SRC/$KERNEL_FILE" "$OUT/$KERNEL_OUT"', 'echo stand-in >"$OUT/$KERNEL_OUT"')
one('install -m 644 "$SRC/.config" "$OUT/kernel.config"', 'echo stand-in >"$OUT/kernel.config"')
one('mmdebstrap --quiet --variant=minbase --keyring="$KEYRING" "${APTOPT[@]}" --format=tar',
    'mmdebstrap --verbose --variant=minbase --keyring="$KEYRING" "${APTOPT[@]}" --format=tar')
open(p, "w").write(s)
E
done
show() { grep -nE '^(E|W|Err|error|Guest)|failed|denied|making|building|bytes ' "$1" | cut -c1-500 | tail -30; }
go() { # name version [extra env]
  local n=$1 v=$2; shift 2
  echo; echo "##### $n"
  sudo install -d -m 755 "/srv/$n"
  R "$@" WORK="/srv/$n/work" "$PWD/$v/deploy/guest/build.sh" "/srv/$n/out" >"$n.log" 2>&1; echo "rc=$?"
  show "$n.log"
}
go before before
go after after
if ! grep -q ' bytes ' after.log; then echo "--- last 60 lines of after"; tail -60 after.log | cut -c1-600; fi
if ! grep -q ' bytes ' before.log; then echo "--- last 60 lines of before"; tail -60 before.log | cut -c1-600; fi
go before-again before
echo "ALL DONE"
