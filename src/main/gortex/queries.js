'use strict';

/**
 * Turns three gortex JSON payloads into the single Snapshot the UI renders.
 *
 * Sources:
 *   gortex daemon status --format json   → health + per-repo graph sizes
 *   gortex repos --json                  → roster + freshness
 *   gortex savings --json                → the token-savings ledger
 */

const cli = require('./cli');

const DEFAULT_MODEL = 'claude-opus-5';
const LEDGER_KEYS = ['today', 'week', 'all'];

function num(value) {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}

function priceTable(bucket) {
  const table = {};
  const costs = bucket && bucket.cost_avoided_usd;
  if (!costs) return table;
  for (const [model, usd] of Object.entries(costs)) {
    if (!num(usd) || !num(bucket.tokens_saved)) continue;
    table[model] = (num(usd) / num(bucket.tokens_saved)) * 1e6;
  }
  return table;
}

/** Legacy-mirror names appear in per_model (claude-opus-5-5) but not in pricing. */
function priceFor(price, model) {
  if (price[model] != null) return price[model];
  const base = model.replace(/(-5)+$/, '');
  if (price[base] != null) return price[base];
  return 0;
}

function toBucket(raw) {
  if (!raw) return { saved: 0, returned: 0, calls: 0, pct: 0, cost: {} };
  const saved = num(raw.tokens_saved);
  const returned = num(raw.tokens_returned);
  const total = saved + returned;
  return {
    label: raw.label,
    saved,
    returned,
    calls: num(raw.calls_counted),
    pct: total > 0 ? (saved / total) * 100 : 0,
    cost: raw.cost_avoided_usd || {},
    perTool: (raw.per_tool || [])
      .map((t) => ({ name: t.tool, saved: num(t.tokens_saved), calls: num(t.calls_counted) }))
      .sort((a, b) => b.saved - a.saved),
  };
}

function cleanStderr(lines) {
  return lines.filter(Boolean);
}

