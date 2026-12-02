'use strict';

const { fetchSnapshot } = require('./gortex/queries');
const store = require('./state');
const settings = require('./settings');

/**
 * Polling + the click-to-refresh behaviour.
 *
 * Every time the popover opens, the caller asks for a forced refresh: it skips
 * the freshness threshold and runs even if one just finished. If a refresh is
 * already in flight, the request is kept as a trailing run instead of being
 * dropped, so clicking repeatedly always ends with fresh data.
 */

let inflight = null;
let trailing = null;
let visible = false;
let timer = null;
let lastReason = 'startup';
let consecutiveFailures = 0;

let emit = () => {};

function setEmitter(fn) {
  emit = fn;
}

function busy(state, label) {
  emit({ type: 'busy', busy: state, label: label || '' });
}

async function runOnce(reason) {
  const started = Date.now();
  busy(true, reason === 'open' ? 'Refreshing…' : 'Updating…');
  let snapshot;
  try {
    snapshot = await fetchSnapshot({ model: settings.read().costModel });
  } catch (err) {
    snapshot = {
      ...(store.get() || {}),
      fetchedAt: Date.now(),
      errors: [{ source: 'queries', kind: 'failed', message: String(err && err.message) }],
    };
  }

  snapshot.fetchedAt = Date.now();
  snapshot.latencyMs = Date.now() - started;
  snapshot.reason = reason;
  snapshot.settings = settings.read();

  const hardFailure = snapshot.errors.some((e) => e.source === 'daemon');
  consecutiveFailures = hardFailure ? consecutiveFailures + 1 : 0;

  const next = store.set(snapshot);
  lastReason = reason;
  busy(false);
  emit({ type: 'snapshot', snapshot: next });
  return next;
}

/**
 * @param {{force?: boolean, reason?: string}} opts
 */
function refresh(opts = {}) {
  const reason = opts.reason || 'manual';

  if (inflight) {
    if (opts.force) trailing = reason;
    return inflight;
  }

  inflight = runOnce(reason).finally(() => {
    inflight = null;
    if (trailing) {
      const queued = trailing;
      trailing = null;
      refresh({ force: true, reason: queued });
    }
  });

  return inflight;
}

function loop() {
  if (timer) clearInterval(timer);
  timer = setInterval(() => {
    if (!visible) return;
    if (inflight) return;
    const wait = settings.read().refreshMs * Math.min(2 ** consecutiveFailures, 6);
    const age = Date.now() - (store.get()?.fetchedAt || 0);
    if (age >= wait) refresh({ reason: 'poll' });
  }, 1000);
  if (timer.unref) timer.unref();
}

function start() {
  loop();
}

function setVisible(value) {
  visible = Boolean(value);
  if (visible) refresh({ force: true, reason: 'open' });
}

function stop() {
  if (timer) clearInterval(timer);
  timer = null;
}

module.exports = { start, stop, refresh, setVisible, setEmitter, isBusy: () => Boolean(inflight), lastReason: () => lastReason };
