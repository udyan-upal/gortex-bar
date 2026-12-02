(function () {
  window.GX = window.GX || {};
  const f = GX.format;
  const ic = GX.icon;

  const esc = (s) =>
    String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#39;",
    })[c]);

  function head(state, left, right) {
    return `
      <header class="head">
        ${left}
        ${right || ""}
      </header>
      <div class="progress ${state.busy ? "on" : ""}"></div>`;
  }

  function brand(state) {
    const raw = state.snapshot && state.snapshot.daemon && state.snapshot.daemon.version;
    const version = raw ? String(raw).split("+")[0] : "";
    return `
      <span class="brand">${ic("mark")}gortex</span>
      <span class="ver">${version ? esc(version) : ""}</span>`;
  }

  function headActions(state) {
    const opening = Boolean(state.openingDashboard);
    const running = Boolean(state.dashboardRunning);
    const dashControl = running
      ? `
        <span class="dashgroup">
          <button class="dashbtn live ${opening ? "busy" : ""}" data-act="dashboard" ${opening ? "disabled" : ""} title="Open web dashboard in browser (server running)" aria-label="Open Dashboard">
            <span class="dot"></span><span>${opening ? "Opening…" : "Dashboard"}</span>${ic("external")}
          </button>
          <button class="dashstop" data-act="stop-dashboard" title="Stop dashboard server" aria-label="Stop Dashboard">
            ${ic("stop")}
          </button>
        </span>`
      : `
        <button class="dashbtn ${opening ? "busy" : ""}" data-act="dashboard" ${opening ? "disabled" : ""} title="Open web dashboard in browser" aria-label="Open Dashboard">
          <span>${opening ? "Opening…" : "Dashboard"}</span>${ic("external")}
        </button>`;

    return `
      <span class="head-acts">
        ${dashControl}
        <button class="iconbtn ${state.busy ? "spinning" : ""}" data-act="refresh" title="Refresh now" aria-label="Refresh now">
          ${ic("refresh")}
        </button>
      </span>`;
  }

  function bucketFor(savings, range) {
    if (!savings) return { saved: 0, returned: 0, calls: 0, pct: 0, cost: {} };
    if (range === "today") return savings.buckets.today;
    if (range === "all") return savings.buckets.all;
    return savings.buckets.week;
  }

  function rangeLabel(range) {
    return range === "today" ? "Today" : range === "all" ? "All time" : "7 days";
  }

  function repoRow(row) {
    const noCalls = !row.calls;
    const value = noCalls ? "—" : f.compact(row.saved);
    const dot = !row.indexed ? "off" : row.stale ? "warn" : "";
    const meta = [
      row.files ? `${f.num(row.files)} files` : null,
      row.nodes ? `${f.compact(row.nodes)} nodes` : null,
      noCalls ? "no calls yet" : `${f.num(row.calls)} ${row.calls === 1 ? "call" : "calls"}`,
    ]
      .filter(Boolean)
      .join(" · ");

    return `
      <div class="row ${noCalls ? "dim" : ""}" data-act="repo" data-path="${esc(row.path)}">
        <span class="dot ${dot}"></span>
        <div style="min-width:0">
          <div class="rname">${esc(row.name)}</div>
          <div class="rmeta">${esc(meta)}</div>
        </div>
        <div class="rval">
          <div class="rnum ${noCalls || !row.saved ? "zero" : ""}">${value}</div>
          <div class="rbar"><i style="width:${row.saved ? Math.max(2, Math.round(row.share * 100)) : 0}%"></i></div>
        </div>
      </div>`;
  }

  function offlineBanner(state) {
    if (state.snapshot && state.snapshot.daemon) return "";
    const missing = (state.snapshot?.errors || []).some((e) => e.kind === "missing-binary");
    if (missing) {
      return `
        <div class="banner">
          <span class="ico">${ic("warn")}</span>
          <div class="txt">
            <b>gortex is not installed</b><br>
            Install it, then reopen this popover.
            <div class="btnrow">
              <button class="btn" data-act="docs">Open install docs</button>
            </div>
          </div>
        </div>`;
    }
    return `
      <div class="banner">
        <span class="ico">${ic("warn")}</span>
        <div class="txt">
          <b>Daemon is not running</b><br>
          The graph isn’t being served. Savings history is still readable.
          <div class="btnrow">
            <button class="btn primary" data-act="daemon" data-action="start">Start daemon</button>
            <button class="btn" data-act="daemon-login">Install login item</button>
          </div>
        </div>
      </div>`;
  }

  function footStatus(state) {
    const snap = state.snapshot;
    const d = snap && snap.daemon;
    if (!d) {
      return `<span class="fstatus"><span class="dot off"></span><span class="ftext">offline <span class="sep">·</span> showing cache</span></span>`;
    }
    return `<span class="fstatus"><span class="dot"></span><span class="ftext">daemon up <span class="sep">·</span> ${f.duration(d.uptimeSec)} <span class="sep">·</span> ${f.bytes(d.memoryBytes)} <span class="sep">·</span> ${d.sessions} sess.</span></span>`;
  }

  function footActions(state) {
    return `
      <span class="acts">
        <button class="iconbtn" data-act="sync" title="Sync roster and refresh" aria-label="Sync">${ic("sync")}</button>
        <button class="iconbtn" data-act="settings" title="Settings" aria-label="Settings">${ic("gear")}</button>
        <button class="iconbtn" data-act="quit" title="Quit" aria-label="Quit">${ic("power")}</button>
      </span>`;
  }

  function overview(state) {
    const snap = state.snapshot || {};
    const range = state.range || "week";
    const bucket = bucketFor(snap.savings, range);
    const savings = snap.savings;
    const cost = savings && bucket.cost ? bucket.cost[snap.model] : 0;
    const repos = snap.repos || [];
    const staleCount = repos.filter((r) => r.stale).length;

    const heroValue = savings ? f.compact(bucket.saved) : "—";
    const sub = savings
      ? `<b>${f.pct(bucket.pct)}</b> of source reads · <b>${f.usd(cost)}</b> avoided <span class="dim">@ ${esc(f.modelName(snap.model))}</span>`
      : "waiting for gortex…";

    return `
      ${head(state, brand(state), headActions(state))}
      ${offlineBanner(state)}
      <div class="hero" ${snap.daemon ? "" : 'style="opacity:.62"'}>
        <div class="kicker">Tokens saved · ${rangeLabel(range)}</div>
        <div class="big">${heroValue}</div>
        <div class="sub">${sub}</div>
      </div>
      <div class="seg">
        ${["today", "week", "all"]
          .map(
            (r) =>
              `<button class="${r === range ? "on" : ""}" data-act="range" data-range="${r}">${r === "week" ? "7 days" : rangeLabel(r)}</button>`,
          )
          .join("")}
      </div>
      <div class="list">
        <div class="listhead">
          <span>By repository · all time</span>
          <span>${savings ? f.num(savings.calls) + " calls" : ""}</span>
        </div>
        ${
          repos.length
            ? repos.map(repoRow).join("")
            : `<div class="empty"><b>No repositories tracked</b>Run <code>gortex track &lt;path&gt;</code> in a terminal, then hit Sync.</div>`
        }
        ${
          staleCount
            ? `<div style="padding:6px 8px 2px;font-size:10px;color:var(--warn)">${staleCount} repo${staleCount > 1 ? "s" : ""} stale — open one and reindex.</div>`
            : ""
        }
      </div>
      <footer class="foot">
        ${footStatus(state)}
        ${footActions(state)}
      </footer>`;
  }

  function repo(state) {
    const snap = state.snapshot || {};
    const row = (snap.repos || []).find((r) => r.path === state.repoPath);
    if (!row) return overview(state);

    const stale = row.stale ? "stale" : row.indexed ? "fresh" : "not indexed";
    const confirm = state.confirmUntrack === row.path;
    const online = Boolean(snap.daemon);

    return `
      ${head(
        state,
        `<div class="backrow">
          <button class="iconbtn" data-act="back" title="Back" aria-label="Back">${ic("back")}</button>
          <span class="title">${esc(row.name)}</span>
          ${row.branch ? `<span class="chip">${esc(row.branch)}</span>` : ""}
        </div>`,
      )}
      <div class="dh">
        <div class="kicker">Tokens saved · all time</div>
        <div class="big">${row.saved ? f.compact(row.saved) : "0"}</div>
        <div class="sub">
          ${
            row.calls
              ? `<b>${f.pct(row.pctSaved)}</b> of source reads · <b>${f.usd(row.cost)}</b> avoided <span class="dim">@ ${esc(f.modelName(snap.model))}</span>`
              : "No gortex calls recorded for this repository yet."
          }
        </div>
      </div>
      <div class="stats">
        <div class="stat"><span class="k">Indexed</span><span class="v">${esc(row.lastIndexedAt ? f.rel(row.lastIndexedAt) : "—")} <small>· ${esc(stale)}</small></span></div>
        <div class="stat"><span class="k">Files</span><span class="v">${f.num(row.files)}</span></div>
        <div class="stat"><span class="k">Symbols / edges</span><span class="v">${f.num(row.nodes)} <small>/ ${f.num(row.edges)}</small></span></div>
        <div class="stat"><span class="k">Graph size</span><span class="v">${f.bytes(row.memoryBytes)}</span></div>
        <div class="stat"><span class="k">Calls</span><span class="v">${f.num(row.calls)} <small>of ${f.num(snap.savings ? snap.savings.calls : 0)}</small></span></div>
        <div class="stat"><span class="k">Share of savings</span><span class="v">${snap.savings && snap.savings.saved ? f.pct((row.saved / snap.savings.saved) * 100) : "—"} <small>of ${snap.savings ? f.compact(snap.savings.saved) : "0"}</small></span></div>
        <div class="stat"><span class="k">Workspace</span><span class="v">${esc(row.workspace)}</span></div>
      </div>
      <div class="actions">
        <button class="btn" data-act="reindex" ${online ? "" : "disabled"} title="${online ? "Re-index this repository" : "Daemon is down"}">Reindex</button>
        <button class="btn" data-act="reveal">Reveal</button>
        <button class="btn ${confirm ? "danger" : ""}" data-act="untrack" title="Remove from the gortex roster">
          ${confirm ? "Confirm untrack" : "Untrack"}
        </button>
      </div>
      <footer class="foot">
        ${footStatus(state)}
        ${footActions(state)}
      </footer>`;
  }

  function toggle(on) {
    return `<button class="switch ${on ? "on" : ""}" role="switch" aria-checked="${on ? "true" : "false"}"></button>`;
  }

  function settings(state) {
    const s = state.settings || {};
    const snap = state.snapshot || {};
    const price = (snap.savings && snap.savings.price) || {};
    const models = Object.keys(price).sort((a, b) => price[b] - price[a]);
    if (s.costModel && !models.includes(s.costModel)) models.unshift(s.costModel);

    return `
      ${head(
        state,
        `<div class="backrow">
          <button class="iconbtn" data-act="back" title="Back" aria-label="Back">${ic("back")}</button>
          <span class="title">Settings</span>
        </div>`,
      )}
      <div class="setlist">
        <div class="set">
          <div><div class="k">Refresh</div><div class="hint">Also refreshes on every open</div></div>
          <div class="ctl">
            <select class="select" data-act="interval">
              <option value="5000" ${s.refreshMs === 5000 ? "selected" : ""}>5 seconds</option>
              <option value="15000" ${s.refreshMs === 15000 ? "selected" : ""}>15 seconds</option>
              <option value="60000" ${s.refreshMs === 60000 ? "selected" : ""}>60 seconds</option>
            </select>
          </div>
        </div>
        <div class="set">
          <div><div class="k">Cost model</div><div class="hint">Prices saved tokens at its rate</div></div>
          <div class="ctl">
            <select class="select" data-act="model">
              ${models
                .map(
                  (m) =>
                    `<option value="${esc(m)}" ${m === s.costModel ? "selected" : ""}>${esc(f.modelName(m))} · ${esc(f.priceLabel(price[m]))}</option>`,
                )
                .join("")}
            </select>
          </div>
        </div>
        <div class="set">
          <div><div class="k">Dashboard idle stop</div><div class="hint">Auto-stop server when unused</div></div>
          <div class="ctl">
            <select class="select" data-act="dashboard-idle">
              <option value="60000" ${s.dashboardIdleMs === 60000 ? "selected" : ""}>1 minute</option>
              <option value="300000" ${(s.dashboardIdleMs ?? 300000) === 300000 ? "selected" : ""}>5 minutes</option>
              <option value="900000" ${s.dashboardIdleMs === 900000 ? "selected" : ""}>15 minutes</option>
              <option value="1800000" ${s.dashboardIdleMs === 1800000 ? "selected" : ""}>30 minutes</option>
              <option value="0" ${s.dashboardIdleMs === 0 ? "selected" : ""}>Never</option>
            </select>
          </div>
        </div>
        <div class="set">
          <div><div class="k">Start daemon at login</div><div class="hint">launchd · gortex daemon install-service</div></div>
          <div class="ctl" data-act="daemon-login">
            ${toggle(state.serviceInstalled)}
          </div>
        </div>
        <div class="set">
          <div><div class="k">Start menu bar at login</div><div class="hint">This app</div></div>
          <div class="ctl" data-act="launch-login">${toggle(Boolean(s.launchAtLogin))}</div>
        </div>
        <div class="set">
          <div><div class="k">Warn when a repo is stale</div><div class="hint">Amber dot in the list</div></div>
          <div class="ctl" data-act="warn-stale">${toggle(s.warnStale !== false)}</div>
        </div>
      </div>
      <div class="footnote">
        ${snap.daemon ? esc(snap.daemon.version) : "daemon offline"} · ${esc(state.binaryPath || "gortex")}
      </div>
      <footer class="foot">
        ${footStatus(state)}
        <span class="acts">
          <button class="btn" data-act="docs" style="height:20px">Docs</button>
        </span>
      </footer>`;
  }

  GX.views = { overview, repo, settings, esc };
})();
