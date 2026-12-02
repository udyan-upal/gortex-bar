# PLAN — gortex menu bar app

A plan to turn the current Hello World tray app into a real gortex control surface: live index status, token savings per repository, daemon lifecycle, and sync — without leaving the macOS menu bar.

Companion mockup: [`design/menubar-preview.html`](design/menubar-preview.html) — open it in a browser to see the four popover states at full size.

---

## 0. TL;DR — decisions

| Decision | Choice | Why |
| --- | --- | --- |
| Data transport (v1) | Spawn the `gortex` CLI with `--json` flags | Every payload exists today, measured at **50–100 ms** per call; no daemon restart or config change required |
| HTTP/SSE transport | Phase 3, optional | Requires `daemon.http_addr` + restart; not worth coupling v1 to it |
| Renderer | Vanilla ES modules, no framework, no build step | Project has zero tooling today; a tray app this size doesn't need React/Vite |
| Menu bar presence | Template icon **+ `tray.setTitle()`** showing tokens saved | Puts the number in the menu bar itself, which is the whole point |
| Font | **Inter Variable** (OFL), bundled locally | Professional, superb at small sizes and tabular numerals; bundles cleanly under the existing CSP |
| Per-repo "today" savings | Phase 2, from app-local snapshots | `savings --json` exposes `per_repo` only cumulatively — see §3.3 |
| Sync | One action: `repos reconcile` → `daemon reload` → refresh | Covers roster drift, checkout/family drift, and stale caches in one button |

---

## 1. Goal / non-goals

**Goal.** Glanceable, trustworthy answers to: *is the daemon healthy, how much has gortex saved me, which projects is it saving on, and is anything stale* — plus the ability to start/stop the daemon and sync without a terminal.

**Non-goals (v1).** Editing configs, managing workspaces, browsing the code graph, running benchmarks, cloud/multi-server management. Those are CLI jobs; the app links to them at most.

---

## 2. Current state

```
package.json       pnpm, electron ^45.5.0, single script: start
main.js            tray + frameless 240×120 vibrancy popover, blur-to-hide,
                   work-area clamping, 150 ms reopen guard, dock hidden
preload.js         contextBridge → electronAPI.quit()
renderer.js        binds the Quit button
index.html         240×120 popover, CSP default-src 'self', dark/light CSS vars
assets/            trayTemplate.png (18×18) + @2x
```

Useful as-is: tray creation, popover positioning, blur dismissal, CSP, `contextIsolation`. All of it is reusable; the window just needs to grow and gain views.

**Structural gap:** all logic lives in `main.js` with no separation between "gortex data" and "window chrome". That is the main thing this plan changes.

---

## 3. gortex capability research

Verified against the binary on this machine, **v0.64.11+c7abb9b** (docs site currently advertises v0.64.12 — treat the CLI as the contract, tolerate minor drift).

### 3.1 Commands the app will use

| Need | Command | Latency (measured) | Notes |
| --- | --- | --- | --- |
| Daemon health, repos, sizes | `gortex daemon status --format json` | **0.05 s** | PID, uptime, memory, sessions, per-repo files/nodes/edges/bytes, MCP sessions, views |
| Roster freshness | `gortex repos --json` | **0.05 s** | head vs indexed SHA, `stale`, `last_indexed`, `branch` |
| Token savings ledger | `gortex savings --json` | **0.10 s** | 3 buckets + `per_repo`, `per_tool`, `per_language`, `per_client`, `per_model`, per-model USD |
| Start / stop / restart | `gortex daemon start --detach` · `stop` · `restart` | — | `--detach` so the app never owns the child |
| Roster sync | `gortex daemon reload` | — | Re-reads config, picks up added/removed repos, no restart |
| Checkout/family sync | `gortex repos reconcile --format json` | — | What the janitor runs; safe, idempotent |
| Track / untrack | `gortex track <path> [--wait]` · `gortex untrack <path>` | — | `untrack` previews removals unless `--confirm` |
| Login item (daemon) | `gortex daemon install-service` / `service-status` | — | launchd unit; currently **not installed** here |
| Health grade (P2) | `gortex audit --format json` | ~1 s | A–F per repo, worst symbols |
| Diagnostics (P2) | `gortex doctor --json` | ~1 s | 20 agents, hook effectiveness, adoption, savings attribution |

