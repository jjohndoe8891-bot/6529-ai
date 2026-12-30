#!/usr/bin/env bash
# Real runs of deploy/guest/build.sh on a throwaway Linux runner: a full
# build, a second one, an old cache, and builds stopped in the kernel compile.
# Never run this on a machine you want to keep.
set -uo pipefail
umask 022
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on a throwaway GitHub runner"; exit 1; }
say() { printf '\n##### %s  %s\n' "$(date -u +%H:%M:%S)" "$*"; }
R() { sudo env PATH="$PATH" HOME="$HOME" sh -c 'umask 022; exec env "$@"' sh "$@"; }
B="$PWD/deploy/guest/build.sh"
dev_state() {
  echo "host /dev/null: $(stat -c '%F %t:%T' /dev/null), entries in /dev: $(ls /dev | wc -l)"
  echo "host mounts under /srv: $(grep -c ' /srv/' /proc/self/mountinfo)"
}
left() { # folder -> build processes still alive, and the build root's dev
  echo "processes left: $(pgrep -fc 'guard.py|build/linux-|/usr/lib/gcc|cc1' || true)"
  echo "entries in $1/work/builder/dev: $(sudo ls "$1/work/builder/dev" 2>/dev/null | wc -l)"
}

echo "umask: $(umask), under sudo: $(sudo sh -c umask)"
say "unit tests"
python3 --version
python3 -I -B -m unittest discover -s scripts -p test_guest_guard.py 2>&1 | tail -5
bash -n deploy/guest/build.sh && bash -n deploy/guest/source.sh && echo "bash -n ok"

say "install"
sudo apt-get update -qq >/dev/null 2>&1
sudo apt-get install -y -qq mmdebstrap debian-archive-keyring >/dev/null 2>&1
echo "apt rc=$?"; rustup show active-toolchain 2>&1 | tail -1
dev_state

say "OLD CACHE: folders as an earlier build left them (no marker)"
sudo install -d -m 755 /srv/old/out /srv/old/work/cache /srv/old/work/builder/build
echo old | sudo tee /srv/old/out/vmlinux >/dev/null
R WORK=/srv/old/work "$B" /srv/old/out; echo "rc=$?"

say "FULL build"
sudo install -d -m 755 /srv/full
s=$(date +%s); R WORK=/srv/full/work "$B" /srv/full/out 2>&1 | tail -25; echo "rc=${PIPESTATUS[0]} seconds=$(( $(date +%s) - s ))"
sudo sha256sum /srv/full/out/* 2>/dev/null | tee sums1.txt
dev_state; left /srv/full

say "SECOND build, same folders"
s=$(date +%s); R WORK=/srv/full/work "$B" /srv/full/out 2>&1 | tail -25; echo "rc=${PIPESTATUS[0]} seconds=$(( $(date +%s) - s ))"
sudo sha256sum /srv/full/out/* 2>/dev/null >sums2.txt; diff sums1.txt sums2.txt && echo "same files"
dev_state

for sig in TERM INT KILL; do
  say "STOP with $sig in the kernel compile"
  d=/srv/stop-$sig; sudo install -d -m 755 "$d"
  R WORK="$d/work" "$B" "$d/out" >"stop-$sig.log" 2>&1 & job=$!
  for _ in $(seq 1 900); do
    pgrep -f 'cc1 ' >/dev/null && sudo test -f "$d/work/kernel-build.log" && break
    kill -0 "$job" 2>/dev/null || break
    sleep 1
  done
  sleep 15
  pid=$(pgrep -f "guard.py run $d/out" | while read -r p; do [ "$(cat /proc/$p/comm)" = python3 ] && echo "$p"; done | head -1)
  echo "guard pid: ${pid:-none}"
  [ -n "$pid" ] && sudo kill -s "$sig" "$pid"
  if [ "$sig" = KILL ]; then
    sleep 3; left "$d"
    echo "-- again while the rest still runs"
    R WORK="$d/work" "$B" "$d/out" 2>&1 | tail -4
    sudo pkill -KILL -f 'guard.py inside'; sudo pkill -KILL -x make; sleep 5
  fi
  wait "$job"; echo "rc=$?"
  tail -8 "stop-$sig.log"
  sleep 3; left "$d"; dev_state
  echo "-- again in the same folders"
  R WORK="$d/work" "$B" "$d/out" 2>&1 | tail -4; echo "rc=${PIPESTATUS[0]}"
  sudo pkill -KILL -x cc1; sudo pkill -KILL -x make
done
say "ALL DONE"
