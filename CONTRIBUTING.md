# Contributing to gortex-bar

Thanks for taking the time to contribute. This is a small, dependency-free Electron app — the whole point is that it stays easy to read and easy to run.

## Ways to help

- **Bugs** — open an issue with your macOS version, `gortex version`, what you expected, what happened, and a screenshot of the popover if it is visual.
- **Ideas** — open an issue first for anything that adds a new surface (a new view, a new CLI command, a new setting). Small fixes and typo PRs can go straight to a pull request.
- **Code** — bug fixes, robustness around gortex's JSON output, and accessibility improvements are always welcome.

Please keep changes inside the app's remit: if a feature is really a gortex feature (new metrics, new ledger breakdowns), it belongs upstream in [gortex](https://github.com/zzet/gortex), not here.

## Development setup

```bash
git clone https://github.com/udyan-upal/gortex-bar.git
cd gortex-bar
pnpm install
pnpm start
```

Requirements: macOS, Node.js 22.12+, pnpm, and a working `gortex` install with at least one tracked repo (`gortex daemon start`, `gortex track <path>`).

Useful flags while iterating:

```bash
GX_DEVTOOLS=1 pnpm start                          # renderer devtools available
GX_SHOT=/tmp/shot.png pnpm start                  # screenshot the popover, then quit
GX_SHOT_VIEW=repo GX_SHOT_REPO=/path pnpm start   # screenshot the repo detail view
GX_SHOT_VIEW=settings pnpm start                  # screenshot settings
GX_SHOT_OFFLINE=1 pnpm start                      # render the daemon-down state
```

## Project shape

There is **no build step** and there are **no runtime dependencies**. Keep it that way unless there is a very good reason.

- `main.js` — bootstrap only. Wiring lives in `src/main/`.
- `src/main/` — CommonJS modules. All I/O (spawning `gortex`, reading/writing JSON, polling) happens here.
- `src/main/gortex/` — everything that knows about the gortex CLI: `cli.js` (binary resolution, spawn, parse), `queries.js` (payloads → snapshot), `actions.js` (mutations).
- `src/renderer/` — sandboxed, no Node. Classic scripts on a `window.GX` namespace (no bundler, no ES modules over `file://`).
- `src/renderer/views/` — pure functions of state → HTML strings. No framework.

Data flow: main process polls → builds one `Snapshot` → pushes it to the renderer → the renderer re-renders from it. The renderer never fetches anything itself.

## Conventions

- **No shell.** Spawn with argument arrays and `shell: false`. Never interpolate a path or user input into a command string.
- **Validate at the IPC boundary.** Every action and repository path is checked in `src/main/ipc.js` before it reaches `actions.js`.
- **Keep `contextIsolation` on** and the CSP strict. Fonts and assets stay local.
- **Never block the UI.** Anything slow goes in the main process with a timeout, and the popover paints from the cached snapshot first.
- **Defensive parsing.** gortex's `--json` shapes are not a stability contract: tolerate unknown keys, strip leading non-JSON log lines, and degrade to the cached view rather than throwing.
- **Style.** 2-space indent, single quotes in main-process modules, double quotes in renderer scripts (matching what is there), semicolons, no TypeScript. Match the surrounding file instead of reformatting it.
- **Commits.** Imperative, sentence case, no prefix scrum: `Add daemon restart to the tray menu`, `Fix stale flag for unindexed repos`.

## Pull requests

Before opening one:

1. `pnpm start` works from a clean install, and the popover renders with the daemon both up and down (use `GX_SHOT_OFFLINE=1` for the latter).
2. `node --check` passes on every file you touched.
3. You have not added a dependency, a build step, or a remote asset.
4. The change is described in the PR body with a screenshot or a short clip when the UI moved.

Maintainers will review for correctness, the security posture above, and whether the change keeps the app small.

## License

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
