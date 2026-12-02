# gortex-bar

> A macOS menu bar app for [gortex](https://gortex.dev/docs): live index status, token savings per repository, and daemon control without a terminal.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Version](https://img.shields.io/badge/version-0.1.0-informational.svg)
![Platform: macOS](https://img.shields.io/badge/platform-macOS-lightgrey.svg)
![Rust](https://img.shields.io/badge/rust-gpui-dea584.svg)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

![gortex-bar: token savings overview and repository detail](docs/hero.png)

gortex-bar puts the gortex mark in the menu bar, with no text and no dock icon. Click it to open a popover that **refreshes immediately every time it opens**.

## Table of contents

- [Features](#features)
- [Requirements](#requirements)
- [Installation](#installation)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Project structure](#project-structure)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Features

- **Token savings** for today, the last 7 days, or all time, with the percentage of source reads saved and the dollars avoided for a model you pick.
- **Per-repository detail**: tokens saved, calls, files, nodes, edges, graph size, branch, and index freshness (green fresh, amber stale, grey not indexed).
- **Daemon health**: version, uptime, memory, and MCP sessions.
- **Daemon control**: start, stop, restart, sync, reindex, and untrack from the popover or the tray menu.
- **Web dashboard**: serves the gortex web dashboard locally on demand and stops it again after an idle period.
- **Accurate costs**: derived from gortex's own pricing table (`cost_avoided_usd / tokens_saved × 1e6`), so they stay correct when gortex updates its model list.
- **Honest empty states**: repositories that are indexed but never queried show `no calls yet` instead of a fake zero.

A design reference showing all four popover states at full size is in [`design/menubar-preview.html`](design/menubar-preview.html). Open it in a browser.

## Requirements

- macOS 12 or newer
- [Rust](https://rustup.rs) toolchain (edition 2024)
- Node.js 20+ (only required to build the optional `web/` dashboard submodule)
- [gortex](https://gortex.dev/docs) (`brew install zzet/tap/gortex`) with at least one tracked repository

## Installation

### Run from source

```bash
git clone --recurse-submodules https://github.com/udyan-upal/gortex-bar.git
cd gortex-bar
node scripts/build-web.mjs   # optional: builds the bundled web dashboard
cargo run --release
```

If you cloned without `--recurse-submodules`, fetch the `web/` dashboard submodule before building the dashboard:

```bash
git submodule update --init --recursive
```

### Build and install the app

To keep gortex-bar around like any other macOS app, build the `.app` bundle and copy it to `/Applications`:

```bash
./scripts/bundle-app.sh             # builds web/ + release binary into dist/gortex-bar.app
./scripts/install-app.sh --open     # copies dist/gortex-bar.app to /Applications and launches it
```

| Command | Result |
| --- | --- |
| `cargo run` | Runs the native Rust + GPUI app from source |
| `cargo test` | Runs unit and local server tests |
| `node scripts/build-web.mjs` | Builds the `web/` submodule into static files in `build/web/` |
| `./scripts/bundle-app.sh` | Builds `web/` (if needed) + release binary into `dist/gortex-bar.app` |
| `./scripts/install-app.sh` | Quits a running copy, then copies the bundle into `/Applications` with `ditto` |
| `./scripts/install-app.sh --open` | Same as above, then launches the app |

Once the app is in `/Applications`, **Start menu bar at login** works and the app survives terminal sessions and reboots.

> [!NOTE]
> The build is **not code-signed**. On another Mac, the first launch shows Gatekeeper's "cannot be opened" dialog. Right-click the app and choose **Open**, or run:
>
> ```bash
> xattr -dr com.apple.quarantine /Applications/gortex-bar.app
> ```
>
> Bundles built locally have no quarantine flag and launch normally.

## Usage

Look in the menu bar next to the clock. gortex-bar has no dock icon and no normal window.

| Action | Result |
| --- | --- |
| Click the menu bar icon | Opens the popover **and forces a refresh** |
| Click it again, or click elsewhere | Closes the popover |
| Right-click the icon | Menu: Show, Open Dashboard, Refresh now, Sync, Start/Stop daemon, Settings, Docs, Quit |
| **Dashboard** in the header | Starts the local web dashboard (and the daemon HTTP API if needed) and opens it in your browser |
| Click a repository row | Detail view: freshness, graph size, calls, savings, Reindex, Reveal, Untrack |
| `⟳` in the header | Manual refresh |
| `⤨` in the footer | Sync: reconcile checkouts, reload the roster, refresh |
| Gear | Settings |
| Power | Quit |

**Refresh behaviour.** Every open triggers a refresh, however recent the last one was. If you click again while a refresh is still running, one extra refresh is queued and runs when the current one finishes, so the data on screen is always from after your last click. While the popover is open it also polls every 5 seconds. Polling pauses when the popover is closed.

## Configuration

All settings live in the popover's Settings view (gear icon).

<img src="docs/settings.png" width="340" alt="gortex-bar settings view">

| Setting | Options | Notes |
| --- | --- | --- |
| Refresh interval | 5, 15 or 60 seconds | Opening the popover always refreshes immediately |
| Cost model | Any model gortex prices | The list comes from the gortex payload |
| Dashboard idle stop | 1, 5, 15 or 30 minutes, or Never | Default is 5 minutes |
| Start daemon at login | On / Off | Runs `gortex daemon install-service` (launchd) |
| Start menu bar at login | On / Off | macOS login item for this app |
| Warn when a repo is stale | On / Off | Shows an amber dot in the list |

## How it works

**Data.** On every refresh the main process runs three commands in parallel:

| Command | Used for | Typical time |
| --- | --- | --- |
| `gortex daemon status --format json` | Health, per-repository sizes | 50 ms |
| `gortex repos --json` | Roster, freshness | 50 ms |
| `gortex savings --json` | Token ledger | 100 ms |

The results are joined on repository path or prefix into one snapshot. The snapshot is cached to disk so the popover paints instantly, then pushed to the renderer. The `gortex` binary is found through `PATH`, then `/opt/homebrew/bin`, `/usr/local/bin` and `~/.local/bin`, because GUI apps do not inherit the shell's `PATH`.

**Sync** runs `gortex repos reconcile` from inside a tracked checkout, then `gortex daemon reload`, then refreshes. It never tracks or untracks anything on its own.

**Daemon control** uses `gortex daemon start --detach`, `stop` and `restart`, then polls until `/status` answers. The login-item toggle calls `gortex daemon install-service` instead of writing its own plist.

**Web dashboard.** `src/dashboard.rs` serves the static export in `build/web/` from a local Hyper HTTP server and reverse-proxies `/v1/*` requests (including SSE `/v1/events`) to the daemon's HTTP API, so the dashboard stays same-origin.

**Security.** Commands are spawned directly via `tokio::process::Command` with argument slices and no shell. Every action and repository path is validated against the tracked roster before execution, static file serving rejects path traversal outside `build/web/`, and all icons and assets are compiled into the binary.

## Project structure

```
Cargo.toml                  Rust crate manifest (GPUI, tray-icon, tokio, hyper)
src/
  main.rs                   bootstrap: single-instance lock, tray, popover window, event loop
  lib.rs                    module exports
  platform.rs               macOS Accessory policy, tray-anchored bounds, Finder reveal, lockfile
  tray.rs                   native NSStatusItem icon, tooltip, and context menu
  dashboard.rs              local Hyper HTTP server + /v1/* daemon proxy for build/web/
  scheduler.rs              polling, single-flight refresh, trailing refresh, backoff
  state.rs                  in-memory + on-disk atomic snapshot cache
  settings.rs               preferences persistence + macOS LaunchAgent login item
  format.rs                 token/byte/duration/currency formatters
  gortex/
    cli.rs                  binary resolution, spawn, JSON extraction, error classification
    models.rs               strongly-typed Snapshot and action result models
    queries.rs              three parallel CLI JSON payloads → one Snapshot
    actions.rs              sync, daemon lifecycle, reindex, untrack, launchd service
  ui/
    assets.rs               embedded SVG AssetSource
    theme.rs                dark + light macOS design tokens
    app_model.rs            shared GPUI state entity and async action dispatcher
    popover.rs              root GPUI PopoverView, blur-to-hide, keyboard shortcuts
    components.rs           header, progress strip, offline banner, footer, switches, toasts
    overview.rs             savings hero, range segmented control, repository list
    repo_detail.rs          repository metrics table and Reindex/Reveal/Untrack actions
    settings_view.rs        dropdown selectors and login-item toggles
assets/
  icons/*.svg               embedded monochrome SVG icons
  trayTemplate.png          menu bar icon (18×18 + @2x)
  icon.icns                 app icon, built from assets/icon.png
  fonts/InterVariable.woff2 Inter font reference (OFL — see fonts/OFL.txt)
scripts/
  build-web.mjs             static-exports the web/ submodule into build/web/
  bundle-app.sh             builds release binary + dist/gortex-bar.app bundle
  install-app.sh            copies the built bundle into /Applications
web/                        git submodule → gortexhq/web (Next.js dashboard)
design/                     static design reference
docs/                       README screenshots
```

## Development

```bash
cargo test                                          # run unit and local server tests
cargo run                                           # run from source (debug)
GX_SHOT_VIEW=settings cargo run                     # open immediately on the settings view
GX_SHOT_VIEW=repo GX_SHOT_REPO=/path cargo run      # open immediately on a repo detail view
GX_SHOT_OFFLINE=1 cargo run                         # preview the daemon-down state
GX_SHOT_THEME=light cargo run                       # force the light appearance
```

The `GX_SHOT*` variables produced the images in `docs/`. Without them they have no effect.

See [CONTRIBUTING.md](CONTRIBUTING.md) for conventions and the pull request checklist.

## Troubleshooting

| Symptom | Cause and fix |
| --- | --- |
| **"gortex is not installed"** | The binary is not on `PATH` or in the usual Homebrew locations. Install it with `brew install zzet/tap/gortex`, then reopen the popover. |
| **"Daemon is not running"** | The popover keeps showing the last cached numbers and offers **Start daemon**. If the daemon does not come up, check `gortex daemon logs`. |
| **Nothing appears in the menu bar** | The menu bar may be full, or the item may be hidden behind the notch. Quit another menu bar item, or Command-drag the icon to a visible spot. |
| **A repository is marked stale** | Its HEAD moved past the indexed commit. Open it and click **Reindex**, which runs `gortex track <path> --wait` and re-indexes in place. |
| **Numbers look low** | `savings` only counts gortex MCP tool calls. A repository you never queried from an agent shows `no calls yet`. |
| **`cargo run` exits immediately** | A previous instance holds the single-instance lock. Run `pkill -f gortex-bar` and start again. |
| **`node scripts/build-web.mjs` says `web/` is missing** | The submodule was not cloned. Run `git submodule update --init --recursive`. |

## Contributing

Bug reports, fixes and small features are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, and open an issue before adding a new view or setting. Pull requests use the [pull request template](.github/PULL_REQUEST_TEMPLATE.md).

## License

gortex-bar is released under the [MIT License](LICENSE) © 2026 Udyan Upal.

## Acknowledgements

**Built with [Gortex](https://github.com/zzet/gortex) by Andrey Kumanyaev.** gortex-bar is an unofficial companion app. It does not include the gortex engine; it runs the `gortex` CLI you install separately, which is covered by its own license.

### Bundled components

These ship inside the built app, and their license terms apply to those parts:

| Component | Used for | License |
| --- | --- | --- |
| [gortexhq/web](https://github.com/gortexhq/web) | Web dashboard, git submodule in `web/`, built into `build/web/` | Gortex License, source-available, based on PolyForm Small Business 1.0.0 ([`web/LICENSE.md`](https://github.com/gortexhq/web/blob/main/LICENSE.md)) © 2024–2026 Andrey Kumanyaev |
| [Inter](https://rsms.me/inter/) | UI font, `assets/fonts/InterVariable.woff2` | SIL Open Font License 1.1 ([`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)) |

> [!IMPORTANT]
> The Gortex License that covers the web dashboard is **not** MIT. Use is free for individuals, open-source projects, small businesses, nonprofits, and educational and public-sector organizations. Larger organizations, competing products, and resale or bundling in a paid product need a commercial license from the Gortex author. Read [`web/LICENSE.md`](https://github.com/gortexhq/web/blob/main/LICENSE.md) before you redistribute a built app.

### Rust dependencies

The app is built on [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the UI framework from the [Zed](https://zed.dev) editor, together with these crates:

| Crate | Used for | License |
| --- | --- | --- |
| [gpui](https://github.com/zed-industries/zed) | UI framework | Apache-2.0 © Zed Industries |
| [tray-icon](https://github.com/tauri-apps/tray-icon) | Menu bar icon and menu | MIT OR Apache-2.0 |
| [objc2](https://github.com/madsmtm/objc2), objc2-foundation, objc2-app-kit | macOS AppKit bindings | MIT (objc2-app-kit: Zlib OR Apache-2.0 OR MIT) |
| [tokio](https://github.com/tokio-rs/tokio), [bytes](https://github.com/tokio-rs/bytes) | Async runtime, process spawning | MIT |
| [hyper](https://github.com/hyperium/hyper), [hyper-util](https://github.com/hyperium/hyper-util), [http-body-util](https://github.com/hyperium/http-body) | Dashboard server and daemon proxy | MIT |
| [serde](https://github.com/serde-rs/serde), [serde_json](https://github.com/serde-rs/json) | Parsing gortex JSON output | MIT OR Apache-2.0 |
| [anyhow](https://github.com/dtolnay/anyhow), [async-channel](https://github.com/smol-rs/async-channel), [chrono](https://github.com/chronotope/chrono), [dirs](https://github.com/dirs-dev/dirs-rs), [image](https://github.com/image-rs/image), [libc](https://github.com/rust-lang/libc), [percent-encoding](https://github.com/servo/rust-url) | Errors, channels, time, paths, icons, system calls, URLs | MIT OR Apache-2.0 |

### Web dashboard dependencies

The static dashboard export includes code from these open-source projects:

| Project | License |
| --- | --- |
| [Next.js](https://nextjs.org), [React](https://react.dev) | MIT |
| [three.js](https://threejs.org), [react-three-fiber](https://github.com/pmndrs/react-three-fiber), [drei](https://github.com/pmndrs/drei) | MIT |
| [graphology](https://github.com/graphology/graphology), [graphology-layout-forceatlas2](https://github.com/graphology/graphology) | MIT |
| [Mermaid](https://github.com/mermaid-js/mermaid), [Recharts](https://github.com/recharts/recharts), [Shiki](https://github.com/shikijs/shiki) | MIT |
| [Base UI](https://base-ui.com), [shadcn/ui](https://github.com/shadcn-ui/ui), [zustand](https://github.com/pmndrs/zustand) | MIT |
| [clsx](https://github.com/lukeed/clsx), [tailwind-merge](https://github.com/dcastil/tailwind-merge), [tw-animate-css](https://github.com/Wombosvideo/tw-animate-css) | MIT |
| [class-variance-authority](https://github.com/joe-bell/cva) | Apache-2.0 |
| [Lucide](https://lucide.dev) | ISC |

Each project's full license text is in its repository. Transitive Rust dependencies are listed in `Cargo.lock`.
