# gortex-mac

A minimal macOS menu bar app built with Electron. It lives in the menu bar as a template (monochrome) icon — no dock icon, no main window — and shows a small vibrancy popover that says "hello world" when you click the icon.

Useful as a starting point for menu bar / tray utilities.

## Requirements

- macOS
- Node.js 22.12 or newer (required by Electron 45)
- [pnpm](https://pnpm.io) (`npm install -g pnpm`, or `brew install pnpm`)

This project uses **pnpm** and ships a `pnpm-lock.yaml`. Don't run `npm install` or `yarn install` here — that creates a `node_modules` layout the lockfile doesn't describe.

## Getting started

```bash
pnpm install
pnpm start
```

The first run downloads the Electron binary (~100 MB) into `node_modules`, so it takes a bit longer than later runs.

## Using the app

Nothing appears in the dock. Look at the menu bar, to the left of the clock:

| Action | Result |
| --- | --- |
| Click the tray icon | Toggles the "hello world" popover under the icon |
| Click elsewhere / switch apps | Popover hides automatically (it closes on blur) |
| Right-click the tray icon | Context menu: **Show Hello World**, **Quit** |
| Click **Quit** in the popover | Quits the app |
| `Ctrl+C` in the terminal | Quits the app |

## Scripts

| Command | Description |
| --- | --- |
| `pnpm start` | Run the app from source with Electron |
| `pnpm install` | Install dependencies |
| `pnpm install --frozen-lockfile` | Install exactly what the lockfile pins (CI) |

There is no packaging step configured yet — `pnpm start` is the only run mode, and the app is not bundled into a `.app`.

## Project structure

```
.
├── main.js              # Main process: tray, popover window, positioning, quit IPC
├── preload.js           # contextBridge — exposes electronAPI.quit() to the renderer
├── renderer.js          # Wires the popover's Quit button to the IPC channel
├── index.html           # Popover UI + styles (self-contained, no build step)
└── assets/
    ├── trayTemplate.png     # 18×18 menu bar icon
    └── trayTemplate@2x.png  # 36×36 Retina variant
```

## How it works

- **Tray icon.** `assets/trayTemplate.png` is loaded with `setTemplateImage(true)`, so macOS renders it correctly in both light and dark menu bars. The `@2x` file is picked up automatically for Retina displays.
- **Hidden dock.** `app.dock.hide()` runs on startup so this behaves as a menu bar app rather than a normal windowed app.
- **Popover window.** A frameless, transparent, non-resizable `BrowserWindow` using `vibrancy: 'popover'`. It is created once and reused, shown/hidden rather than recreated.
- **Positioning.** The window is centered under the tray icon and clamped to the current display's work area, so it never spills off the edge of the screen.
- **Blur-to-close.** The window hides on `blur`, unless DevTools is open. A 150 ms guard prevents a tray click from immediately reopening a window that just closed.
- **Security.** `contextIsolation: true`, `nodeIntegration: false`, plus a restrictive CSP in `index.html`. The renderer can't touch Node — quitting goes through a single `app:quit` IPC channel exposed by `preload.js`.
- **Stays alive.** `window-all-closed` is prevented, so hiding the popover doesn't quit the app.

## Customizing

- **Change the message** — edit the `.message` div in `index.html`.
- **Change the popover size** — `width` / `height` in `createPopoverWindow()` in `main.js` (keep the two in sync with the layout if you change them).
- **Change the tray icon** — replace the two PNGs in `assets/` (keep the `trayTemplate` naming so template-image behavior and the `@2x` variant still work).
- **Add an IPC action** — add a channel in `preload.js` and a matching `ipcMain` handler in `main.js`.

## Troubleshooting

**"Electron failed to install correctly"** — the binary download was interrupted. Run `pnpm exec electron --version` to trigger a re-download, or delete `node_modules` and run `pnpm install` again.

**Nothing appears in the menu bar** — the icon can be hidden if the menu bar is full or a notch is present. Quit other menu bar apps, or try with the terminal visible; check the terminal output for errors first.

**Lockfile changes on install** — make sure you're on pnpm 12 (the version pinned in `package.json`'s `packageManager` field), not another major version.

## License

ISC
