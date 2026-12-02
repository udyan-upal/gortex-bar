const path = require('path');
const {
  app,
  BrowserWindow,
  Tray,
  Menu,
  nativeImage,
  screen,
  ipcMain,
} = require('electron');

let tray = null;
let popoverWindow = null;
let lastBlurAt = 0;

function createPopoverWindow() {
  const win = new BrowserWindow({
    width: 240,
    height: 120,
    show: false,
    frame: false,
    resizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    vibrancy: 'popover',
    visualEffectState: 'active',
    transparent: true,
    hasShadow: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  win.loadFile(path.join(__dirname, 'index.html'));

  win.on('blur', () => {
    if (!win.webContents.isDevToolsOpened()) {
      lastBlurAt = Date.now();
      win.hide();
    }
  });

  return win;
}

function positionWindowUnderTray(win, trayBounds) {
  const windowBounds = win.getBounds();
  const display = screen.getDisplayNearestPoint({
    x: trayBounds.x,
    y: trayBounds.y,
  });
  const workArea = display.workArea;

  let x = Math.round(trayBounds.x + trayBounds.width / 2 - windowBounds.width / 2);
  let y = Math.round(trayBounds.y + trayBounds.height + 4);

  const minX = workArea.x + 8;
  const maxX = workArea.x + workArea.width - windowBounds.width - 8;
  x = Math.max(minX, Math.min(x, maxX));

  const maxY = workArea.y + workArea.height - windowBounds.height - 8;
  y = Math.min(y, maxY);

  win.setPosition(x, y, false);
}

function togglePopover() {
  if (!popoverWindow || popoverWindow.isDestroyed()) {
    popoverWindow = createPopoverWindow();
  }

  if (popoverWindow.isVisible()) {
    popoverWindow.hide();
    return;
  }

  // Avoid immediately re-opening when a tray click triggers blur just before click
  if (Date.now() - lastBlurAt < 150) {
    return;
  }

  const trayBounds = tray.getBounds();
  positionWindowUnderTray(popoverWindow, trayBounds);
  popoverWindow.show();
  popoverWindow.focus();
}

function createTray() {
  const iconPath = path.join(__dirname, 'assets', 'trayTemplate.png');
  const icon = nativeImage.createFromPath(iconPath);
  icon.setTemplateImage(true);

  tray = new Tray(icon);
  tray.setToolTip('Hello World');

  const contextMenu = Menu.buildFromTemplate([
    { label: 'Show Hello World', click: () => togglePopover() },
    { type: 'separator' },
    { label: 'Quit', role: 'quit' },
  ]);

  tray.on('click', () => {
    togglePopover();
  });

  tray.on('right-click', () => {
    tray.popUpContextMenu(contextMenu);
  });
}

app.whenReady().then(() => {
  if (process.platform === 'darwin' && app.dock) {
    app.dock.hide();
  }

  popoverWindow = createPopoverWindow();
  createTray();
});

ipcMain.on('app:quit', () => {
  app.quit();
});

app.on('window-all-closed', (event) => {
  // Keep menu bar app active when no windows are visible
  event.preventDefault();
});
