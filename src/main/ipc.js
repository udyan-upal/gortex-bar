'use strict';

const { ipcMain, app, shell } = require('electron');
const settings = require('./settings');
const cli = require('./gortex/cli');
const actions = require('./gortex/actions');

const REPO_ACTIONS = new Set(['reindex', 'untrack']);
const DAEMON_ACTIONS = new Set(['start', 'stop', 'restart']);

function register({
  snapshot,
  refresh,
  afterChange,
  openDashboard,
  stopDashboard,
  isDashboardRunning,
  onDashboardIdleChange,
}) {
  ipcMain.handle('gx:bootstrap', () => ({
    snapshot: snapshot(),
    settings: settings.read(),
    appVersion: app.getVersion(),
    dashboardRunning: Boolean(isDashboardRunning && isDashboardRunning()),
  }));

  ipcMain.handle('gx:refresh', async () => {
    const snap = await refresh({ force: true, reason: 'manual' });
    return { ok: true, snapshot: snap };
  });

  ipcMain.handle('gx:sync', async () => {
    const result = await actions.sync({ cwd: actions.trackedCwd(snapshot()) });
    const snap = await refresh({ force: true, reason: 'sync' });
    afterChange(snap);
    return { ...result, snapshot: snap };
  });

  ipcMain.handle('gx:daemon', async (_event, action) => {
    if (!DAEMON_ACTIONS.has(action)) return { ok: false, message: 'Unknown daemon action.' };
    const result = await actions.daemon(action);
    const snap = await refresh({ force: true, reason: `daemon:${action}` });
    afterChange(snap);
    return { ...result, snapshot: snap };
  });

  ipcMain.handle('gx:repo', async (_event, payload) => {
    const action = payload && payload.action;
    const target = payload && payload.path;
    if (!REPO_ACTIONS.has(action)) return { ok: false, message: 'Unknown repository action.' };
    const result = await actions.repo(action, target, snapshot());
    const snap = await refresh({ force: true, reason: `repo:${action}` });
    afterChange(snap);
    return { ...result, snapshot: snap };
  });

  ipcMain.handle('gx:reveal', (_event, target) => {
    if (typeof target !== 'string') return { ok: false };
    if (!(snapshot()?.repos || []).some((r) => r.path === target)) return { ok: false };
    shell.showItemInFolder(target);
    return { ok: true };
  });

  ipcMain.handle('gx:settings:get', () => settings.read());

  ipcMain.handle('gx:settings:set', async (_event, patch) => {
    if (!patch || typeof patch !== 'object') return settings.read();

    const clean = {};
    if ([5000, 15000, 60000].includes(patch.refreshMs)) clean.refreshMs = patch.refreshMs;
    if (settings.DASHBOARD_IDLE_OPTIONS.includes(patch.dashboardIdleMs)) {
      clean.dashboardIdleMs = patch.dashboardIdleMs;
    }
    if (typeof patch.costModel === 'string' && /^[a-z0-9.-]+$/i.test(patch.costModel)) clean.costModel = patch.costModel;
    if (typeof patch.warnStale === 'boolean') clean.warnStale = patch.warnStale;
    if (typeof patch.launchAtLogin === 'boolean') {
      clean.launchAtLogin = patch.launchAtLogin;
      settings.applyLaunchAtLogin(patch.launchAtLogin);
    }

    const next = settings.write(clean);

    if ('dashboardIdleMs' in clean && typeof onDashboardIdleChange === 'function') {
      onDashboardIdleChange(next.dashboardIdleMs);
    }
    if ('costModel' in clean) await refresh({ force: true, reason: 'model' });

    afterChange(snapshot());
    return next;
  });

  ipcMain.handle('gx:daemon-login-item', async (_event, enabled) => {
    const result = await actions.setDaemonLoginItem(Boolean(enabled));
    return { ...result, settings: settings.read() };
  });

  ipcMain.handle('gx:open-docs', () => {
    shell.openExternal('https://gortex.dev/docs');
    return { ok: true };
  });

  ipcMain.handle('gx:open-dashboard', async () => {
    if (typeof openDashboard !== 'function') {
      return { ok: false, message: 'Dashboard handler is not configured.' };
    }
    return openDashboard();
  });

  ipcMain.handle('gx:stop-dashboard', () => {
    if (typeof stopDashboard !== 'function') {
      return { ok: false, message: 'Dashboard handler is not configured.' };
    }
    return stopDashboard();
  });

  ipcMain.handle('gx:bin-path', () => cli.resolveBinary());

  ipcMain.handle('gx:service-status', () => actions.serviceStatus());
}

module.exports = { register };
