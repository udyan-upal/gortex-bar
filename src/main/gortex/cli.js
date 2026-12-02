'use strict';

/**
 * Thin wrapper around the `gortex` binary.
 *
 * Everything the app knows comes through here: three JSON commands, plus a
 * handful of lifecycle verbs. No shell, ever — argv arrays only.
 */

const { execFile } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const CANDIDATES = [
  '/opt/homebrew/bin/gortex',
  '/usr/local/bin/gortex',
  path.join(os.homedir(), '.local/bin/gortex'),
  path.join(os.homedir(), 'go/bin/gortex'),
];

let resolved = null;
let overridePath = null;

function isExecutable(p) {
  try {
    fs.accessSync(p, fs.constants.X_OK);
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

/** GUI apps don't inherit the login shell's PATH — search it, then the usual homes. */
function resolveBinary() {
  if (resolved) return resolved;
  if (overridePath && isExecutable(overridePath)) return (resolved = overridePath);

  for (const dir of (process.env.PATH || '').split(path.delimiter)) {
    if (!dir) continue;
    const candidate = path.join(dir, 'gortex');
    if (isExecutable(candidate)) return (resolved = candidate);
  }
  for (const candidate of CANDIDATES) {
    if (isExecutable(candidate)) return (resolved = candidate);
  }
  return null;
}

function setBinaryPath(p) {
  overridePath = p || null;
  resolved = null;
}

/** Pull the first JSON value out of output that may be prefixed by log lines. */
function extractJson(text) {
  const trimmed = text.trim();
  if (!trimmed) return null;
  if (trimmed[0] === '{' || trimmed[0] === '[') {
    try {
      return JSON.parse(trimmed);
    } catch {
      /* fall through to the scan below */
    }
  }
  for (let i = 0; i < trimmed.length; i++) {
    const ch = trimmed[i];
    if (ch !== '{' && ch !== '[') continue;
    try {
      return JSON.parse(trimmed.slice(i));
    } catch {
      /* keep scanning */
    }
  }
  return null;
}

function classify(code, stderr, message) {
  const text = `${stderr || ''} ${message || ''}`.toLowerCase();
  if (text.includes('daemon') && (text.includes('not running') || text.includes('unavailable') || text.includes('connect'))) {
    return 'daemon-down';
  }
  if (text.includes('no such file or directory') || code === 'ENOENT') return 'missing-binary';
  if (text.includes('killed') || text.includes('timed out')) return 'timeout';
  return 'failed';
}

const DEFAULT_TIMEOUT = 15000;

/**
 * @returns {Promise<{ok:boolean, data:any, stdout:string, stderr:string, error?:{kind:string,message:string}}>}
 */
function run(args, opts = {}) {
  const bin = resolveBinary();
  if (!bin) {
    return Promise.resolve({
      ok: false,
      data: null,
      stdout: '',
      stderr: '',
      error: {
        kind: 'missing-binary',
        message: 'gortex was not found on this machine.',
      },
    });
  }

  const timeout = opts.timeout ?? DEFAULT_TIMEOUT;
  const wantJson = opts.json !== false;

  return new Promise((resolve) => {
    execFile(
      bin,
      args,
      {
        timeout,
        maxBuffer: 16 * 1024 * 1024,
        cwd: opts.cwd || os.homedir(),
        env: { ...process.env, NO_COLOR: '1', TERM: 'dumb', CI: '1' },
      },
      (err, stdout, stderr) => {
        const out = String(stdout || '');
        const errOut = String(stderr || '');

        if (err) {
          const parsed = wantJson ? extractJson(out) : null;
          if (parsed) return resolve({ ok: true, data: parsed, stdout: out, stderr: errOut });
          const kind = err.killed
            ? 'timeout'
            : classify(err.code, errOut, err.message);
          return resolve({
            ok: false,
            data: null,
            stdout: out,
            stderr: errOut,
            error: { kind, message: (errOut || err.message || '').trim().slice(0, 400) },
          });
        }

        if (!wantJson) return resolve({ ok: true, data: out, stdout: out, stderr: errOut });

        const parsed = extractJson(out);
        if (!parsed) {
          return resolve({
            ok: false,
            data: null,
            stdout: out,
            stderr: errOut,
            error: { kind: 'parse', message: 'gortex returned output that was not JSON.' },
          });
        }
        return resolve({ ok: true, data: parsed, stdout: out, stderr: errOut });
      },
    );
  });
}

function version() {
  return run(['version', '--short'], { json: false }).then((r) =>
    r.ok ? r.stdout.trim() : null,
  );
}

module.exports = { run, resolveBinary, setBinaryPath, version, extractJson };