Other surfaces checked and deliberately **not** in v1: `bench`, `eval`, `gain`, `wiki`, `docs`, `export`, `enrich`, `githook`, `cloud`, `proxy`, `daemon server`, `workspace`, `config exclude`, `instructions`, `telemetry`, `upgrade`. Worth a "More…" row in settings that opens `gortex help`, nothing more.

### 3.2 Payload shapes (abridged, real)

`daemon status --format json`:

```jsonc
{ "version": "v0.64.11+c7abb9b", "pid": 85891, "uptime_seconds": 4460,
  "sessions": 4, "memory_bytes": 137892376, "ready": true, "warmup_seconds": 21,
  "search_backend": { "name": "sqlite-fts5", "doc_count": 22567 },
  "tracked_repos": [ { "prefix": "scooby-Doo", "path": "...", "workspace": "scooby-Doo",
      "files": 2191, "nodes": 43006, "edges": 137283, "last_index_unix": 1796194303,
      "memory": { "total_bytes": 28626125 } } ],
  "workspaces": [ { "slug": "...", "repos": ["..."], "files": 10, "nodes": 63 } ] }
```

`savings --json`:

```jsonc
{ "tokens_saved": 1009117, "tokens_returned": 270850, "calls_counted": 160,
  "first_seen": "2026-11-29T11:03:08Z", "path": "~/.gortex/sidecar.sqlite",
  "buckets": [ { "label": "Today", "tokens_saved": 183666, "percent_saved": 79.0,
      "cost_avoided_usd": { "claude-opus-5": 0.91833, "...": 0 } }, /* 7d, all-time */ ],
  "per_repo": { "scooby-Doo": { "tokens_saved": 836168, "tokens_returned": 168785,
      "calls_counted": 111 } },
  "per_language": { "typescript": { "tokens_saved": 421674, "calls_counted": 117 } },
  "per_model": [ { "model": "claude-opus-5-5", "cost_avoided_usd": 3.90422 } ] }
```

### 3.3 The one real gap

`per_repo` is **cumulative only** — it is not broken into the Today / 7d / All-time buckets that the top half of the payload has. So "tokens saved by project today" cannot be read directly.

Two mitigations, in order:

1. **v1 (honest):** the repo list is labeled *By repository · all time* and driven by `per_repo`. The hero metric and the tool/language breakdowns follow the segmented control.
2. **P2 (local history):** the app snapshots `per_repo` + totals on a timer into its own store, then shows *today* per repo (delta vs. local midnight snapshot) and a 30-day sparkline. Cheap, no gortex changes, and it also powers "savings this week vs. last week".

A second, smaller gap: `per_repo` omits per-model cost. Recover it by deriving the unit price from the bucket:

```
unitPrice(model) = bucket.cost_avoided_usd[model] / bucket.tokens_saved * 1e6   // $/Mtok
costAvoided(repo, model) = repo.tokens_saved / 1e6 * unitPrice(model)
```

Verified exact: `claude-opus-5` → `$5.00/Mtok`, `claude-sonnet-5` → `$2.00`, `gpt-5.4` → `$2.50`, `deepseek-chat` → `$0.27`.

### 3.4 Facts measured on this machine (use as fixtures)

| | |
| --- | --- |
| Repos tracked | 5 · 2,427 files · 48,605 nodes · 154,229 edges |
| Ledger window | started 2026-11-29, 160 calls |
| Tokens saved / returned | 1,009,117 / 270,850 → **78.84 %** |
| Cost avoided (Opus 5) | $5.05 over 7 d |
| Per repo | scooby-Doo 836,168 · type-n-flow 172,949 · gortex-mac 0 · querydeck / upals-portfolio *never called* |
| Per client | claude-code 682,710 · opencode 326,407 |
| Daemon | 127 MB RSS, 4 sessions, 22.5k search docs, launchd unit not installed |

