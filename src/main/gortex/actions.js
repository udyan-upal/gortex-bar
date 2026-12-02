'use strict';

/**
 * User-initiated gortex mutations. Every function returns { ok, message, detail? }
 * so the renderer can show one toast and never parse prose.
 */

const fs = require('node:fs');
const cli = require('./cli');

const ok = (message, detail) => ({ ok: true, message, detail });
const fail = (message, detail) => ({ ok: false, message, detail });

function firstLine(text) {
  return String(text || '')
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .filter((l) => !/^[-\\|┌└├│─]/.test(l))[0] || '';
}

async function pollUntilUp({ tries = 40, every = 500 } = {}) {
  for (let i = 0; i < tries; i++) {
    const res = await cli.run(['daemon', 'status', '--format', 'json'], { timeout: 4000 });
    if (res.ok) return true;
    await new Promise((r) => setTimeout(r, every));
  }
  return false;
}

async function daemon(action) {
  if (action === 'start') {
    const before = await cli.run(['daemon', 'status', '--format', 'json'], { timeout: 4000 });
    if (before.ok) return ok('Daemon is already running.');

    const res = await cli.run(['daemon', 'start', '--detach'], { json: false, timeout: 30000 });
    if (!res.ok) return fail('Could not start the daemon.', res.error?.message || firstLine(res.stderr));

    const up = await pollUntilUp();
    return up
      ? ok('Daemon started.')
      : fail('Daemon did not become ready in time.', 'Check gortex daemon logs.');
  }

  if (action === 'stop') {
    const res = await cli.run(['daemon', 'stop'], { json: false, timeout: 20000 });
    if (!res.ok) return fail('Could not stop the daemon.', res.error?.message || firstLine(res.stderr));
    return ok('Daemon stopped.');
  }

  if (action === 'restart') {
    const res = await cli.run(['daemon', 'restart'], { json: false, timeout: 45000 });
    if (!res.ok) return fail('Could not restart the daemon.', res.error?.message || firstLine(res.stderr));
    const up = await pollUntilUp();
    return up ? ok('Daemon restarted.') : fail('Daemon did not come back up.', 'Check gortex daemon logs.');
  }

  return fail(`Unknown daemon action: ${action}`);
}

async function sync(opts = {}) {
  const cwd = opts.cwd;
  const steps = [];

  const reconcile = await cli.run(['repos', 'reconcile', '--format', 'json'], {
    timeout: 30000,
    cwd: cwd || undefined,
  });
  steps.push({ name: 'reconcile', ok: reconcile.ok, error: reconcile.error?.message || '' });

  const reload = await cli.run(['daemon', 'reload'], { json: false, timeout: 20000 });
  steps.push({ name: 'reload', ok: reload.ok, error: reload.error?.message || '' });

  if (!reload.ok) {
    return {
      ok: false,
      message: 'Sync could not reach the daemon.',
      detail: steps.map((s) => (s.ok ? '' : `${s.name}: ${s.error}`)).filter(Boolean).join(' · '),
      steps,
    };
  }

  return {
    ok: true,
    message: reconcile.ok ? 'Synced.' : 'Synced · reconcile skipped.',
    detail: reconcile.ok ? '' : reconcile.error?.message || '',
    steps,
  };
}

/** Sync must run from inside a tracked checkout; the CLI resolves scope from cwd. */
function trackedCwd(snapshot) {
  const repo = (snapshot?.repos || []).find((r) => r.path);
  return repo ? repo.path : undefined;
}

async function repo(action, targetPath, snapshot) {
  if (!targetPath || typeof targetPath !== 'string') return fail('No repository given.');

  const tracked = (snapshot?.repos || []).some((r) => r.path === targetPath);
  if (!tracked) return fail('That repository is not tracked by gortex.');

  if (action === 'reindex') {
    if (!fs.existsSync(targetPath)) return fail('That folder no longer exists.', targetPath);
    const res = await cli.run(['track', targetPath, '--wait', '--wait-timeout', '120s'], {
      json: false,
      timeout: 130000,
    });
    if (!res.ok) return fail('Reindex failed.', res.error?.message || firstLine(res.stderr));
    return ok('Repository reindexed.');
  }

  if (action === 'untrack') {
    const res = await cli.run(['untrack', targetPath, '--confirm'], { json: false, timeout: 20000 });
    if (!res.ok) return fail('Untrack failed.', res.error?.message || firstLine(res.stderr));
    return ok('Repository untracked.');
  }

  return fail(`Unknown repo action: ${action}`);
}

async function setDaemonLoginItem(enabled) {
  const args = [enabled ? 'install-service' : 'uninstall-service'];
  const res = await cli.run(['daemon', ...args], { json: false, timeout: 30000 });
  if (!res.ok) {
    return fail(
      enabled ? 'Could not install the login item.' : 'Could not remove the login item.',
      res.error?.message || firstLine(res.stderr),
    );
  }
  return ok(enabled ? 'Daemon will start at login.' : 'Daemon login item removed.');
}

/** `gortex daemon service-status` prints a sentence; installed when it isn't the "not installed" one. */
async function serviceStatus() {
  const res = await cli.run(['daemon', 'service-status'], { json: false, timeout: 8000 });
  if (!res.ok) return false;
  return !/not installed/i.test(res.stdout || '');
}

module.exports = { daemon, sync, repo, setDaemonLoginItem, serviceStatus, trackedCwd, pollUntilUp };
