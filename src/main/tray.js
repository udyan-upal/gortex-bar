'use strict';

const path = require('node:path');
const { Tray, Menu, nativeImage, app } = require('electron');
const settings = require('./settings');

let tray = null;
let lastTitle = null;

function compact(n) {
  if (!n) return '0';
  if (n < 1000) return String(Math.round(n));
  if (n < 1_000_000) return `${Math.round(n / 1000)}k`;
  if (n < 10_000_000) return `${(n / 1_000_000).toFixed(2).replace(/\.?0+$/, '')}M`;
  return `${Math.round(n / 1_000_000)}M`;
}

function titleFor(snapshot, prefs) {
  if (!prefs || prefs.menuBarMetric === 'off' || prefs.menuBarMetric === 'status') return '';
  const savings = snapshot && snapshot.savings;
  if (!savings) return '';
  const bucket = prefs.menuBarMetric === 'today' ? savings.buckets.today : savings.buckets.week;
  if (!bucket || !bucket.saved) return '';
  return compact(bucket.saved);
}

function tooltipFor(snapshot) {
  if (!snapshot) return 'gortex';
  const parts = [snapshot.daemon ? `gortex ${snapshot.daemon.version}` : 'gortex (daemon offline)'];
  if (snapshot.savings) parts.push(`${compact(snapshot.savings.buckets.week.saved)} tokens saved · 7d`);
  if (snapshot.repos && snapshot.repos.length) parts.push(`${snapshot.repos.length} repos`);
  return parts.join('\n');
}

function update(snapshot) {
  if (!tray || tray.isDestroyed()) return;
  const prefs = settings.read();
  const title = titleFor(snapshot, prefs);
  if (title !== lastTitle) {
    tray.setTitle(title ? ` ${title}` : '');
    lastTitle = title;
  }
  tray.setToolTip(tooltipFor(snapshot));
}

function create({ onToggle, onRefresh, onSync, onDaemon, onSettings, onQuit }) {
  const iconPath = path.join(__dirname, '..', '..', 'assets', 'trayTemplate.png');
  const icon = nativeImage.createFromPath(iconPath);
  if (icon.isEmpty()) {
    // Last-resort 18px dot so the app is never invisible.
    icon.addRepresentation({ scaleFactor: 1, width: 18, height: 18, buffer: Buffer.alloc(18 * 18 * 4) });
  } else {
    icon.setTemplateImage(true);
  }

  tray = new Tray(icon);
  tray.setIgnoreDoubleClickEvents(true);

  const menu = Menu.buildFromTemplate([
    { label: 'Show gortex', click: () => onToggle() },
    { label: 'Refresh now', click: () => onRefresh() },
    { label: 'Sync', click: () => onSync() },
    { type: 'separator' },
    {
      label: 'Start daemon',
      click: () => onDaemon('start'),
    },
    {
      label: 'Stop daemon',
      click: () => onDaemon('stop'),
    },
    { type: 'separator' },
    { label: 'Settings…', click: () => onSettings() },
    { label: 'Open gortex docs', click: () => require('electron').shell.openExternal('https://gortex.dev/docs') },
    { type: 'separator' },
    { label: `Quit ${app.getName()}`, accelerator: 'Command+Q', click: () => onQuit() },
  ]);

  tray.on('click', () => onToggle());
  tray.on('right-click', () => tray.popUpContextMenu(menu));

  return tray;
}

function get() {
  return tray;
}

module.exports = { create, get, update, compact };
