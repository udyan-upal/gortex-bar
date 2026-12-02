# PLAN — native Rust + GPUI port

Replacing Electron with a single native binary: [GPUI](https://gpui.rs) for the UI, [rust-anything](https://github.com/erkamyaman/rust-anything) to move the pure logic over with behavioral proof, and no web layer at all.

Status: planning. Nothing here is implemented yet. Branch `rust-port` carries this document only; `main` stays on Electron until parity is proven.

---

## 0. TL;DR

| Decision | Choice |
| --- | --- |
| UI | GPUI `0.2` (Zed's framework), one window, no HTML/CSS |
| Menu bar item | `objc2` + `NSStatusItem` — GPUI has **no tray API** (verified: zero `NSStatusItem` references in the Zed repo) |
| Logic migration | rust-anything `bridge → record → diff → gate`, then adopt the crate |
| What rust-anything cannot do | The GUI shell. `app front-door`/`wire`/`lift` target CLIs and HTTP servers; a menu bar app has no recordable CLI surface. The shell is a rewrite, and the plan treats it as one |
| Process model | Single process. No main/renderer split, no IPC, no preload |
| Data source | Still the `gortex` CLI — gortex itself is **not** ported |
| Packaging | `cargo-packager`, universal binary via `lipo`, `LSUIElement` bundle |
| Kill criteria | If GPUI cannot hide/show a borderless window and host an `NSStatusItem` cleanly (spikes S1–S3), stop and reassess before building views |

Why bother: the Electron app ships a 121 MB DMG and sits at 110–180 MB RSS to render four small views and parse three JSON files. The Rust equivalent should be a ~15–25 MB app at 40–70 MB RSS, with no Chromium and no Node.

---

## 1. What actually changes

```
now                                    after
main.js                                crates/app/src/main.rs
src/main/{window,tray,ipc,preload}.js  crates/app/src/{window,tray}.rs      (no IPC)
src/main/{state,scheduler}.js          crates/app/src/{state,scheduler}.rs
src/main/gortex/{cli,queries,actions}  crates/gortex-client/src/…
src/renderer/**                        crates/app/src/ui/**                  (GPUI elements)
assets/                                 assets/                             (font becomes TTF)
```

Nothing about the gortex integration changes: the app still spawns `gortex daemon status --format json`, `gortex repos --json`, and `gortex savings --json`, and still shells out for daemon lifecycle and sync. The Rust app is a *client*, not a reimplementation.

What disappears: Chromium, Node, `contextBridge`, the CSP, the preload boundary, `electron-builder`, 700 KB of CSS, and the `GX_SHOT*` screenshot machinery (replaced by GPUI's own test harness).

---

## 2. Research findings (verified against upstream)

### 2.1 GPUI

| Fact | Source | Consequence |
| --- | --- | --- |
| `gpui` is `0.2.2`, `publish = true`, Apache-2.0 | `crates/gpui/Cargo.toml` | Can depend on `gpui = "0.2"`; pin exact version and keep a git-rev fallback |
| Repo is split into `gpui`, `gpui_apple`, `gpui_macos`, `gpui_linux`, `gpui_wgpu`, `gpui_web` | repo tree | The API is in flux; every upgrade is a deliberate act, not `cargo update` |
| `App::set_activation_policy(ActivationPolicy)` exists | `crates/gpui/src/app.rs:2358` | `ActivationPolicy::Accessory` gives us "no dock icon" at the platform level |
| `WindowBackgroundAppearance::Blurred` exists, documented as *"Transparency, but the contents behind the window are blurred. Not always supported."* | `crates/gpui/src/platform.rs:3044` | Vibrancy is available but must be visually verified (spike S4) |
| `WindowOptions { window_bounds, titlebar, focus, show, kind, is_movable, app_owns_titlebar_drag, window_background, app_id, … }` | `crates/gpui/src/platform.rs:2746` | Borderless popover is expressible |
| `text_system().add_fonts(Vec<Cow<'static, [u8]>>)` | `crates/gpui/src/text_system.rs:304` | Bundle Inter ourselves — but as **TTF/OTF**; font-kit will not parse the woff2 we ship today |
| **No** `NSStatusItem`, no tray, no menu bar abstraction anywhere in the repo | code search | Tray is our code (spike S3) |
| No obvious public "hide window" API in `Window` | code search | Hiding likely means `orderOut:` on the raw `NSWindow` (spike S1) |

### 2.2 rust-anything

| Fact | Consequence |
| --- | --- |
| Ports **units** (functions, modules) and proves equivalence by replaying recorded behavior | Perfect for `format.js`, the snapshot join, price derivation |
| `gate` = recorded cases match + `fmt` + `clippy` + `cargo test` + no `unsafe`, no stubs, no pasted answers | Free quality bar for the migrated crate |
| `record --from-tests` can reuse our own test suite as cases | We write the fixture suite once |
| `app record/front-door/wire/replay/lift/drift` target **CLIs and servers** (exit code, stdout, stderr, HTTP) | Not applicable to a GUI. Do not pretend otherwise |
| Requires the original runtime available (`doctor`) and records by executing it | Our units are pure; run with `--sandbox` anyway |
| TS/JS support is "Verified" | Our target language |

That combination gives us a clean split: **rust-anything owns `crates/core`, humans own the shell.**

---

## 3. Target architecture

```
Cargo.toml                 [workspace] members = ["crates/*"]
crates/
  core/                    pure logic — ported via rust-anything, gated
    src/format.rs          compact/bytes/duration/rel/pct/usd/model_name
    src/snapshot.rs        payloads → Snapshot (join, pricing, ordering)
    src/price.rs           unitPrice / cost derivation
    tests/                 generated cases from record + hand fixtures
  gortex-client/           the CLI boundary
    src/commands.rs        argv builders (no shell)
    src/models.rs          serde structs for the three payloads
    src/runner.rs          spawn, timeout, stderr classification
    src/actions.rs         sync, daemon lifecycle, reindex, untrack
  app/                     binary: gortex-bar
    src/main.rs            Application, ActivationPolicy::Accessory
    src/tray.rs            objc2 NSStatusItem + template image + click channel
    src/window.rs          popover creation, positioning, show/hide, blur-hide
    src/state.rs           Entity<AppState> + cached snapshot file
    src/scheduler.rs       poll loop, force-on-open, trailing refresh
    src/settings.rs        serde_json at ~/Library/Application Support/gortex-bar
    src/login_item.rs      SMAppService (macOS 13+) / launchctl fallback
    src/theme.rs           design tokens as Rust constants
    src/ui/
      mod.rs               router (Overview | Repo | Settings)
      overview.rs          hero, segmented, repo rows, footer
      repo.rs              stats, actions
      settings.rs          rows, toggles, model picker
      widgets.rs           icon, bar, row, toggle, toast
assets/
  trayTemplate.png / @2x   unchanged (template images work the same)
  icon.icns                unchanged
  fonts/InterVariable.ttf  NEW — woff2 is unusable here
```

**Data flow** (no IPC):

```
background_executor
  └─ run gortex ×3 (parallel) → parse → join → Snapshot
       └─ cx.update(|cx| state.snapshot = snap; tray.set_title(); cx.notify())
            └─ Render impls re-render from AppState
```

**Threading.** gortex calls are blocking `std::process::Command`; spawn them on `cx.background_executor()` so the UI thread never blocks. Results come back as a message on an `async_channel`, consumed by a `cx.spawn` task — the same pattern Zed uses for LSP work.

**No caching layer between processes** is needed, but the on-disk snapshot stays: the popover must paint instantly and must still work with the daemon down.

---

## 4. Module-by-module migration

| Current | Rust | Method | Verification |
| --- | --- | --- | --- |
| `ui/format.js` (9 pure fns) | `core::format` | rust-anything | `diff` over generated cases; `gate` |
| `gortex/queries.js` join + ordering + pricing | `core::snapshot` | rust-anything | recorded with fixture payloads from `docs/fixtures/*.json` |
| `gortex/cli.js` binary resolution, spawn, parse | `gortex-client` | rewrite | golden tests: PATH resolution, non-JSON preamble, timeout, exit codes |
| `scheduler.js` single-flight + trailing | `app::scheduler` | rewrite | unit tests on a fake clock; same semantics: force on open |
| `state.js` cache | `app::state` | rewrite | test atomic write + corrupt file recovery |
| `window.js` positioning/clamping | `app::window` | rewrite + GPUI/objc2 | manual: both displays, notch, hidden icon |
| `tray.js` icon + menu | `app::tray` | rewrite + objc2 | manual: template rendering in light/dark |
| `actions.js` sync/daemon/repo | `gortex-client::actions` | rewrite | integration against the real daemon |
| `views/*` + `app.css` | `app::ui/*` + `theme.rs` | rewrite | visual diff against `docs/hero.png` |

### 4.1 The one prerequisite refactor

`src/renderer/ui/format.js` sets `window.GX` — rust-anything's napi bridge imports a module, it cannot load a browser global. Two options, pick the first:

1. **Shim module** `migration/units/format.mjs`: evaluate the existing file in a `vm` context with a fake `window`, then re-export the functions. Production code untouched, units importable, and the recording exercises the *real* implementation.
2. Extract to `src/shared/format.mjs` and have the renderer load it as a module. Cleaner long term, but `file://` + ESM forced us away from modules once already — the shim avoids reopening that.

Same sham for `queries.js` (needs `fetch`? no — it takes payloads; the shim exports `buildSnapshot(payloads, opts)` after a light refactor so the function is callable without spawning).

---

## 5. rust-anything workflow (concrete)

```bash
cargo install rust-anything
rust-anything setup
rust-anything doctor

cd gortex-bar
rust-anything analyze .                       # ranked units — expect format.js first
rust-anything bridge . src/renderer/ui/format  # creates rust/<crate> with stubs in src/port.rs
#   (exact unit selector: confirm with `rust-anything analyze --json`)

rust-anything record rust/<crate> --sandbox --inputs docs/fixtures/format-cases.jsonl
rust-anything diff   rust/<crate>
rust-anything gate   rust/<crate>              # fmt + clippy + tests + no stubs + no pasted answers
rust-anything bench  rust/<crate>              # optional: is Rust actually faster here?
```

Then repeat for `snapshot`, `price`.

**Adoption:** keep the generated crate as `crates/core` (move it, keep `tests/`), and add the `gortex-client` crate by hand. `enable`/`disable` are pointless for us — there is no Node caller to switch once the renderer is gone.

**Fixtures.** Build `docs/fixtures/` from real payloads (`daemon status`, `repos`, `savings` captured once, with project names replaced by examples — same sanitisation the README uses) plus edge cases already known to matter:

- repo in `per_repo` but not in the roster (orphaned ledger row)
- repo tracked but never called
- calls with zero savings
- week bucket with zero calls (price must fall back to all-time)
- ledger younger than 24h
- savings payload missing entirely (daemon down, ledger readable)

---

## 6. macOS integration

### 6.1 Menu bar item

```rust
// crates/app/src/tray.rs — shape, not final code
// objc2-app-kit: NSStatusBar.systemStatusBar().statusItemWithLength(VariableLength)
// set image from include_bytes!("../../assets/trayTemplate.png"), setTemplate(true)
// target/action → send TrayEvent::Toggle on an async_channel
```

The action fires on the main thread inside GPUI's run loop; it only sends on a channel. The window logic runs in a `cx.spawn` receiver, never inside the Objective-C callback.

Right-click opens an `NSMenu` built with objc2 (Show / Refresh / Sync / Start–Stop daemon / Settings / Docs / Quit) — same items as today.

### 6.2 Popover window

```rust
WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(bounds)),
    titlebar: None,
    kind: WindowKind::PopUp,          // verify: Normal vs PopUp changes key/activation behaviour
    is_movable: false,
    focus: true,
    show: false,
    window_background: WindowBackgroundAppearance::Blurred,
    ..Default::default()
}
```

- **Positioning.** Status item button frame (`button.window().frame()`) → compute `x = frame.midX - 170`, clamp to `NSScreen.visibleFrame`, `y = frame.minY - 480 - 4`. Same rules as `window.js`, including the notched/hidden-icon fallback.
- **Show/hide.** If GPUI lacks a hide API: `window.window_handle()` → raw `NSWindow` → `orderOut:` / `makeKeyAndOrderFront:`. Only this one place touches AppKit directly.
- **Blur-to-hide.** Observe `NSWindowDidResignKeyNotification` on the window (objc2). The `on_window_should_close` path is not what we want — the window must never close, only hide.
- **Activation.** `.accessory` policy + `NSApp.activate(ignoringOtherApps: true)` on show, or the popover will not take focus as a background agent.
- **Rounded corners + shadow.** `NSWindow` corner radius must be set on the content view's layer if GPUI does not expose it; the design's 12px radius is a hard requirement for the look.

### 6.3 Login item

- App: `SMAppService.mainApp.register()` via objc2 (macOS 13+); on 12 fall back to writing a LaunchAgent plist and `launchctl bootstrap`.
- Daemon: unchanged — `gortex daemon install-service` / `uninstall-service`.

### 6.4 Calling gortex

```rust
Command::new(bin)
    .args(["daemon", "status", "--format", "json"])
    .env("NO_COLOR", "1").env("TERM", "dumb")
    .stdout(Stdio::piped()).stderr(Stdio::piped())
    .spawn()
```

Same rules as today: absolute path resolution (`PATH`, then `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`), argv arrays only, hard timeout (kill the child), strip leading non-JSON lines, classify `missing-binary / daemon-down / timeout / parse / failed`.

---

## 7. Phases

### R0 — Spikes (2–3 days, timeboxed)

Six throwaway binaries under `spikes/`, each answering one question. **Do not start R1 until S1–S3 pass.**

| # | Spike | Pass condition |
| --- | --- | --- |
| S1 | Borderless window, create hidden, show, hide, show | Window appears without a titlebar, hides, reappears at a new position |
| S2 | Blur-to-hide | Clicking another app hides it; clicking the status item reopens it without a double-toggle |
| S3 | `NSStatusItem` + template image + click → toggle | Icon renders correctly in light and dark menu bars; every click lands |
| S4 | `WindowBackgroundAppearance::Blurred` + 12px corners | Looks like the current vibrancy popover on a wallpaper, not a grey box |
| S5 | `add_fonts(InterVariable.ttf)` + tabular numerals | Numbers align in columns exactly like `docs/hero.png` |
| S6 | Spawn `gortex savings --json`, parse, render a number | Works from a bundle launched by Finder (PATH trap) |

If S1/S2 fail hard: fallback is a thin `NSWindow` we own (objc2) hosting a GPUI view, not a different UI framework.

### R1 — Core port (2–3 days)
`format` + `snapshot` + `price` through rust-anything until `gate` is green; fixtures committed; crate adopted as `crates/core`.

**Done when:** `gate` passes on three crates, and a Rust test reproduces `1.01M / 78.8 % / $5.05` from the committed fixtures.

### R2 — gortex client (2 days)
Models, runner, error taxonomy, actions. No UI.

**Done when:** an integration test spawns the real CLI (skipped when absent) and produces a `Snapshot` identical to the JS version for the same payloads.

### R3 — Shell (4–6 days)
Tray, window, overview view, click-to-refresh, tray menu, quit.

**Done when:** the Rust app can replace the Electron app for a day: icon, popover, real numbers, refresh on open, right-click menu, quit.

### R4 — Feature parity (5–7 days)
Repo detail, settings, sync, daemon start/stop/restart, offline/cached state, stale indicators, login items, toasts, error states.

**Done when:** the checklist in §8 is fully ticked, side by side with `main`.

### R5 — Package & ship (2–3 days)
`cargo-packager` bundle, universal binary, icon, `LSUIElement`, README rewrite, GitHub Actions release, DMG.

**Done when:** `dist/gortex-bar.app` is a universal binary under 30 MB, installs to `/Applications`, survives a reboot with "start at login", and the DMG is attached to a release.

Total: roughly **3–4 weeks** of focused work, with R0 being the decision gate.

---

## 8. Parity checklist

- [ ] Template icon in the menu bar, correct in light and dark
- [ ] Click opens the popover **and forces a refresh**; repeated clicks queue one trailing refresh
- [ ] Popover positions under the icon, clamped to the display, works on a notched Mac
- [ ] Blur hides the popover; clicking the icon while open closes it exactly once
- [ ] Overview: hero (Today / 7d / All), repo rows sorted by savings, ranking bars, "no calls yet" rows
- [ ] Repo detail: freshness, sizes, calls, share, Reindex / Reveal / Untrack (two-step confirm)
- [ ] Settings: refresh interval, cost model, both login items, stale warning
- [ ] Sync: reconcile → reload → refresh, with the same toast messages
- [ ] Daemon: start (with readiness polling), stop, restart
- [ ] Offline: cached numbers stay visible, banner offers Start daemon
- [ ] Missing binary: actionable message, not a crash
- [ ] Quit from the menu, the popover, and ⌘Q
- [ ] Memory under 80 MB, idle CPU ~0, cold start under 400 ms

---

## 9. Risks

| # | Risk | Mitigation |
| --- | --- | --- |
| R1 | GPUI exposes no window hide/show/move | Spike S1; single `objc2` escape hatch in `window.rs` |
| R2 | `Blurred` is documented "not always supported" | Spike S4; fallback: `NSVisualEffectView` manually attached to the content view |
| R3 | Tray + GPUI event loop conflict | One channel, no AppKit work inside the callback |
| R4 | `WindowKind::PopUp` may steal activation or refuse key status | Spike S1; test `Normal` + `orderFrontRegardless` |
| R5 | API churn (gpui `0.2.x`, split crates) | Pin exact version; upgrade deliberately with the full checklist run |
| R6 | Font: woff2 unusable, tabular numerals unproven | Ship TTF; spike S5 against `docs/hero.png` |
| R7 | Accessibility & IME weaker than Chromium | Accepted for a tray app; document it |
| R8 | rust-anything cannot import `window.GX` modules | Shim module (§4.1) |
| R9 | Build times (GPUI pulls a large tree) | `sccache`, `lld`, CI cache; expect 3–5 min cold |
| R10 | Notarization needs a Developer ID | Ship unsigned (as now) or ad-hoc sign; document Gatekeeper |
| R11 | macOS 13 requirement for `SMAppService` | Support 12 with the LaunchAgent fallback, or raise the floor |
| R12 | Apache-2.0 dependency (GPUI) under an MIT project | Keep the MIT LICENSE, add `NOTICE` with the Apache-2.0 attribution |

---

## 10. Packaging

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
lipo -create -output target/gortex-bar target/*/release/gortex-bar
cargo packager            # or cargo-bundle; produces gortex-bar.app
```

`Info.plist` keys that matter: `LSUIElement=true`, `CFBundleIdentifier=dev.gortex.bar`, `CFBundleIconFile=icon.icns`, `NSHighResolutionCapable=true`, `LSMinimumSystemVersion` (12.0 or 13.0 per R11).

Scripts to keep the same DX as today:

```bash
pnpm start   →  cargo run -p gortex-bar
pnpm build   →  scripts/build-mac.sh      (universal + bundle)
pnpm install:app → scripts/install-app.sh (ditto into /Applications)
```

Keeping the `pnpm` entry points means muscle memory and the README survive the rewrite; the scripts just delegate to cargo.

---

## 11. Testing

- **Core** — rust-anything `gate` (recorded behavior) + hand fixtures for edge cases in §5.
- **gortex client** — golden argv tests, error classification, one integration test against a real daemon behind `#[ignore]`.
- **Scheduler** — deterministic tests on a fake clock: force-on-open, single flight, trailing refresh, backoff.
- **Settings/state** — atomic write, corrupt JSON, missing directory.
- **UI** — no GPUI test harness worth betting on; use scripted screenshots (`spikes/` style) compared by eye against `docs/hero.png`, plus the parity checklist driven manually each phase.
- **Distribution** — a smoke test that launches the bundle with `GX_SHOT`-equivalent env (a `--screenshot <path>` debug flag) so CI can prove the packaged app renders.

---

## 12. Open questions

1. **Do we still want the token number in the menu bar?** Currently no. Rust makes `NSStatusItem` text trivial, so this is a one-line reversal if wanted.
2. **`WindowKind::PopUp` vs `Normal`** — which keeps the app from stealing focus from the frontmost app while still accepting clicks? Spike S1 answers it.
3. **Does GPUI re-render on `cx.notify()` with zero CPU when nothing changes?** Must confirm idle CPU before promising "0 % idle".
4. **Do we port `sync`'s cwd resolution as-is** (run from a tracked checkout) or pass the repo path explicitly if gortex ever supports it?
5. **Universal or arm64-only?** Universal doubles the build, but "someone will build and move it to /Applications" implies distribution.

---

## 13. Sequencing note

`main` (Electron, MIT, shipping) stays working throughout. Work happens on `rust-port`; the port is merged only when §8 is fully green and the app has been dogfooded for a week. Electron remains tagged `v1.0.0` so a rollback is a checkout, not a revert.
