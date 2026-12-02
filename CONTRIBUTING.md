# Contributing to gortex-bar

Thanks for taking the time to contribute. This is a native macOS menu bar app written in Rust with GPUI — the goal is to keep it fast, self-contained, and easy to maintain.

## Ways to help

- **Bugs** — open an issue with your macOS version, `gortex version`, what you expected, what happened, and a screenshot of the popover if it is visual.
- **Ideas** — open an issue first for anything that adds a new surface (a new view, a new CLI command, a new setting). Small fixes and typo PRs can go straight to a pull request.
- **Code** — bug fixes, robustness around gortex's JSON output, and accessibility improvements are always welcome.

Please keep changes inside the app's remit: if a feature is really a gortex feature (new metrics, new ledger breakdowns), it belongs upstream in [gortex](https://github.com/zzet/gortex), not here.

## Development setup

```bash
git clone --recurse-submodules https://github.com/udyan-upal/gortex-bar.git
cd gortex-bar
node scripts/build-web.mjs   # only needed for the web dashboard
cargo run
```

If you cloned without `--recurse-submodules`, run `git submodule update --init --recursive` before `node scripts/build-web.mjs`.

Requirements: macOS 12+, Rust (edition 2024), Node.js 20+ (only for building `web/`), and a working `gortex` install with at least one tracked repo (`gortex daemon start`, `gortex track <path>`).

Useful flags while iterating:

```bash
cargo test                                        # run unit & local HTTP server tests
GX_SHOT_VIEW=repo GX_SHOT_REPO=/path cargo run    # open directly on the repo detail view
GX_SHOT_VIEW=settings cargo run                   # open directly on settings
GX_SHOT_OFFLINE=1 cargo run                       # render the daemon-down state
GX_SHOT_THEME=light cargo run                     # force the light appearance
```

## Project shape

The desktop app compiles into a single Rust + GPUI binary. The optional web dashboard lives in the `web/` git submodule ([gortexhq/web](https://github.com/gortexhq/web)) and is static-exported into `build/web/` by `node scripts/build-web.mjs`. Changes to the dashboard itself belong upstream in that repository.

- `src/main.rs` — bootstrap, single-instance lock, tray setup, popover window lifecycle, and Tokio↔GPUI channel bridges.
- `src/gortex/` — everything that knows about the gortex CLI: `cli.rs` (binary resolution, spawn, JSON extraction), `models.rs` (typed Snapshot/action structs), `queries.rs` (parallel payloads → snapshot), `actions.rs` (mutations).
- `src/dashboard.rs` — local Hyper HTTP server for `build/web/` plus a streaming `/v1/*` proxy to the daemon's HTTP API.
- `src/scheduler.rs` — polling, single-flight refresh, trailing refresh queuing, and exponential backoff.
- `src/platform.rs` & `src/tray.rs` — macOS Accessory activation policy, tray-anchored bounds calculation, native `NSStatusItem` & context menu.
- `src/ui/` — GPUI views (`overview.rs`, `repo_detail.rs`, `settings_view.rs`), shared `AppModel`, dark/light `Theme`, and embedded SVG `AssetSource`.

Data flow: Tokio scheduler polls → builds one `Snapshot` → broadcasts to the GPUI `AppModel` → views re-render reactively and the tray tooltip updates.

## Conventions

- **No shell.** Spawn commands with `tokio::process::Command` and argument slices. Never interpolate a path or user input into a shell string.
- **Validate inputs.** Validate repository paths against the tracked snapshot roster and reject path traversal in `dashboard.rs`.
- **Keep assets embedded.** Icons live under `assets/icons/*.svg` and compile directly into the binary via `AssetSource`.
- **Never block the UI thread.** All CLI subprocesses and network calls run on the Tokio runtime; the popover paints from the cached snapshot immediately.
- **Defensive parsing.** gortex's `--json` shapes are not a stability contract: tolerate unknown keys, strip leading non-JSON log lines, and degrade to the cached view rather than panicking.
- **Commits.** Imperative, sentence case, no prefix scrum: `Add daemon restart to the tray menu`, `Fix stale flag for unindexed repos`.

## Packaging

`./scripts/bundle-app.sh` builds the release binary and writes `dist/gortex-bar.app` (including `Contents/Resources/build/web` if built). Keep `assets/icon.icns` in sync with `assets/icon.png` (1024×1024).

Unsigned builds are expected. See the README for the Gatekeeper note.

## Pull requests

Opening a pull request pre-fills the [pull request template](.github/PULL_REQUEST_TEMPLATE.md). Fill in every section and tick the checklist. Before opening one:

1. `cargo test` passes with zero warnings.
2. `cargo run` works cleanly and the popover renders with the daemon both up and down (use `GX_SHOT_OFFLINE=1` for the latter).
3. `./scripts/bundle-app.sh` succeeds if you changed `Cargo.toml`, `assets/`, `scripts/`, or macOS platform code.
4. The `web/` submodule remains unmodified.
5. The change is described in the PR body with a screenshot or a short clip when the UI moved.

Maintainers will review for correctness, the security posture above, and whether the change keeps the app small.

## License

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
