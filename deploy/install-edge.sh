#!/usr/bin/env bash
# Idempotent install of the vhost keeper on the host. Run as root:
#   /app/crm/deploy/install-edge.sh
# CI uploads deploy/ to /app/crm/deploy on every release and runs this, so edits to
# deploy/edge/* in the repo reach the host automatically.
set -euo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
install -d -m 755 /app/crm/edge
install -m 644 "$SRC/edge/crm.abuzhuma.com.conf" /app/crm/edge/crm.abuzhuma.com.conf
install -m 755 "$SRC/edge/edge-restore.sh" /app/crm/edge-restore.sh
changed=0
for u in crm-edge.service crm-edge.path crm-edge.timer; do
  if ! cmp -s "$SRC/edge/$u" "/etc/systemd/system/$u"; then
    install -m 644 "$SRC/edge/$u" "/etc/systemd/system/$u"
    changed=1
  fi
done
[ "$changed" = 1 ] && systemctl daemon-reload
systemctl reset-failed crm-edge.service crm-edge.path crm-edge.timer 2>/dev/null || true
systemctl enable --now crm-edge.path crm-edge.timer >/dev/null 2>&1
/app/crm/edge-restore.sh
systemctl is-active --quiet crm-edge.path || { echo "crm-edge.path is not active" >&2; exit 1; }
