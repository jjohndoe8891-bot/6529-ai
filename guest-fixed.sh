#!/usr/bin/env bash
# Guest builds through bootstrap.sh's own make_guest_image, two setups in a
# row, with the fixes. A and B use a stand-in for the kernel compile; C is
# the whole real build, checked against the hashes in pins/guest.tsv.
# Only for a throwaway Linux runner.
set -uo pipefail
umask 022
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on a throwaway GitHub runner"; exit 1; }
sudo apt-get update -qq >/dev/null 2>&1
sudo apt-get install -y -qq mmdebstrap debian-archive-keyring >/dev/null 2>&1; echo "apt rc=$?"
sudo useradd --system --no-create-home ai 2>/dev/null
cat >step.sh <<'EOF'
set -uo pipefail
umask 022
DATA=$1 REPO=$2 what=$3
log() { echo "log: $*"; }
die() { echo "die: $*"; exit 1; }
if [ "$what" = build ]; then
  eval "$(sed -n '/^make_guest_image() {/,/^}/p' "$REPO/deploy/aws/bootstrap.sh")"
  mkdir -p "$DATA"
  s=$(date +%s)
  (make_guest_image); echo "rc=$? seconds=$(( $(date +%s) - s ))"
  grep -vE '^info:' "$DATA/guest-build.log" | tail -6 | cut -c1-300
else
  eval "$(sed -n '/^install_service() {/,/^  chmod 1775/p' "$REPO/deploy/aws/bootstrap.sh" | sed 1d)"
  stat -c '%U:%G %a %n' "$DATA" "$DATA/host" "$DATA/cache"
fi
EOF
S() { sudo env PATH="$PATH" HOME="$HOME" bash step.sh "$@"; }
tree() { # folder -> a copy of this commit
  mkdir -p "$1" && git archive HEAD | tar -x -C "$1"
}
standin() {
  python3 - "$1/deploy/guest/build.sh" <<'E'
import sys
p = sys.argv[1]; s = open(p).read()
for a, b in [
    ('if [ "$reuse" != yes ]; then', 'if false; then'),
    ('install -m 644 "$SRC/$KERNEL_FILE" "$OUT/$KERNEL_OUT"', 'echo stand-in >"$OUT/$KERNEL_OUT"'),
    ('install -m 644 "$SRC/.config" "$OUT/kernel.config"', 'echo stand-in >"$OUT/kernel.config"'),
]:
    assert s.count(a) == 1, a
    s = s.replace(a, b)
open(p, "w").write(s)
E
}
tree both
tree guard; git show e453d4b080319697b7f5ede2f4104b52db2bd893:deploy/aws/bootstrap.sh >guard/deploy/aws/bootstrap.sh \
  || { curl -fsSL https://raw.githubusercontent.com/6529-Collections/6529-ai/e453d4b080319697b7f5ede2f4104b52db2bd893/deploy/aws/bootstrap.sh >guard/deploy/aws/bootstrap.sh; }
diff -rq guard both
echo "== unit tests"; python3 -I -B -m unittest discover -s scripts -p "test_guest*.py" 2>&1 | tail -3
cp -r guard guard-standin; standin guard-standin
cp -r guard main-standin; curl -fsSL https://raw.githubusercontent.com/6529-Collections/6529-ai/e453d4b080319697b7f5ede2f4104b52db2bd893/deploy/guest/guard.py >main-standin/deploy/guest/guard.py; standin main-standin
echo "== M1. main as it is, first setup (stand-in kernel)"; S /srv/m "$PWD/main-standin" build
cp -r both both-standin; standin both-standin
echo "== A1. first setup, only the guard fix (stand-in kernel)"; S /srv/a "$PWD/guard-standin" build
echo "== A2. folders go to the service user"; S /srv/a "$PWD/guard-standin" service
echo "== A3. second setup"; S /srv/a "$PWD/guard-standin" build
echo "== B1. the same server, with both fixes (stand-in kernel)"; S /srv/a "$PWD/both-standin" build
echo "== B2. once more"; S /srv/a "$PWD/both-standin" service; S /srv/a "$PWD/both-standin" build
echo "== C1. first setup, both fixes, the real build"; S /srv/c "$PWD/both" build
echo "== C2. folders go to the service user"; S /srv/c "$PWD/both" service
echo "== C3. second setup"; S /srv/c "$PWD/both" build
echo "mounts under /srv: $(grep -c ' /srv/' /proc/self/mountinfo), /dev/null: $(stat -c '%F' /dev/null)"
echo "ALL DONE"
