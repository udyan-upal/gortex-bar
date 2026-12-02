'use strict';

const path = require('node:path');
const { app, BrowserWindow, screen, shell } = require('electron');
const scheduler = require('./scheduler');

let win = null;
let lastBlurAt = 0;
let lastShownAt = 0;

function create() {
  win = new BrowserWindow({
    width: 340,
    height: 480,
    show: false,
    frame: false,
    resizable: false,
    movable: false,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    vibrancy: 'popover',
    visualEffectState: 'active',
    transparent: true,
    hasShadow: true,
    roundedCorners: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      spellcheck: false,
      devTools: process.env.GX_DEVTOOLS === '1',
    },
  });

  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });
  win.loadFile(path.join(__dirname, '..', 'renderer', 'index.html'));

  win.on('blur', () => {
    if (!win || win.isDestroyed()) return;
    if (win.webContents.isDevToolsOpened()) return;
    // Ignore transient blur events fired right as macOS dismisses a tray NSMenu.
    if (Date.now() - lastShownAt < 200) return;
    lastBlurAt = Date.now();
    hide();
  });

  win.on('close', (event) => {
    if (process.env.GX_QUITTING === '1') return;
    event.preventDefault();
    hide();
  });

  win.webContents.setWindowOpenHandler(({ url }) => {
    if (/^https:\/\//.test(url)) shell.openExternal(url);
    return { action: 'deny' };
  });

  return win;
}

function get() {
  return win;
}

function positionUnderTray(tray) {
  if (!win || !tray) return;
  let bounds;
  try {
    bounds = tray.getBounds();
  } catch {
    bounds = null;
  }
  if (!bounds || (!bounds.width && !bounds.height)) {
    // Hidden icon / no bounds: centre it near the top-right of the display.
    const display = screen.getPrimaryDisplay();
    const area = display.workArea;
    win.setPosition(
      Math.round(area.x + area.width - win.getBounds().width - 12),
      Math.round(area.y + 28),
      false,
    );
    return;
  }

  const display = screen.getDisplayNearestPoint({ x: bounds.x, y: bounds.y });
  const area = display.workArea;
  const size = win.getBounds();

  let x = Math.round(bounds.x + bounds.width / 2 - size.width / 2);
  let y = Math.round(bounds.y + bounds.height + 4);

  x = Math.max(area.x + 8, Math.min(x, area.x + area.width - size.width - 8));
  y = Math.min(y, area.y + area.height - size.height - 8);

  win.setPosition(x, y, false);
}

function show(tray) {
  if (!win || win.isDestroyed()) return;
  positionUnderTray(tray);
  lastShownAt = Date.now();
  if (process.platform === 'darwin') app.focus({ steal: true });
  win.show();
  win.focus();
  // The feature: every open refreshes. setVisible(true) forces it.
  scheduler.setVisible(true);
}

function hide() {
  if (!win || win.isDestroyed()) return;
  win.hide();
  scheduler.setVisible(false);
}

function isVisible() {
  return Boolean(win && !win.isDestroyed() && win.isVisible());
}

/**
 * Tray click. A blur fires just before the click when the popover is open;
 * treat that click as "close" instead of bouncing it back open.
 */
function toggle(tray) {
  if (isVisible()) {
    hide();
    return;
  }
  if (Date.now() - lastBlurAt < 150) return;
  show(tray);
}

function send(channel, payload) {
  if (!win || win.isDestroyed()) return;
  if (win.webContents.isLoading()) {
    win.webContents.once('did-finish-load', () => {
      if (!win.isDestroyed()) win.webContents.send(channel, payload);
    });
    return;
  }
  win.webContents.send(channel, payload);
}

function setHeight(height) {
  if (!win || win.isDestroyed()) return;
  const bounds = win.getBounds();
  if (bounds.height === height) return;
  win.setBounds({ ...bounds, height }, false);
}

module.exports = { create, get, show, hide, toggle, isVisible, send, positionUnderTray, setHeight, lastShownAt: () => lastShownAt };
