#!/usr/bin/env bash
set -euo pipefail

# One-time macOS setup for https://dash.gortex.local/ (no port in URL).
#
#   sudo ./scripts/setup-local-domain.sh
#
# What it configures:
#   1. Local Root CA + leaf TLS cert for dash.gortex.local in
#      ~/Library/Application Support/gortex-bar/certs/
#   2. Loopback alias 127.0.0.47 on lo0 + /etc/hosts entry for dash.gortex.local
#   3. macOS pf anchor forwarding 127.0.0.47:443 -> 127.0.0.1:4748
#   4. LaunchDaemon restoring the lo0 alias + pf anchor on reboot
#   5. Trusts the local Root CA in /Library/Keychains/System.keychain

if [[ "${EUID}" -ne 0 ]]; then
  echo "  Please run with sudo: sudo $0" >&2
  exit 1
fi

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(eval echo "~${TARGET_USER}")"
CERT_DIR="${TARGET_HOME}/Library/Application Support/gortex-bar/certs"
CA_CRT="${CERT_DIR}/gortex-local-ca.crt"
CA_KEY="${CERT_DIR}/gortex-local-ca.key"
LEAF_CRT="${CERT_DIR}/dash.gortex.local.crt"
LEAF_KEY="${CERT_DIR}/dash.gortex.local.key"

HOST="dash.gortex.local"
IP="127.0.0.47"
PORT="4748"
ANCHOR_NAME="dev.gortex.bar"
ANCHOR_PATH="/etc/pf.anchors/${ANCHOR_NAME}"
DAEMON_PATH="/Library/LaunchDaemons/dev.gortex.bar.local-domain.plist"

OPENSSL_BIN="$(command -v openssl || echo /usr/bin/openssl)"
if [[ -x /opt/homebrew/bin/openssl ]]; then
  OPENSSL_BIN="/opt/homebrew/bin/openssl"
fi

mkdir -p "$CERT_DIR"

if [[ ! -f "$CA_CRT" || ! -f "$CA_KEY" ]]; then
  CA_EXT="$(mktemp)"
  cat > "$CA_EXT" <<'EOF'
[req]
distinguished_name=dn
x509_extensions=v3_ca
prompt=no
[dn]
CN=gortex-bar Local CA
O=gortex-bar
[v3_ca]
basicConstraints=critical,CA:TRUE,pathlen:0
keyUsage=critical,keyCertSign,cRLSign
subjectKeyIdentifier=hash
EOF
  "$OPENSSL_BIN" req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$CA_KEY" -out "$CA_CRT" -config "$CA_EXT"
  rm -f "$CA_EXT"
fi

if [[ ! -f "$LEAF_CRT" || ! -f "$LEAF_KEY" ]]; then
  CSR="$(mktemp)"
  LEAF_EXT="$(mktemp)"
  LEAF_ONLY="$(mktemp)"
  SERIAL="$(mktemp)"
  cat > "$LEAF_EXT" <<EOF
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=serverAuth
subjectAltName=DNS:${HOST},IP:${IP},IP:127.0.0.1
EOF
  "$OPENSSL_BIN" req -newkey rsa:2048 -nodes \
    -keyout "$LEAF_KEY" -out "$CSR" -subj "/CN=${HOST}/O=gortex-bar"
  "$OPENSSL_BIN" x509 -req -in "$CSR" -CA "$CA_CRT" -CAkey "$CA_KEY" \
    -CAcreateserial -CAserial "$SERIAL" -out "$LEAF_ONLY" -days 825 -sha256 \
    -extfile "$LEAF_EXT"
  cat "$LEAF_ONLY" "$CA_CRT" > "$LEAF_CRT"
  rm -f "$CSR" "$LEAF_EXT" "$LEAF_ONLY" "$SERIAL"
fi

chown -R "${TARGET_USER}:staff" "$CERT_DIR"
chmod 600 "$CA_KEY" "$LEAF_KEY"

# 1. Loopback alias
/sbin/ifconfig lo0 alias "$IP" up

# 2. /etc/hosts entry
if ! grep -Eq "^[[:space:]]*${IP}[[:space:]].*\b${HOST}\b" /etc/hosts; then
  sed -i '' "/# gortex-bar$/d" /etc/hosts
  echo "${IP} ${HOST} # gortex-bar" >> /etc/hosts
fi

# 3. macOS pf forwarding 127.0.0.47:443 -> 127.0.0.1:4748
mkdir -p /etc/pf.anchors
cat > "$ANCHOR_PATH" <<EOF
rdr pass on lo0 inet proto tcp from any to ${IP} port 443 -> 127.0.0.1 port ${PORT}
EOF

if ! grep -q "rdr-anchor \"${ANCHOR_NAME}\"" /etc/pf.conf; then
  cat >> /etc/pf.conf <<EOF

# gortex-bar local dashboard HTTPS forwarding
rdr-anchor "${ANCHOR_NAME}"
load anchor "${ANCHOR_NAME}" from "${ANCHOR_PATH}"
EOF
fi

/sbin/pfctl -E -f /etc/pf.conf >/dev/null 2>&1 || /sbin/pfctl -f /etc/pf.conf

# 4. LaunchDaemon to keep lo0 alias and pf rule active across reboots
cat > "$DAEMON_PATH" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.gortex.bar.local-domain</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/sh</string>
    <string>-c</string>
    <string>/sbin/ifconfig lo0 alias ${IP} up &amp;&amp; /sbin/pfctl -E -f /etc/pf.conf</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
EOF
chown root:wheel "$DAEMON_PATH"
chmod 644 "$DAEMON_PATH"

# 5. Trust local Root CA in System Keychain
/usr/bin/security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain "$CA_CRT"

# 6. Flush macOS DNS cache
/usr/bin/dscacheutil -flushcache >/dev/null 2>&1 || true
/usr/bin/killall -HUP mDNSResponder >/dev/null 2>&1 || true

echo ""
echo "  ✓ Enabled https://${HOST}/ (routed to 127.0.0.1:${PORT})"
echo ""