These numbers go straight into the mockup and into the tests.

---

## 4. Metrics & data model

```ts
type Snapshot = {
  fetchedAt: number;
  daemon: null | {
    version: string; pid: number; uptimeSec: number; sessions: number;
    memoryBytes: number; ready: boolean; warmupSec: number;
    repos: RepoIndex[];            // from tracked_repos
  };
  savings: null | {
    totals: { saved: number; returned: number; calls: number; pct: number;
              since: string; ledgerPath: string };
    buckets: { today: Bucket; week: Bucket; all: Bucket };
    perRepo: Record<string, { saved: number; returned: number; calls: number }>;
    perTool: { name: string; saved: number; calls: number }[];
    perLanguage: { lang: string; saved: number; calls: number }[];
    perClient: { name: string; saved: number; calls: number }[];
    price: Record<string, number>;  // $/Mtok, derived per §3.3
  };
  repos: RepoRow[];                // the joined view the UI renders
  errors: { source: string; message: string }[];   // partial-failure tolerance
};

type RepoRow = {
  name: string; path: string; workspace: string;
  files: number; nodes: number; edges: number; memoryBytes: number;
  lastIndexedAt: string | null; indexed: boolean; stale: boolean; branch: string;
  saved: number; returned: number; calls: number;
  pctSaved: number;                // saved / (saved + returned), per repo
  costAvoided: number;             // at the selected model
  share: number;                   // saved / max(saved) across repos, for the bar
};
```

**Join rules**

- Roster comes from `repos --json` (authoritative for freshness, includes unindexed repos); sizes come from `daemon status.tracked_repos` keyed by `path`, falling back to `prefix`.
- Savings come from `per_repo` keyed by **git repo prefix**, not path — match on `tracked_repos.prefix` → `repos.name`.
- A repo present in savings but absent from the roster is shown with a "orphaned ledger entry" note rather than silently dropped (see risk R3).
- `repo.saved === 0 && repo.calls > 0` renders "no savings" (a full-file read that saved nothing) — distinct from "no calls yet" (`repo.calls === 0`). Current data has both cases.
- Ledger younger than 24 h → replace "all time" with "since 29 Nov" everywhere.

**Edge cases to handle explicitly:** daemon down (savings still readable — ledger is on disk), gortex missing from PATH (see R6), stale index (amber dot + Reindex), empty roster, ledger reset (`first_seen` jumps forward), repo untracked while its ledger rows remain.

---

## 5. Architecture

### 5.1 Process model

```
main (Node)                          renderer (sandboxed)
├─ gortex/cli.ts   spawn + JSON      ├─ views/overview
├─ gortex/queries  the 3 commands    ├─ views/repo
├─ state.ts        snapshot+cache    ├─ views/settings
├─ scheduler.ts    poll/backoff      ├─ ui/ (dom helpers, chart bars, icons)
├─ tray.ts         icon + title      └─ receives snapshots, sends intents
├─ window.ts       popover sizing
├─ ipc.ts          contract
└─ preload.ts      contextBridge
```

The main process owns **all** I/O, caching, and scheduling. The renderer is a pure function of the last snapshot plus local view state — which means the popover opens instantly from cache and never blocks on a subprocess.

### 5.2 IPC contract

```ts
window.gortex = {
  getSnapshot(): Promise<Snapshot>;
  onSnapshot(cb: (s: Snapshot) => void): () => void;   // main pushes
  refresh(opts?: { deep?: boolean }): Promise<Result>; // re-fetch
  sync(): Promise<Result>;                             // §8
  daemon(action: 'start' | 'stop' | 'restart'): Promise<Result>;
  repo(action: 'reindex' | 'reveal' | 'untrack', path: string): Promise<Result>;
  settings: { get(): Promise<Settings>; set(patch: Partial<Settings>): Promise<Settings> };
  quit(): void;
};
```

All intents return `{ ok: boolean; message?: string; detail?: string }`. No raw stderr ever crosses into the hero area.

### 5.3 CLI runner

