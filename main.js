'use strict';

const { app, ipcMain, nativeTheme, screen } = require('electron');

const settings = require('./src/main/settings');
const store = require('./src/main/state');
const scheduler = require('./src/main/scheduler');
const cli = require('./src/main/gortex/cli');
const actions = require('./src/main/gortex/actions');
const win = require('./src/main/window');
const tray = require('./src/main/tray');
const ipc = require('./src/main/ipc');
const dashboard = require('./src/main/dashboard');

let quitting = false;

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', () => win.show(tray.get()));
}

function broadcast(event) {
  win.send('gx:event', event);
  if (event.type === 'snapshot') tray.update(event.snapshot);
}

app.whenReady().then(() => {
  if (process.platform === 'darwin' && app.dock) app.dock.hide();
  if (process.env.GX_SHOT_THEME === 'light') nativeTheme.themeSource = 'light';
  if (process.env.GX_SHOT_THEME === 'dark') nativeTheme.themeSource = 'dark';

  const prefs = settings.read();
  if (prefs.binaryPath) cli.setBinaryPath(prefs.binaryPath);
  dashboard.setIdleMs(prefs.dashboardIdleMs);

  win.create();

  tray.create({
    onToggle: () => win.toggle(tray.get()),
    onDashboard: async () => {
      const res = await openDashboard();
      if (res && res.message) broadcast({ type: 'toast', ...res });
    },
    onStopDashboard: () => {
      if (dashboard.stop()) {
        broadcast({ type: 'toast', ok: true, message: 'Dashboard server stopped.' });
      }
    },
    isDashboardRunning: () => dashboard.isRunning(),
    onRefresh: () => scheduler.refresh({ force: true, reason: 'tray' }),
    onSync: async () => {
      const res = await runAction(
        () => actions.sync({ cwd: actions.trackedCwd(store.get()) }),
        'sync',
      );
      broadcast({ type: 'toast', ...res });
    },
    onDaemon: async (action) => {
      const res = await runAction(() => actions.daemon(action), 'daemon:' + action);
      broadcast({ type: 'toast', ...res });
    },
    onSettings: () => {
      win.send('gx:event', { type: 'navigate', view: 'settings' });
      win.show(tray.get());
    },
    onQuit: () => {
      quitting = true;
      process.env.GX_QUITTING = '1';
      app.quit();
    },
  });

  scheduler.setEmitter(broadcast);
  scheduler.start();

  dashboard.setListener((status) => broadcast({ type: 'dashboard', ...status }));

  ipc.register({
    snapshot: () => store.get(),
    refresh: (opts) => scheduler.refresh(opts),
    afterChange: (snapshot) => tray.update(snapshot),
    openDashboard,
    stopDashboard: () => {
      const stopped = dashboard.stop();
      return {
        ok: true,
        running: false,
        message: stopped ? 'Dashboard server stopped.' : '',
      };
    },
    isDashboardRunning: () => dashboard.isRunning(),
    onDashboardIdleChange: (ms) => dashboard.setIdleMs(ms),
  });

  ipcMain.on('gx:quit', () => {
    quitting = true;
    process.env.GX_QUITTING = '1';
    app.quit();
  });

  tray.update(store.get());

  // Prime the cache; the popover forces its own refresh on every open.
  scheduler.refresh({ reason: 'startup' });

  if (process.env.GX_SHOT) {
    const window = win.get();
    window.webContents.on('console-message', (...args) => {
      const detail = args[1];
      const message = typeof detail === 'object' && detail !== null ? detail.message : args[2];
      const level = typeof detail === 'object' && detail !== null ? detail.level : args[1];
      console.log('[renderer]', level, message);
    });
    window.webContents.once('did-finish-load', () => {
      setTimeout(async () => {
        win.show(tray.get());
        if (process.env.GX_SHOT_DISPLAY === 'retina') {
          const panels = screen.getAllDisplays();
          const target = panels.find((d) => d.scaleFactor >= 2) || screen.getPrimaryDisplay();
          window.setBounds({
            x: Math.round(target.workArea.x + 40),
            y: Math.round(target.workArea.y + 60),
            width: 340,
            height: 480,
          });
        }
        if (process.env.GX_SHOT_VIEW) {
          win.send('gx:event', {
            type: 'navigate',
            view: process.env.GX_SHOT_VIEW,
            path: process.env.GX_SHOT_REPO || '',
          });
        }
        await new Promise((r) => setTimeout(r, Number(process.env.GX_SHOT_DELAY || 2500)));
        if (process.env.GX_SHOT_OFFLINE) {
          const cached = store.get() || {};
          win.send('gx:event', {
            type: 'snapshot',
            snapshot: {
              ...cached,
              daemon: null,
              errors: [{ source: 'daemon', kind: 'daemon-down', message: 'Daemon is not running.' }],
            },
          });
          await new Promise((r) => setTimeout(r, 400));
        }
        if (process.env.GX_SHOT_DEMO === '1') {
          const demoNames = {
            'scooby-Doo': 'atlas-web',
            'type-n-flow': 'orbit-api',
            'querydeck-motion-graphics': 'comet-ui',
            'upals-portfolio': 'personal-site',
            'gortex-mac': 'gortex-bar',
          };
          const current = store.get();
          if (current && current.repos) {
            win.send('gx:event', {
              type: 'snapshot',
              snapshot: {
                ...current,
                repos: current.repos.map((repo) => ({
                  ...repo,
                  name: demoNames[repo.name] || repo.name,
                  workspace: demoNames[repo.workspace] || repo.workspace,
                  branch: repo.branch ? 'feat/search-index' : '',
                })),
              },
            });
            await new Promise((r) => setTimeout(r, 350));
          }
        }
        const latest = store.get();
        console.log('[shot] snapshot reason=%s fetchedAt=%s repos=%s', latest && latest.reason, latest && latest.fetchedAt, latest && latest.repos && latest.repos.length);
        try {
          const image = await window.webContents.capturePage();
          require('node:fs').writeFileSync(process.env.GX_SHOT, image.toPNG());
        } catch (err) {
          console.error('capture failed', err);
        }
        quitting = true;
        process.env.GX_QUITTING = '1';
        app.exit(0);
      }, 800);
    });
  }
});

async function openDashboard() {
  const result = await dashboard.open();
  if (result && result.restarted) {
    const snapshot = await scheduler.refresh({ force: true, reason: 'dashboard:http' });
    tray.update(snapshot);
    return { ...result, snapshot };
  }
  return result;
}

async function runAction(fn, reason) {
  const result = await fn();
  const snapshot = await scheduler.refresh({ force: true, reason });
  tray.update(snapshot);
  return { ...result, snapshot };
}

app.on('window-all-closed', (event) => {
  if (!quitting && event && event.preventDefault) event.preventDefault();
});

app.on('before-quit', () => {
  quitting = true;
  process.env.GX_QUITTING = '1';
  scheduler.stop();
  dashboard.stop();
});
