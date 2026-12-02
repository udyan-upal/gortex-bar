use crate::settings;
use anyhow::{Context, Result, anyhow};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tokio_rustls::TlsAcceptor;

pub const DASHBOARD_HOST: &str = "dash.gortex.local";
pub const DASHBOARD_LOOPBACK_IP: &str = "127.0.0.47";
pub const DASHBOARD_PUBLIC_ORIGIN: &str = "https://dash.gortex.local";
pub const DASHBOARD_PUBLIC_URL: &str = "https://dash.gortex.local/";

const PF_ANCHOR_NAME: &str = "dev.gortex.bar";
const PF_ANCHOR_PATH: &str = "/etc/pf.anchors/dev.gortex.bar";
const LAUNCH_DAEMON_PATH: &str = "/Library/LaunchDaemons/dev.gortex.bar.local-domain.plist";

pub fn certs_dir() -> PathBuf {
    settings::app_data_dir().join("certs")
}

pub fn ca_cert_path() -> PathBuf {
    certs_dir().join("gortex-local-ca.crt")
}

pub fn ca_key_path() -> PathBuf {
    certs_dir().join("gortex-local-ca.key")
}

pub fn leaf_cert_path() -> PathBuf {
    certs_dir().join("dash.gortex.local.crt")
}

pub fn leaf_key_path() -> PathBuf {
    certs_dir().join("dash.gortex.local.key")
}

fn find_openssl() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/openssl", "/usr/local/bin/openssl", "/usr/bin/openssl"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn run_openssl(openssl: &Path, args: &[&str]) -> Result<()> {
    let output = Command::new(openssl)
        .args(args)
        .output()
        .with_context(|| format!("failed to run {}", openssl.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("openssl failed: {}", stderr.trim()));
    }
    Ok(())
}

/// Generates a local Root CA and leaf TLS certificate for `dash.gortex.local` in
/// `~/Library/Application Support/gortex-bar/certs/` if not already present.
pub fn ensure_certs() -> Result<()> {
    ensure_certs_in(&certs_dir())
}

pub fn ensure_certs_in(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let ca_crt = dir.join("gortex-local-ca.crt");
    let ca_key = dir.join("gortex-local-ca.key");
    let leaf_crt = dir.join("dash.gortex.local.crt");
    let leaf_key = dir.join("dash.gortex.local.key");

    if ca_crt.is_file() && ca_key.is_file() && leaf_crt.is_file() && leaf_key.is_file() {
        return Ok(());
    }

    let openssl = find_openssl().ok_or_else(|| anyhow!("openssl was not found on this machine"))?;

    if !ca_crt.is_file() || !ca_key.is_file() {
        let ca_ext = dir.join("ca.ext");
        fs::write(
            &ca_ext,
            "[req]\ndistinguished_name=dn\nx509_extensions=v3_ca\nprompt=no\n\
             [dn]\nCN=gortex-bar Local CA\nO=gortex-bar\n\
             [v3_ca]\nbasicConstraints=critical,CA:TRUE,pathlen:0\n\
             keyUsage=critical,keyCertSign,cRLSign\n\
             subjectKeyIdentifier=hash\n",
        )?;
        run_openssl(
            &openssl,
            &[
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-days",
                "3650",
                "-keyout",
                &ca_key.to_string_lossy(),
                "-out",
                &ca_crt.to_string_lossy(),
                "-config",
                &ca_ext.to_string_lossy(),
            ],
        )?;
        let _ = fs::remove_file(&ca_ext);
    }

    let csr = dir.join("dash.gortex.local.csr");
    let leaf_ext = dir.join("leaf.ext");
    fs::write(
        &leaf_ext,
        format!(
            "basicConstraints=critical,CA:FALSE\n\
             keyUsage=critical,digitalSignature,keyEncipherment\n\
             extendedKeyUsage=serverAuth\n\
             subjectAltName=DNS:{DASHBOARD_HOST},IP:{DASHBOARD_LOOPBACK_IP},IP:127.0.0.1\n"
        ),
    )?;

    run_openssl(
        &openssl,
        &[
            "req",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            &leaf_key.to_string_lossy(),
            "-out",
            &csr.to_string_lossy(),
            "-subj",
            &format!("/CN={DASHBOARD_HOST}/O=gortex-bar"),
        ],
    )?;

    let leaf_only = dir.join("dash.gortex.local.leaf.crt");
    let serial = dir.join("gortex-local-ca.srl");
    run_openssl(
        &openssl,
        &[
            "x509",
            "-req",
            "-in",
            &csr.to_string_lossy(),
            "-CA",
            &ca_crt.to_string_lossy(),
            "-CAkey",
            &ca_key.to_string_lossy(),
            "-CAcreateserial",
            "-CAserial",
            &serial.to_string_lossy(),
            "-out",
            &leaf_only.to_string_lossy(),
            "-days",
            "825",
            "-sha256",
            "-extfile",
            &leaf_ext.to_string_lossy(),
        ],
    )?;

    // Concatenate leaf + CA into fullchain PEM so clients always have the full chain.
    let mut chain = fs::read(&leaf_only)?;
    if !chain.ends_with(b"\n") {
        chain.push(b'\n');
    }
    chain.extend_from_slice(&fs::read(&ca_crt)?);
    fs::write(&leaf_crt, chain)?;

    let _ = fs::remove_file(&csr);
    let _ = fs::remove_file(&leaf_ext);
    let _ = fs::remove_file(&leaf_only);
    let _ = fs::remove_file(&serial);
    Ok(())
}

