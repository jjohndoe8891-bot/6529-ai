#!/usr/bin/env bash
# Does a second deploy/aws/bootstrap.sh run get past the guest build's folder
# checks? Uses bootstrap.sh's own make_guest_image and the `install -d`, chown
# and chmod lines of its install_service. mmdebstrap is left uninstalled, so
# a build that passes the folder checks stops right after them.
# Only for a throwaway Linux runner.
set -uo pipefail
umask 022
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only on a throwaway GitHub runner"; exit 1; }
REPO="$PWD"
command -v mmdebstrap >/dev/null && { echo "mmdebstrap is installed: this check would build"; exit 1; }
stat -c "%U %a %n" / /opt /srv; getfacl -p /opt /srv 2>/dev/null | grep default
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
  (make_guest_image); echo "rc=$?"; echo "guest-build.log: $(cat "$DATA/guest-build.log")"
else
  eval "$(sed -n '/^install_service() {/,/^  chmod 1775/p' "$REPO/deploy/aws/bootstrap.sh" | sed 1d)"
  stat -c '%U:%G %a %n' "$DATA" "$DATA/host" "$DATA/host/guest"
fi
EOF
echo "== 1. first setup, new server"
sudo bash step.sh /srv/t1 "$REPO" build
echo "== 2. the end of that setup gives folders to the service user"
sudo bash step.sh /srv/t1 "$REPO" service
echo "== 3. second setup, same server"
sudo bash step.sh /srv/t1 "$REPO" build
echo "== control: second setup without step 2 (a new folder)"
sudo bash step.sh /srv/t2 "$REPO" build
sudo bash step.sh /srv/t2 "$REPO" build
echo "== control: the build script before #275, after step 2"
git fetch -q --depth 1 https://github.com/6529-Collections/6529-ai 4403a6ac762aa7067d54f3afd85adce75cbd7186
git show FETCH_HEAD:deploy/guest/build.sh >old-build.sh && cp old-build.sh deploy/guest/build.sh
sudo bash step.sh /srv/t3 "$REPO" build
sudo bash step.sh /srv/t3 "$REPO" service
sudo bash step.sh /srv/t3 "$REPO" build
echo "ALL DONE"