- Resolve the binary once at startup: `PATH` → `/opt/homebrew/bin/gortex` → `/usr/local/bin/gortex` → `~/.local/bin/gortex` → `doctor.environment.binary_path`. **A GUI-launched app does not inherit the shell PATH** — this is the most likely "works in terminal, broken in the app" failure and must be handled on day one.
- `spawn(bin, args, { shell: false, timeout: 8000, env: { ...process.env, NO_COLOR: '1', TERM: 'dumb' } })`, array args only — no string interpolation anywhere.
- Envelope: `{ ok, data, error }`; parse stdout as JSON, strip leading non-JSON lines defensively (`gortex audit` emits a `[audit] …` line before the JSON), treat exit 0 + unparsable as a schema error.
- Errors classified `missing-binary` / `daemon-down` / `timeout` / `parse` / `unknown`, each with its own UI affordance.

### 5.4 Scheduling

| Situation | Interval |
| --- | --- |
| Popover open, daemon up | 5 s |
| Popover open, daemon down | 8 s (cheap checks only) |
| Hidden, last 60 s | 30 s |
| Hidden > 60 s (idle) | paused; refresh on next open if snapshot > 30 s old |
| After sync / daemon action | immediate, then resume |
| Savings | 30 s (ledger writes are batched; faster is noise) |

Single-flight refresh with coalescing; exponential backoff 2→4→8→30 s after consecutive failures; cancel in-flight on hide.

### 5.5 Persistence

`app.getPath('userData')/state.json` — last good snapshot (for instant first paint + offline viewing) and `history: { date, totalSaved, perRepo }[]` (30 days) for §3.3 mitigation 2. Written atomically (tmp + rename), capped at 64 KB.

### 5.6 Security

Keep the current posture and extend it minimally: `contextIsolation: true`, `nodeIntegration: false`, CSP unchanged (`default-src 'self'`; add `font-src 'self'` when Inter lands), no remote content, no `shell.openExternal` on untrusted input (docs/links are constants), action enums validated in `ipc.ts`, repo paths validated against the tracked set before being passed to `track`/`untrack`/`reveal`.

---

## 6. UX specification