pub fn load_tls_acceptor() -> Result<TlsAcceptor> {
    load_tls_acceptor_from(&leaf_cert_path(), &leaf_key_path())
}

pub fn load_tls_acceptor_from(cert_path: &Path, key_path: &Path) -> Result<TlsAcceptor> {
    let _ = rustls::crypto::ring::default_provider().install_default();

    let cert_file = File::open(cert_path)
        .with_context(|| format!("failed to open TLS certificate {}", cert_path.display()))?;
    let mut cert_reader = BufReader::new(cert_file);
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("failed to parse TLS certificate PEM")?;
    if certs.is_empty() {
        return Err(anyhow!("no certificates found in {}", cert_path.display()));
    }

    let key_file = File::open(key_path)
        .with_context(|| format!("failed to open TLS key {}", key_path.display()))?;
    let mut key_reader = BufReader::new(key_file);
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)
        .context("failed to parse TLS private key PEM")?
        .ok_or_else(|| anyhow!("no private key found in {}", key_path.display()))?;

    let mut config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("failed to build rustls ServerConfig")?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

pub fn is_hosts_configured() -> bool {
    let Ok(hosts) = fs::read_to_string("/etc/hosts") else {
        return false;
    };
    hosts.lines().any(|line| {
        let active = line.split('#').next().unwrap_or("").trim();
        let mut parts = active.split_whitespace();
        let ip = parts.next().unwrap_or("");
        (ip == DASHBOARD_LOOPBACK_IP || ip == "127.0.0.1")
            && parts.any(|h| h.eq_ignore_ascii_case(DASHBOARD_HOST))
    })
}

