#!/usr/bin/env bash
set -euo pipefail

# Reverses scripts/setup-local-domain.sh cleanly.
#
#   sudo ./scripts/teardown-local-domain.sh

if [[ "${EUID}" -ne 0 ]]; then
  echo "  Please run with sudo: sudo $0" >&2
  exit 1
fi

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(eval echo "~${TARGET_USER}")"
CERT_DIR="${TARGET_HOME}/Library/Application Support/gortex-bar/certs"
CA_CRT="${CERT_DIR}/gortex-local-ca.crt"

IP="127.0.0.47"
ANCHOR_NAME="dev.gortex.bar"
ANCHOR_PATH="/etc/pf.anchors/${ANCHOR_NAME}"
DAEMON_PATH="/Library/LaunchDaemons/dev.gortex.bar.local-domain.plist"

if [[ -f "$CA_CRT" ]]; then
  /usr/bin/security remove-trusted-cert -d "$CA_CRT" 2>/dev/null || true
fi

rm -f "$DAEMON_PATH" "$ANCHOR_PATH"
sed -i '' "/# gortex-bar$/d" /etc/hosts
sed -i '' "/# gortex-bar local dashboard HTTPS forwarding/d" /etc/pf.conf
sed -i '' "/${ANCHOR_NAME}/d" /etc/pf.conf

/sbin/ifconfig lo0 -alias "$IP" 2>/dev/null || true
/sbin/pfctl -f /etc/pf.conf >/dev/null 2>&1 || true
/usr/bin/dscacheutil -flushcache >/dev/null 2>&1 || true
/usr/bin/killall -HUP mDNSResponder >/dev/null 2>&1 || true

echo ""
echo "  ✓ Removed dash.gortex.local routing and local CA trust."
echo ""
