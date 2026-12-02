(function () {
  const viewEl = document.getElementById("view");
  const toastEl = document.getElementById("toast");

  const state = {
    snapshot: null,
    settings: {},
    view: "overview",
    repoPath: null,
    range: "week",
    busy: false,
    pending: false,
    openingDashboard: false,
    dashboardRunning: false,
    confirmUntrack: null,
    serviceInstalled: false,
    binaryPath: "",
  };

  let toastTimer = null;
  let deferredRender = false;

  function isInteractingWithSelect() {
    const active = document.activeElement;
    return Boolean(active && active.tagName === "SELECT" && viewEl.contains(active));
  }

  function render(opts) {
    const force = Boolean(opts && opts.force);
    if (!force && isInteractingWithSelect()) {
      deferredRender = true;
      return;
    }
    deferredRender = false;
    const views = window.GX.views;
    const html =
      state.view === "repo"
        ? views.repo(state)
        : state.view === "settings"
          ? views.settings(state)
          : views.overview(state);
    viewEl.innerHTML = html;
  }

  function toast(message, detail, isError) {
    if (!message) return;
    toastEl.textContent = "";
    const line = document.createElement("div");
    line.textContent = message;
    toastEl.appendChild(line);
    if (detail) {
      const d = document.createElement("div");
      d.className = "detail";
      d.textContent = detail;
      toastEl.appendChild(d);
    }
    toastEl.classList.toggle("err", Boolean(isError));
    toastEl.classList.add("on");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove("on"), 4200);
  }

  function applySnapshot(snapshot) {
    if (!snapshot) return;
    state.snapshot = snapshot;
    if (snapshot.settings) state.settings = { ...state.settings, ...snapshot.settings };
    if (snapshot.model) state.settings.costModel = snapshot.model;
    if (state.view === "repo") {
      const stillThere = (snapshot.repos || []).some((r) => r.path === state.repoPath);
      if (!stillThere) {
        state.view = "overview";
        state.repoPath = null;
      }
    }
    render();
  }

  async function runAction(fn, options) {
    if (state.pending) return null;
    state.pending = true;
    const opts = options || {};
    try {
      const result = await fn();
      if (result && result.snapshot) applySnapshot(result.snapshot);
      if (result && result.message) toast(result.message, result.detail || "", !result.ok);
      else if (opts.successMessage) toast(opts.successMessage);
      return result;
    } catch (err) {
      toast("Something went wrong.", String(err && err.message), true);
      return null;
    } finally {
      state.pending = false;
      state.confirmUntrack = null;
    }
  }

  async function refreshNow() {
    state.busy = true;
    render();
    try {
      const result = await window.gortex.refresh();
      if (result && result.snapshot) applySnapshot(result.snapshot);
    } finally {
      state.busy = false;
      render();
    }
  }

  async function openDashboard() {
    if (state.openingDashboard) return;
    state.openingDashboard = true;
    render();
    try {
      const result = await window.gortex.openDashboard();
      if (result && result.url) state.dashboardRunning = true;
      if (result && result.snapshot) applySnapshot(result.snapshot);
      if (result && result.message) {
        toast(result.message, result.detail || "", !result.ok);
      }
    } catch (err) {
      toast("Could not open dashboard.", String(err && err.message), true);
    } finally {
      state.openingDashboard = false;
      render();
    }
  }

  async function stopDashboard() {
    try {
      const result = await window.gortex.stopDashboard();
      state.dashboardRunning = Boolean(result && result.running);
      render();
      if (result && result.message) {
        toast(result.message, result.detail || "", !result.ok);
      }
    } catch (err) {
      toast("Could not stop dashboard.", String(err && err.message), true);
    }
  }

  async function openSettings() {
    state.view = "settings";
    render({ force: true });
    try {
      state.serviceInstalled = await window.gortex.serviceStatus();
      render();
    } catch {
      /* keep the last known value */
    }
  }

  async function setSettings(patch) {
    const next = await window.gortex.setSettings(patch);
    state.settings = { ...state.settings, ...next };
    render({ force: true });
  }

  const handlers = {
    refresh: () => refreshNow(),
    range: (data) => {
      state.range = data.range;
      render();
    },
    repo: (data) => {
      state.view = "repo";
      state.repoPath = data.path;
      state.confirmUntrack = null;
      render();
    },
    back: () => {
      state.view = "overview";
      state.repoPath = null;
      state.confirmUntrack = null;
      render();
    },
    settings: () => openSettings(),
    dashboard: () => openDashboard(),
    "stop-dashboard": () => stopDashboard(),
    quit: () => window.gortex.quit(),
    docs: () => window.gortex.openDocs(),
    sync: () => runAction(() => window.gortex.sync()),
    daemon: (data) =>
      runAction(() => window.gortex.daemon(data.action), {
        successMessage: data.action === "start" ? "Starting daemon…" : undefined,
      }),
    reveal: () => window.gortex.reveal(state.repoPath),
    reindex: () => runAction(() => window.gortex.repo("reindex", state.repoPath)),
    untrack: async () => {
      if (state.confirmUntrack !== state.repoPath) {
        state.confirmUntrack = state.repoPath;
        render();
        toast("Click again to untrack this repository.");
        return;
      }
      const target = state.repoPath;
      state.view = "overview";
      state.repoPath = null;
      await runAction(() => window.gortex.repo("untrack", target));
    },
    "launch-login": () => setSettings({ launchAtLogin: !state.settings.launchAtLogin }),
    "warn-stale": () => setSettings({ warnStale: !(state.settings.warnStale !== false) }),
    "daemon-login": async () => {
      const target = !state.serviceInstalled;
      const result = await window.gortex.setDaemonLoginItem(target);
      if (result && result.settings) state.settings = { ...state.settings, ...result.settings };
      toast(result.message, result.detail || "", !result.ok);
      try {
        state.serviceInstalled = await window.gortex.serviceStatus();
      } catch {
        state.serviceInstalled = target;
      }
      render();
    },
  };

  document.addEventListener("click", (event) => {
    const el = event.target.closest("[data-act]");
    if (!el) return;
    const handler = handlers[el.dataset.act];
    if (!handler) return;
    event.preventDefault();
    handler(el.dataset, el);
  });

  document.addEventListener("change", (event) => {
    const el = event.target.closest("[data-act]");
    if (!el) return;
    if (el.dataset.act === "interval") setSettings({ refreshMs: Number(el.value) });
    if (el.dataset.act === "model") setSettings({ costModel: el.value });
    if (el.dataset.act === "dashboard-idle") setSettings({ dashboardIdleMs: Number(el.value) });
  });

  document.addEventListener("focusout", (event) => {
    if (deferredRender && event.target && event.target.tagName === "SELECT") {
      setTimeout(() => {
        if (deferredRender && !isInteractingWithSelect()) render({ force: true });
      }, 0);
    }
  });

  window.gortex.onEvent((event) => {
    if (!event || !event.type) return;
    if (event.type === "snapshot") {
      applySnapshot(event.snapshot);
      return;
    }
    if (event.type === "busy") {
      state.busy = Boolean(event.busy);
      render();
      return;
    }
    if (event.type === "toast") {
      toast(event.message, event.detail || "", !event.ok);
      return;
    }
    if (event.type === "dashboard") {
      state.dashboardRunning = Boolean(event.running);
      render();
      return;
    }
    if (event.type === "navigate") {
      if (event.view === "settings") openSettings();
      if (event.view === "repo" && event.path) {
        state.view = "repo";
        state.repoPath = event.path;
        render();
      }
      return;
    }
  });

  (async function boot() {
    try {
      const data = await window.gortex.bootstrap();
      state.snapshot = data.snapshot;
      state.settings = data.settings || {};
      state.dashboardRunning = Boolean(data.dashboardRunning);
      if (data.snapshot && data.snapshot.settings) {
        state.settings = { ...state.settings, ...data.snapshot.settings };
      }
      if (data.snapshot && data.snapshot.model) state.settings.costModel = data.snapshot.model;
      state.busy = false;
      render();
      window.gortex.binaryPath().then((p) => {
        state.binaryPath = p || "gortex";
        if (state.view === "settings") render();
      });
      window.gortex.serviceStatus().then((installed) => {
        state.serviceInstalled = installed;
        if (state.view === "settings") render();
      });
    } catch (err) {
      viewEl.innerHTML = `<div class="empty"><b>Could not start</b>${String(err && err.message)}</div>`;
    }
  })();
})();