pub fn is_loopback_alias_up() -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("/sbin/ifconfig")
            .arg("lo0")
            .output()
            .ok()
            .map(|o| {
                o.status.success()
                    && String::from_utf8_lossy(&o.stdout).contains(DASHBOARD_LOOPBACK_IP)
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn is_pf_anchor_configured(port: u16) -> bool {
    let Ok(anchor) = fs::read_to_string(PF_ANCHOR_PATH) else {
        return false;
    };
    let Ok(pf_conf) = fs::read_to_string("/etc/pf.conf") else {
        return false;
    };
    anchor.contains(DASHBOARD_LOOPBACK_IP)
        && anchor.contains(&format!("port {port}"))
        && pf_conf.contains(PF_ANCHOR_NAME)
}

pub fn is_ca_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        let leaf = leaf_cert_path();
        if !leaf.is_file() {
            return false;
        }
        Command::new("/usr/bin/security")
            .args([
                "verify-cert",
                "-c",
                &leaf.to_string_lossy(),
                "-p",
                "ssl",
                "-s",
                DASHBOARD_HOST,
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn is_local_domain_ready(port: u16) -> bool {
    leaf_cert_path().is_file()
        && leaf_key_path().is_file()
        && is_hosts_configured()
        && is_loopback_alias_up()
        && is_pf_anchor_configured(port)
        && is_ca_trusted()
}

/// Ensures `https://dash.gortex.local/` is routed to `127.0.0.1:<port>` with a locally trusted
/// TLS certificate. Prompts once via macOS native administrator authorization if setup is needed.
pub fn ensure_local_domain_setup(port: u16) -> std::result::Result<(), String> {
    ensure_certs().map_err(|e| e.to_string())?;

    if is_local_domain_ready(port) {
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let ca_crt = ca_cert_path();
        let ca_crt_str = ca_crt.to_string_lossy();
        let script_path = std::env::temp_dir().join(format!(
            "gortex-bar-setup-domain-{}.sh",
            std::process::id()
        ));

        let setup_script = format!(
            r#"#!/bin/sh
set -e

HOST="{DASHBOARD_HOST}"
IP="{DASHBOARD_LOOPBACK_IP}"
PORT="{port}"
ANCHOR_NAME="{PF_ANCHOR_NAME}"
ANCHOR_PATH="{PF_ANCHOR_PATH}"
DAEMON_PATH="{LAUNCH_DAEMON_PATH}"
CA_CERT="{ca_crt_str}"

# 1. Dedicated loopback alias so port 443 never collides with 127.0.0.1:443
/sbin/ifconfig lo0 alias "$IP" up

# 2. Map dash.gortex.local -> 127.0.0.47 in /etc/hosts
if ! /usr/bin/grep -Eq "^[[:space:]]*$IP[[:space:]].*\b$HOST\b" /etc/hosts; then
  /usr/bin/sed -i '' "/# gortex-bar\$/d" /etc/hosts
  /bin/echo "$IP $HOST # gortex-bar" >> /etc/hosts
fi

# 3. Forward 127.0.0.47:443 -> 127.0.0.1:<port> via macOS pf
/bin/mkdir -p /etc/pf.anchors
/bin/cat > "$ANCHOR_PATH" <<PFEOF
rdr pass on lo0 inet proto tcp from any to $IP port 443 -> 127.0.0.1 port $PORT
PFEOF

if ! /usr/bin/grep -q "rdr-anchor \"$ANCHOR_NAME\"" /etc/pf.conf; then
  /bin/cat >> /etc/pf.conf <<CONFEOF

# gortex-bar local dashboard HTTPS forwarding
rdr-anchor "$ANCHOR_NAME"
load anchor "$ANCHOR_NAME" from "$ANCHOR_PATH"
CONFEOF
fi

/sbin/pfctl -E -f /etc/pf.conf >/dev/null 2>&1 || /sbin/pfctl -f /etc/pf.conf

# 4. Persist loopback alias + pf anchor across reboots
/bin/cat > "$DAEMON_PATH" <<PLISTEOF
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
    <string>/sbin/ifconfig lo0 alias $IP up &amp;&amp; /sbin/pfctl -E -f /etc/pf.conf</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
PLISTEOF
/usr/sbin/chown root:wheel "$DAEMON_PATH"
/bin/chmod 644 "$DAEMON_PATH"

# 5. Trust the local Root CA in System Keychain
/usr/bin/security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain "$CA_CERT"

# 6. Refresh macOS DNS resolver cache
/usr/bin/dscacheutil -flushcache >/dev/null 2>&1 || true
/usr/bin/killall -HUP mDNSResponder >/dev/null 2>&1 || true
"#
        );

        fs::write(&script_path, setup_script)
            .map_err(|e| format!("Failed to prepare domain setup script: {e}"))?;

        let applescript = format!(
            "do shell script \"/bin/sh \" & quoted form of \"{}\" with administrator privileges with prompt \"gortex-bar needs one-time permission to enable https://{DASHBOARD_HOST}/ locally.\"",
            script_path.to_string_lossy()
        );

        let output = Command::new("/usr/bin/osascript")
            .args(["-e", &applescript])
            .output();

        let _ = fs::remove_file(&script_path);

        match output {
            Ok(out) if out.status.success() => Ok(()),
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                Err(if err.is_empty() {
                    "Administrator setup was cancelled.".to_string()
                } else {
                    err
                })
            }
            Err(err) => Err(format!("Could not run macOS setup prompt: {err}")),
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = port;
        Err("Local domain setup is only automated on macOS.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_and_loads_local_tls_cert() {
        let dir = std::env::temp_dir().join(format!("gortex-bar-tls-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        ensure_certs_in(&dir).expect("should generate CA + leaf cert");
        let acceptor = load_tls_acceptor_from(
            &dir.join("dash.gortex.local.crt"),
            &dir.join("dash.gortex.local.key"),
        );
        assert!(acceptor.is_ok(), "failed to load TLS acceptor: {:?}", acceptor.err());

        let _ = fs::remove_dir_all(&dir);
    }
}
