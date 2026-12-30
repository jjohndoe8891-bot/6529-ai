#!/usr/bin/env bash
# Real guest builds of 6529-ai #280 through bootstrap.sh's own
# make_guest_image: a server set up earlier, two setups, a stopped one.
# Only for a throwaway GitHub runner.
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
mkdir -p new && git archive HEAD | tar -x -C new
N="$PWD/new"
B=/srv/c/cache/guest-build

echo "== versions"
mmdebstrap --version; apt-get --version | head -1; mke2fs -V 2>&1 | head -1
echo "== unit tests"
python3 -I -B -m unittest discover -s scripts -p "test_guest*.py" 2>&1 | tail -3

echo "== U0. a server set up earlier: old folders, host/ belongs to the service user"
sudo install -d -m 755 /srv/c/host/guest /srv/c/cache/guest/builder
echo old | sudo tee /srv/c/host/guest/vmlinux >/dev/null
S /srv/c "$N" service
echo "== C1. first setup with #280, the real build"; S /srv/c "$N" build
echo "== files"
sudo find "$B" -maxdepth 1 -printf '%f %s\n' | sort
echo "== manifest"
sudo cat "$B/manifest.txt"
echo "== C2. folders go to the service user"; S /srv/c "$N" service
echo "== C3. second setup"; S /srv/c "$N" build
echo "old folder: $(sudo cat /srv/c/host/guest/vmlinux)"

echo "== I1. a third setup, stopped while making the file system"
S /srv/c "$N" build >i1.log 2>&1 & job=$!
sleep 3
for _ in $(seq 1 300); do
  sudo grep -q 'making the root file system' /srv/c/guest-build.log && break
  sleep 1
done
sleep 4
pid=$(pgrep -f "guard.py run $B" | while read -r p; do [ "$(cat "/proc/$p/comm")" = python3 ] && echo "$p"; done | head -1)
echo "guard pid ${pid:-none}"
[ -n "$pid" ] && sudo kill -TERM "$pid"
wait "$job"; tail -4 i1.log
echo "== I2. setup after the stop"; S /srv/c "$N" build
echo "mounts under /srv: $(grep -c ' /srv/' /proc/self/mountinfo), /dev/null: $(stat -c '%F' /dev/null)"
echo "ALL DONE"
