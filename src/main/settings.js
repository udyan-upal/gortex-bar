'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { app } = require('electron');

const DASHBOARD_IDLE_OPTIONS = [60_000, 300_000, 900_000, 1_800_000, 0];

const DEFAULTS = {
  refreshMs: 5000,
  costModel: 'claude-opus-5',
  warnStale: true,
  launchAtLogin: false,
  binaryPath: '',
  dashboardIdleMs: 300_000,
};

let cache = null;

function file() {
  return path.join(app.getPath('userData'), 'settings.json');
}

function read() {
  if (cache) return cache;
  let stored = {};
  try {
    stored = JSON.parse(fs.readFileSync(file(), 'utf8'));
  } catch {
    stored = {};
  }
  cache = { ...DEFAULTS, ...stored };
  if (![5000, 15000, 60000].includes(cache.refreshMs)) cache.refreshMs = DEFAULTS.refreshMs;
  if (!DASHBOARD_IDLE_OPTIONS.includes(cache.dashboardIdleMs)) cache.dashboardIdleMs = DEFAULTS.dashboardIdleMs;
  return cache;
}

function write(patch) {
  const next = { ...read(), ...patch };
  cache = next;
  try {
    fs.mkdirSync(path.dirname(file()), { recursive: true });
    const tmp = `${file()}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(next, null, 2));
    fs.renameSync(tmp, file());
  } catch {
    /* settings are best-effort */
  }
  return next;
}

function applyLaunchAtLogin(enabled) {
  try {
    app.setLoginItemSettings({ openAtLogin: Boolean(enabled), openAsHidden: true });
  } catch {
    /* not fatal */
  }
}

module.exports = { read, write, applyLaunchAtLogin, DEFAULTS, DASHBOARD_IDLE_OPTIONS, file };
