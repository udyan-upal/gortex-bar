# gortex-bar

A macOS menu bar app for [gortex](https://gortex.dev/docs) — live index status, token savings per repository, and daemon control, without a terminal.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform: macOS](https://img.shields.io/badge/platform-macOS-lightgrey.svg)
![Electron](https://img.shields.io/badge/electron-45-47848f.svg)

Just the gortex mark in the menu bar, no text. Click it and the popover opens **and refreshes immediately**, every time.

![gortex-bar — token savings overview and repository detail](docs/hero.png)

Design reference: [`design/menubar-preview.html`](design/menubar-preview.html) — open it in a browser for the four states at full size.

## Requirements

- macOS
- Node.js 22.12 or newer (required by Electron 45)
- [pnpm](https://pnpm.io) (`brew install pnpm`)
- gortex installed (`brew install zzet/tap/gortex`) with at least one repo tracked

## Install

```bash
git clone --recurse-submodules https://github.com/udyan-upal/gortex-bar.git
cd gortex-bar
pnpm install
pnpm build:web
pnpm start
```

If you already cloned without `--recurse-submodules`, fetch the `web/` dashboard submodule first:

```bash
git submodule update --init --recursive
```

The first run downloads the Electron binary (~100 MB) into `node_modules`.

## Build a real app

To keep it around like a normal macOS app, build the bundle and copy it to `/Applications`:

```bash
pnpm install
pnpm build          # .app + .dmg + .zip in dist/ for your architecture
pnpm install:app    # copies dist/mac-*/gortex-bar.app to /Applications
```

| Command | Result |
| --- | --- |
| `pnpm build:web` | builds the `web/` submodule into static files in `build/web/` |
| `pnpm build` | builds `web/` + `dist/mac-arm64/gortex-bar.app`, a `.dmg` and a `.zip` |
| `pnpm build:universal` | one `.app` for both Apple silicon and Intel |
| `pnpm install:app` | quits a running copy, then `ditto`s the bundle into `/Applications` |
| `pnpm install:app -- --open` | same, then launches it |

Once in `/Applications`, **Start menu bar at login** works properly, and the app survives terminal sessions and reboots.

The build is **not code-signed** (there is no Developer ID here), so the first launch on another Mac shows Gatekeeper's "cannot be opened" dialog: right-click the app → **Open**, or run `xattr -dr com.apple.quarantine /Applications/gortex-bar.app`. Locally built bundles have no quarantine flag and launch normally.

`asar` is deliberately disabled in the `build` config: the tray image is read by `nativeImage` and the Inter font is loaded by Chromium, and both need real files on disk rather than an archive.

## Using it

Look at the menu bar, next to the clock — there is no dock icon and no normal window.

| Action | Result |
| --- | --- |
| Click the menu bar icon | Opens the popover **and forces a refresh** |
| Click it again (or click elsewhere) | Closes the popover |
| Right-click it | Menu: Show, Open Dashboard, Refresh now, Sync, Start/Stop daemon, Settings, Docs, Quit |
| `Dashboard` in the header | Starts the local web dashboard server on demand (and daemon HTTP API if needed), opens it in your browser, and stops automatically after 5 minutes idle |
| Click a repository row | Detail view: freshness, graph size, calls, savings, Reindex / Reveal / Untrack |
| `⟳` in the header | Manual refresh |
| `⤨` in the footer | Sync: reconcile checkouts → reload roster → refresh |
| Gear | Settings: refresh interval, cost model, login items |
| Power | Quit |

**Refresh behaviour.** Every open triggers a refresh, no matter how recent the last one was. If you click repeatedly while a refresh is still running, the extra request is queued and runs once the current one finishes, so the data you end up looking at is always from after your last click. Polling also runs every 5 s while the popover is open, and pauses when it is closed.

## What it shows

- **Tokens saved** for today, 7 days, or all time, with the percentage of source reads saved and dollars avoided at a selected model.
- **Per repository**: tokens saved, calls, files, nodes, edges, graph size, branch, and index freshness (green fresh / amber stale / grey not indexed).
- **Daemon health**: version, uptime, memory, MCP sessions.
- Cost is derived from gortex's own pricing table (`cost_avoided_usd / tokens_saved × 1e6`), so it stays correct when gortex updates its model list.
- Repos that are indexed but never used show `no calls yet` instead of a fake zero.

## Project structure

```
main.js                     bootstrap: window, tray, scheduler, IPC
src/main/
  window.js                 popover window, positioning, blur-to-hide, toggle
  tray.js                   icon and context menu
  dashboard.js              built-in HTTP server + /v1/* daemon proxy for web/
  ipc.js                    validated IPC surface
  preload.js                contextBridge → window.gortex
  scheduler.js              polling, single-flight refresh, trailing refresh
  state.js                  in-memory + on-disk snapshot cache
  settings.js               preferences, login item
  gortex/
    cli.js                  binary resolution, spawn, JSON parsing, errors
    queries.js              three JSON payloads → one snapshot
    actions.js              sync, daemon lifecycle, reindex, untrack
src/renderer/
  index.html                shell + CSP
  app.js                    view routing, events, toasts
  views/views.js            overview, repository detail, settings
  ui/format.js              token/byte/duration/currency formatters
  ui/icons.js               inline SVG icons
  styles/app.css            design tokens, dark + light
assets/
  trayTemplate.png          menu bar icon (18×18 + @2x)
  icon.icns                 app icon, built from assets/icon.png
  fonts/InterVariable.woff2 Inter, bundled (OFL — see fonts/OFL.txt)
scripts/
  build-web.mjs             static-exports web/ submodule into build/web/
  install-app.mjs           copies the built bundle into /Applications
web/                        git submodule → gortexhq/web (Next.js dashboard)
docs/                       README screenshots
```

No build step. The renderer uses plain classic scripts — nothing to compile, and `pnpm start` runs the source directly.

## How it works

**Data.** The main process shells out to three commands, in parallel, every refresh:

| Command | Used for | Typical |
| --- | --- | --- |
| `gortex daemon status --format json` | health, per-repo sizes | 50 ms |
| `gortex repos --json` | roster, freshness | 50 ms |
| `gortex savings --json` | the token ledger | 100 ms |

They are joined on repository path/prefix into one snapshot, cached to disk so the popover paints instantly, and pushed to the renderer. Binaries are resolved through `PATH` and then `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` — GUI apps do not inherit the shell `PATH`.

**Sync** runs `gortex repos reconcile` from inside a tracked checkout, then `gortex daemon reload`, then refreshes. It never tracks or untracks anything on its own.

**Daemon control** uses `gortex daemon start --detach`, `stop`, `restart`, then polls until `/status` answers. The login-item toggle calls `gortex daemon install-service` (launchd), not a self-written plist.

**Security.** Renderer is sandboxed with `contextIsolation`, no Node integration, and a strict CSP; fonts are local. The main process spawns without a shell, with argument arrays, and validates every action name and repository path before running anything.

## Settings

<img src="docs/settings.png" width="340" alt="gortex-bar settings">

- **Refresh interval** — 5 / 15 / 60 seconds (open-popover refresh is always immediate).
- **Cost model** — any model gortex prices; the list comes from the payload.
- **Dashboard idle stop** — 1 / 5 / 15 / 30 minutes, or Never (defaults to 5 minutes).
- **Start daemon at login** — `gortex daemon install-service`.
- **Start menu bar at login** — macOS login item for this app.
- **Warn when a repo is stale** — amber dot in the list.

## Development

```bash
GX_DEVTOOLS=1 pnpm start                          # open with devtools enabled
GX_SHOT=/tmp/shot.png pnpm start                  # open, screenshot the popover, quit
GX_SHOT_VIEW=repo GX_SHOT_REPO=/path pnpm start   # screenshot a specific view
GX_SHOT_OFFLINE=1 pnpm start                      # render the daemon-down state
GX_SHOT_THEME=light pnpm start                    # force the light appearance
GX_SHOT_DISPLAY=retina pnpm start                 # capture at 2× on the Retina display
GX_SHOT_DEMO=1 pnpm start                         # swap real repo names for examples
```

The `GX_SHOT*` variables are how the images in `docs/` were produced; they are inert without them.

## Troubleshooting

**"gortex is not installed"** — the binary wasn't on `PATH` or in the usual Homebrew locations. Install it with `brew install zzet/tap/gortex`, then reopen the popover.

**"Daemon is not running"** — the popover keeps showing the last cached numbers and offers **Start daemon**. If it doesn't come up, check `gortex daemon logs`.

**Nothing appears in the menu bar** — the menu bar may be full or the item may be behind the notch. Quit a menu bar extra, or Command-drag the icon to a visible spot.

**A repo says it is stale** — its HEAD moved past the indexed commit. Open it and hit **Reindex** (runs `gortex track <path> --wait`, which re-indexes in place).

**Numbers look low** — `savings` only counts gortex MCP tool calls. A repo you never queried from an agent will show `no calls yet`.

**The app seems to ignore `pnpm start`** — a previous instance is holding the single-instance lock. `pkill -f "gortex-bar/node_modules"` and start once.

## Contributing

Bug reports, fixes, and small features are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). Please open an issue before adding a new view or setting.

## License

[MIT](LICENSE) © 2026 Udyan Upal.

Bundled Inter is licensed under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).