async function fetchSnapshot({ model = DEFAULT_MODEL } = {}) {
  const [statusRes, reposRes, savingsRes] = await Promise.all([
    cli.run(['daemon', 'status', '--format', 'json'], { timeout: 6000 }),
    cli.run(['repos', '--json'], { timeout: 8000 }),
    cli.run(['savings', '--json'], { timeout: 8000 }),
  ]);

  const errors = [];
  const failed = (source, res) => {
    if (!res.ok) errors.push({ source, kind: res.error?.kind || 'failed', message: res.error?.message || '' });
  };
  failed('daemon', statusRes);
  failed('repos', reposRes);
  failed('savings', savingsRes);

  const status = statusRes.ok ? statusRes.data : null;
  const repos = reposRes.ok && Array.isArray(reposRes.data) ? reposRes.data : [];
  const savings = savingsRes.ok ? savingsRes.data : null;

  const indexByPath = new Map();
  const indexByPrefix = new Map();
  for (const repo of status?.tracked_repos || []) {
    indexByPath.set(repo.path, repo);
    indexByPrefix.set(repo.prefix, repo);
  }

  const perRepo = savings?.per_repo || {};
  const bucketsRaw = savings?.buckets || [];
  const buckets = {
    today: toBucket(bucketsRaw.find((b) => /today/i.test(b.label || '')) || bucketsRaw[0]),
    week: toBucket(bucketsRaw.find((b) => /7|week/i.test(b.label || '')) || bucketsRaw[1]),
    all: toBucket(bucketsRaw[bucketsRaw.length - 1]),
  };

  const price = priceTable(savings?.buckets?.[1]?.tokens_saved ? savings.buckets[1] : savings?.buckets?.at(-1));

  const repoRows = [];
  const rosterPaths = new Set();

  for (const entry of repos) {
    rosterPaths.add(entry.path);
    const indexed = indexByPath.get(entry.path) || indexByPrefix.get(entry.name) || null;
    const ledger = perRepo[entry.name] || perRepo[indexed?.prefix] || null;
    const saved = num(ledger?.tokens_saved);
    const returned = num(ledger?.tokens_returned);
    const total = saved + returned;
    repoRows.push({
      name: entry.name,
      path: entry.path,
      branch: entry.branch || '',
      workspace: indexed?.workspace || entry.name,
      files: num(indexed?.files),
      nodes: num(indexed?.nodes),
      edges: num(indexed?.edges),
      memoryBytes: num(indexed?.memory?.total_bytes),
      lastIndexedAt: entry.last_indexed || null,
      indexed: entry.indexed !== false,
      stale: Boolean(entry.stale),
      saved,
      returned,
      calls: num(ledger?.calls_counted),
      pctSaved: total > 0 ? (saved / total) * 100 : 0,
      cost: (saved / 1e6) * priceFor(price, model),
      hasLedger: Boolean(ledger),
    });
  }

  // A repo the daemon reports but the roster does not (config drift) still deserves a row.
  for (const tracked of status?.tracked_repos || []) {
    if (rosterPaths.has(tracked.path)) continue;
    const ledger = perRepo[tracked.prefix] || null;
    const saved = num(ledger?.tokens_saved);
    const returned = num(ledger?.tokens_returned);
    const total = saved + returned;
    repoRows.push({
      name: tracked.prefix,
      path: tracked.path,
      branch: '',
      workspace: tracked.workspace || tracked.prefix,
      files: num(tracked.files),
      nodes: num(tracked.nodes),
      edges: num(tracked.edges),
      memoryBytes: num(tracked.memory?.total_bytes),
      lastIndexedAt: null,
      indexed: true,
      stale: false,
      saved,
      returned,
      calls: num(ledger?.calls_counted),
      pctSaved: total > 0 ? (saved / total) * 100 : 0,
      cost: (saved / 1e6) * priceFor(price, model),
      hasLedger: Boolean(ledger),
      orphaned: true,
    });
  }

  repoRows.sort((a, b) => b.saved - a.saved || a.name.localeCompare(b.name));
  const maxSaved = repoRows.reduce((max, r) => Math.max(max, r.saved), 0);
  for (const row of repoRows) row.share = maxSaved > 0 ? row.saved / maxSaved : 0;

  const languageRows = Object.entries(savings?.per_language || {})
    .map(([lang, v]) => ({ lang, saved: num(v.tokens_saved), calls: num(v.calls_counted) }))
    .filter((r) => r.saved > 0)
    .sort((a, b) => b.saved - a.saved);

  return {
    fetchedAt: Date.now(),
    model,
    daemon: status
      ? {
          version: status.version || '',
          pid: num(status.pid),
          uptimeSec: num(status.uptime_seconds),
          sessions: num(status.sessions),
          memoryBytes: num(status.memory_bytes),
          ready: status.ready !== false,
          warmupSec: num(status.warmup_seconds),
          searchDocs: num(status.search_backend?.doc_count),
        }
      : null,
    savings: savings
      ? {
          saved: num(savings.tokens_saved),
          returned: num(savings.tokens_returned),
          calls: num(savings.calls_counted),
          since: savings.first_seen || null,
          ledgerPath: savings.path || '',
          buckets,
          price,
          perTool: buckets.week.perTool,
          perLanguage: languageRows,
          perClient: (savings.per_client || [])
            .map((c) => ({ name: c.client, saved: num(c.tokens_saved), calls: num(c.calls_counted) }))
            .sort((a, b) => b.saved - a.saved),
          perModel: (savings.per_model || [])
            .map((m) => ({ name: m.model, saved: num(m.tokens_saved), cost: num(m.cost_avoided_usd) }))
            .sort((a, b) => b.saved - a.saved),
        }
      : null,
    repos: repoRows,
    errors,
    stderr: cleanStderr([statusRes.stderr, reposRes.stderr, savingsRes.stderr]),
  };
}

module.exports = { fetchSnapshot, DEFAULT_MODEL, priceFor };
