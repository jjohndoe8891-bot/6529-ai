#!/usr/bin/env bash
# Two setups in a row on one server, with real guest builds: as on main, then
# with guest-bootstrap-fix.patch. Uses bootstrap.sh's own make_guest_image and
# the ownership lines of its install_service. Only for a throwaway runner.
set -uo pipefail
umask 022
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on a throwaway GitHub runner"; exit 1; }
REPO="$PWD"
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
  echo "-- end of guest-build.log"; tail -4 "$DATA/guest-build.log"
  sha256sum "$DATA/host/kernels/vmlinux" "$DATA/host/images/ai6529-guest.ext4"
else
  eval "$(sed -n '/^install_service() {/,/^  chmod 1775/p' "$REPO/deploy/aws/bootstrap.sh" | sed 1d)"
  stat -c '%U:%G %a %n' "$DATA" "$DATA/host" "$DATA/cache"
fi
EOF
S() { sudo env PATH="$PATH" HOME="$HOME" bash step.sh "$@"; }
for v in main fixed; do
  [ "$v" = fixed ] && { git apply guest-bootstrap-fix.patch && git diff --stat; }
  D=/srv/$v
  if [ "$v" = fixed ]; then
    echo "== fixed 0. the server set up by the version on main, updated"
    S /srv/main "$REPO" build
  fi
  echo "== $v 1. first setup"; S "$D" "$REPO" build
  echo "== $v 2. folders go to the service user"; S "$D" "$REPO" service
  echo "== $v 3. second setup"; S "$D" "$REPO" build
  df -h /srv | tail -1
done
echo "ALL DONE"