Window: **340 × 480** (detail 340 × 480, settings 340 × 480 — fixed so the popover doesn't jump). Radius 12, `vibrancy: 'popover'`, 1 px hairline border, no arrow.

### 6.1 Menu bar

Template icon (a 3-node graph mark, 18×18) plus `tray.setTitle()`:

| Setting | Renders |
| --- | --- |
| `7d` (default) | `1.01M` |
| `today` | `184k` |
| `status` | no text; icon dims when daemon is down |
| `off` | icon only |

Compact formatter: `<1k → "312"`, `<1M → "184k"`, `≥1M → "1.01M"`; never wider than 6 glyphs. **Stale warning** (P1): a small amber dot overlay when any repo is stale, so you notice without opening.

### 6.2 Popover — overview

```
┌──────────────────────────────────────────┐
│ ◈ gortex            v0.64.11      ⟳     │   header 32
│                                          │
│ TOKENS SAVED · 7 DAYS                    │
│ 1.01M                                    │   hero 30/600 tabular
│ 78.8% of source reads · $5.05 avoided    │   11/muted
│ ┌────────┬─────────┬──────────┐          │
│ │ Today  │ 7 days  │ All time │          │   segmented, 24 tall
│ └────────┴─────────┴──────────┘          │
│                                          │
│ BY REPOSITORY · ALL TIME           160 ↵ │   10.5 caps, muted
│ ● scooby-Doo        43.0k nodes    836k  │
│   ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁               │   3px bar, accent
│ ● type-n-flow        3.6k nodes    173k  │
│ ● querydeck            1.4k nodes     —  │   muted, "no calls yet"
│ ● upals-portfolio        525 nodes     —  │
│ ○ gortex-mac              63 nodes     —  │
│                                          │
│ ─────────────────────────────────────    │
│ ● daemon up · 1h 14m · 128 MB · 4 sess.  │   footer 30
│                        sync  gear  power │
└──────────────────────────────────────────┘
```

- Rows sort by tokens saved desc, then by name; zero rows stay visible (they are real projects) but at 55 % opacity.
- Bar width is relative to the top repo, not to 100 % — it reads as a ranking, not a percentage.
- Click a row → repo view (horizontal slide, 160 ms). Hover fills row at 4 %.
- `⟳` spins while a refresh is in flight; a 1 px progress line under the header when a *sync* is running.

### 6.3 Popover — repo view

Back chevron + name + freshness dot. Savings hero (`836k tokens · 83.2% · $4.18`), 2×2 stat grid (files / nodes / edges / last indexed), top-3 languages with hairline bars, and actions: **Reindex**, **Reveal in Finder**, **Untrack…** (danger, needs confirm). Untrack or track results in a toast, not a dialog.

### 6.4 Popover — daemon offline

Amber banner: "Daemon is not running" + **Start daemon** (primary) and "Install login item" (secondary). Below, the cached snapshot renders at 50 % with a footer note `cached · 12:04`. Start progress: button becomes a 3-stop indeterminate bar, then the state flips to up when `daemon status` succeeds (poll 500 ms, 30 s cap).

### 6.5 Settings

Rows, 36 px each: **Menu bar title** (Off / Status / Today / 7 days) · **Refresh** (5 s / 15 s / 60 s) · **Cost model** (dropdown, default Claude Opus 5, options derived from `cost_avoided_usd` keys) · **Start daemon at login** · **Start menu bar at login** · **Warn when a repo is stale** · advanced: **HTTP API transport** (disabled note until P3). Footer: `Docs` link + version.

### 6.6 Design tokens

```css
--bg: rgba(28,28,30,.82);  --bg-light: rgba(250,250,252,.88);   /* + backdrop blur 30 */
--text-1: rgba(255,255,255,.92);  --text-2: rgba(255,255,255,.60);
--text-3: rgba(255,255,255,.38);
--hair: rgba(255,255,255,.09);
--accent: #32D74B;        /* savings, fresh */
--warn:   #FF9F0A;        /* stale, daemon down */
--danger: #FF453A;        /* untrack, errors */
--radius: 12px; --row: 44px; --pad: 14px;
```

Typography: **Inter Variable**, `font-feature-settings: "cv05","cv11","tnum"`, weights 400/500/600; sizes 10.5 (caps, +0.06em) / 11 (secondary) / 12.5 (rows) / 30 (hero). All numerals `font-variant-numeric: tabular-nums`. Fallback `-apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif`. Bundled at `assets/fonts/InterVariable.woff2` (OFL, add license file) so the CSP needs no remote origin.

Motion: 120–160 ms `ease-out` for view changes, nothing else; `prefers-reduced-motion` disables the slide and the spinner (replaced by static "syncing…").

Accessibility: every actionable element is a real `<button>`; visible 2 px focus ring; labels on icon buttons (`aria-label`); contrast ≥ 4.5:1 for text, ≥ 3:1 for the bars.

---

## 7. Phases & acceptance criteria

### P0 — Data spine + overview (foundation)
1. `src/main/gortex/cli.js` — binary resolution, spawn, timeout, JSON envelope, error taxonomy.
2. `src/main/gortex/queries.js` — the three payloads → `Snapshot` (§4 join rules).
3. `src/main/state.js` + `scheduler.js` — cache, single-flight, backoff, visibility-aware polling.
4. Split `main.js` into `window.js` / `tray.js` / `ipc.js` / `preload.js`; popover grows to 340×480.
5. Renderer overview view with hero, segmented control, repo list; Inter bundled; tray title.

**Done when:** with the daemon up, the popover shows real numbers matching `gortex savings` within one refresh; with the daemon stopped, it still renders the cached snapshot and says so; cold open paints in < 80 ms; `pnpm start` on a fresh clone works.

### P1 — Control + sync
1. Daemon start/stop/restart with optimistic UI and failure rollback.
2. Sync action (§8) with progress line and result toast.
3. Repo view + Reindex / Reveal / Untrack (confirm).
4. Offline + missing-binary states; login-item toggles (daemon via `install-service`, app via `setLoginItemSettings`).
5. Stale badge in the tray and the list; settings view.

**Done when:** every §8 step can be triggered and verified from the popover; killing the daemon turns the app amber within 5 s and one click brings it back; no action can leave the app in a spinner (hard 30 s cap, then a retryable error).

### P2 — Insight
1. Local history → "today per repo", 30-day sparkline, this-week vs. last-week delta.
2. Cost model picker (recomputed client-side, no extra CLI calls).
3. Per-tool / per-language / per-client breakdowns in the repo and overview views.
4. `gortex audit` health grade per repo, cached 24 h; `gortex doctor` adoption strip (optional panel).
5. Reindex-stale-in-one-click; notifications (optional) when a repo goes stale or the daemon dies.

**Done when:** per-repo today matches a manual delta of two `savings --json` runs; breakdowns sum to the totals within rounding; audit data never delays first paint.

### P3 — Optional
HTTP/SSE transport (`daemon.http_addr`, `/v1/events`) so updates are pushes instead of polls; multi-server/cloud roster view; `bench tokens` card. Only if P2 leaves you wanting.

---

## 8. Sync — exact semantics

One button, four steps, each idempotent and individually logged:

```
1. reconcile   gortex repos reconcile --format json     (checkouts/families vs. git + fs)
2. reload      gortex daemon reload                     (roster from ~/.gortex/config.yaml)
3. refresh     daemon status + repos + savings          (parallel, 8 s timeout each)
4. settle      wait ≤ 3 s for counts to change, then re-read status once
```

- Disabled (with tooltip) when the daemon is down — steps 1–2 require it; the button instead reads **Start daemon**.
- Auto-sync triggers: popover open if last sync > 10 min; daemon transition down→up; `~/.gortex/config.yaml` mtime change (fs.watch, debounced 1 s).
- Result toast: `Synced · 5 repos · 3 fresh · 0 stale` or `Synced · warning: 1 repo stale (scooby-Doo)`.
- Never auto-run `track`/`untrack` during sync — roster changes stay explicit user actions.

---

## 9. Performance budgets

| Budget | Target |
| --- | --- |
| Cold popover paint (cached) | < 80 ms |
| Full refresh (3 CLI calls, parallel) | < 350 ms (measured 200 ms) |
| Idle CPU | < 0.3 % (poll paused when hidden) |
| Memory, app total | < 90 MB (Electron floor is ~55) |
| Tray title update | only when the rendered string changes |
| Any action → visible feedback | < 100 ms |

---

## 10. Risks & open questions

| # | Risk | Mitigation / experiment |
| --- | --- | --- |
| R1 | `per_repo` has no time dimension | §3.3 — label all-time in v1, local deltas in P2 |
| R2 | CLI `--json` shapes are not a stability contract | Defensive parse, unknown keys preserved, "unsupported gortex version" banner outside `>=0.60 <0.70`, tests pin real fixtures from §3.4 |
| R3 | Exit code / stderr when the daemon is down is unverified here (didn't want to stop your daemon) | **Experiment:** `mv ~/.gortex/cache/daemon.sock{,.bak}` then `gortex daemon status --format json; echo $?` on a scratch machine; encode both exit-code and empty-stdout paths |
| R4 | Reindex semantics for an already-tracked repo (does `gortex track` force a re-index?) | **Experiment:** pick a repo whose HEAD moved, run `gortex track <path> --wait`, compare `last_indexed`. If it no-ops, fall back to `daemon reload` + watcher, or expose "Open terminal: `gortex track`" |
| R5 | GUI apps don't inherit shell PATH → `gortex` not found | §5.3 resolution chain; show "gortex not found — set path" with a file picker |
| R6 | Tray title steals menu bar space / collides with notch | Clamp to 6 glyphs, default 7d, `off` available |
| R7 | Pricing table changes between gortex releases | Derive from payload (§3.3), never hardcode |
| R8 | Multiple workspaces / worktree families complicate "a repo" | Key rows on `tracked_repos.prefix`, surface `workspace` in the repo view; `repos families` only if it gets confusing |
| R9 | Cost model names in `savings` (`claude-opus-5-5` in `per_model` vs. `claude-opus-5` in pricing) differ | Treat pricing keys as canonical; map legacy aliases only if a mismatch appears |

---

## 11. Implementation plan (files)

```
main.js                  → thin bootstrap (~30 lines): app lifecycle, wiring
src/main/
  window.js              popover creation, sizing, blur, positioning      (~130)
  tray.js                icon, title metric, stale dot, context menu      (~110)
  ipc.js                 channel registry + validation                    (~120)
  preload.js             contextBridge surface                           (~40)
  settings.js            defaults, load/save, login items                 (~90)
  state.js               snapshot cache, history ring, atomic write       (~140)
  scheduler.js           poll, backoff, visibility, single-flight         (~120)
  gortex/
    cli.js               binary resolution, spawn, timeout, envelope      (~160)
    queries.js           three payloads → Snapshot join                   (~220)
    actions.js           sync, daemon lifecycle, repo actions             (~180)
src/renderer/
  index.html             shell + CSP + font face                         (~80)
  app.js                 router, snapshot subscription, view mount        (~150)
  views/overview.js      hero, segmented, repo list                      (~180)
  views/repo.js          detail + actions                                (~150)
  views/settings.js      rows, toggles, model picker                     (~160)
  ui/format.js           tokens/bytes/duration/percent formatters         (~60)
  ui/dom.js              h(), bind, focus trap                           (~90)
  ui/icons.js            inline SVG set                                 (~70)
  styles/tokens.css      type scale, colors, light/dark                  (~120)
  styles/app.css         layout, rows, bars, states                      (~320)
assets/fonts/            InterVariable.woff2 + OFL.txt
assets/trayTemplate*.png replace with the graph mark (18/36 px)
test/                    node --test: formatters, join rules, fixtures    (~200)
design/menubar-preview.html   the mockup (already in this repo)
```

No new runtime dependencies. Dev-only: `node:test` + `node:assert` (built in) — no test runner to install. If screenshot tests are wanted later, add `playwright-core` as a dev dependency in a separate step.

---

## 12. Verification

**Manual script (P1 acceptance):**

1. `pnpm start` with the daemon up → numbers match `gortex savings` (1.01M / 78.8 % / $5.05).
2. `gortex daemon stop` → app goes amber within 5 s, cached rows remain visible and labeled.
3. Click **Start daemon** → spinner ≤ 30 s → green, counts repopulate.
4. `gortex untrack upals-portfolio` in a terminal, then **Sync** → row disappears, toast reports 4 repos.
5. `git commit` in a tracked repo, then **Sync** → freshness dot flips to stale until reindexed; **Reindex** clears it.
6. Quit the app with the tray open → no orphan `gortex` child processes (`pgrep -f gortex | wc -l` unchanged).

**Automated:** unit tests over the three captured fixtures asserting totals, percent, per-repo join, zero/absent repo handling, price derivation, and formatters (`1,009,117 → "1.01M"`, `137,283 → "137k"`). A `pnpm test` script is added in P0.

---

## 13. Design reference

`design/menubar-preview.html` — static page, no build step, showing:

1. **Overview (dark)** — the main state with the real numbers from this machine.
2. **Repo detail (dark)** — scooby-Doo, the biggest saver.
3. **Daemon offline (light)** — cached snapshot + start affordance.
4. **Settings (light)** — menu bar metric, cost model, login items.

Each scene includes a macOS menu bar strip so the tray title (`1.01M`) can be judged in context. Use it to settle: hero size, whether the segmented control earns its 24 px, and whether the repo bars should be relative (as drawn) or absolute.

**Open design questions for you:** (a) default tray metric — `7d` or `today`? (b) keep the all-time caveat on the repo list in v1, or wait for P2 and ship the list with no per-repo numbers until deltas exist? (c) one accent color (green) only, or tint stale rows amber in the list as well as the dot?
