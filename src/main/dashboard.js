'use strict';

/**
 * Local HTTP server + daemon API proxy for the bundled gortexhq/web dashboard.
 *
 * Starts on demand when the user opens the dashboard, serves the static export
 * from `build/web/` on 127.0.0.1:4748 (falling back to an OS-assigned loopback
 * port if 4748 is busy), reverse-proxies `/v1/*` (including SSE `/v1/events`)
 * to the gortex daemon's HTTP listener on 127.0.0.1:4747, and automatically
 * stops after 5 minutes of idle time (zero in-flight requests).
 */

const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const { shell } = require('electron');

const cli = require('./gortex/cli');
const actions = require('./gortex/actions');

const DEFAULT_DASHBOARD_PORT = 4748;
const DEFAULT_IDLE_MS = 5 * 60 * 1000;
const ORIGIN_SENTINEL = 'http://__GORTEX_ORIGIN__';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.gif': 'image/gif',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.txt': 'text/plain; charset=utf-8',
  '.map': 'application/json; charset=utf-8',
  '.wasm': 'application/wasm',
};

const REWRITE_EXTS = new Set(['.js', '.mjs', '.html', '.txt']);

let server = null;
let serverPort = 0;
let activeSockets = new Set();
let fileCache = new Map();
let pendingOpen = null;
let inFlightRequests = 0;
let idleTimer = null;
let configuredIdleMs = null;
let activeIdleMs = DEFAULT_IDLE_MS;
let stateListener = null;

function isValidIdleMs(value) {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

function setListener(fn) {
  stateListener = typeof fn === 'function' ? fn : null;
}

function notifyState() {
  if (!stateListener) return;
  try {
    stateListener({ running: isRunning(), url: getUrl() });
  } catch {
    /* ignore listener errors */
  }
}

function resolveIdleMs(override) {
  if (isValidIdleMs(override)) return override;
  if (isValidIdleMs(configuredIdleMs)) return configuredIdleMs;
  if (process.env.GX_DASHBOARD_IDLE_MS !== undefined && process.env.GX_DASHBOARD_IDLE_MS !== '') {
    const envVal = Number(process.env.GX_DASHBOARD_IDLE_MS);
    if (isValidIdleMs(envVal)) return envVal;
  }
  return DEFAULT_IDLE_MS;
}

function setIdleMs(ms) {
  if (!isValidIdleMs(ms)) return activeIdleMs;
  configuredIdleMs = ms;
  activeIdleMs = ms;
  if (server && inFlightRequests === 0) {
    scheduleIdleStop();
  }
  return activeIdleMs;
}

function clearIdleTimer() {
  if (idleTimer) {
    clearTimeout(idleTimer);
    idleTimer = null;
  }
}

function scheduleIdleStop() {
  clearIdleTimer();
  if (!server || inFlightRequests > 0 || activeIdleMs === 0) return;
  idleTimer = setTimeout(() => {
    idleTimer = null;
    if (inFlightRequests > 0 || pendingOpen || activeIdleMs === 0) {
      scheduleIdleStop();
      return;
    }
    stop();
  }, activeIdleMs);
  if (typeof idleTimer.unref === 'function') idleTimer.unref();
}

function trackRequest(req, res) {
  inFlightRequests += 1;
  clearIdleTimer();
  let settled = false;
  const finish = () => {
    if (settled) return;
    settled = true;
    inFlightRequests = Math.max(0, inFlightRequests - 1);
    if (inFlightRequests === 0) scheduleIdleStop();
  };
  res.once('finish', finish);
  res.once('close', finish);
  req.once('error', finish);
}

function webRoot() {
  return path.join(__dirname, '..', '..', 'build', 'web');
}

function readConfiguredHttpAddr() {
  return actions.readConfiguredHttpAddr();
}

function probeDaemonHttp(target, timeoutMs = 1500) {
  return new Promise((resolve) => {
    const req = http.request(
      {
        hostname: target.host,
        port: target.port,
        path: '/v1/health',
        method: 'GET',
        timeout: timeoutMs,
        headers: { host: `${target.host}:${target.port}` },
      },
      (res) => {
        res.resume();
        resolve(res.statusCode >= 200 && res.statusCode < 500);
      },
    );
    req.on('timeout', () => {
      req.destroy();
      resolve(false);
    });
    req.on('error', () => resolve(false));
    req.end();
  });
}

async function pollHttpReady(target, { tries = 40, every = 400 } = {}) {
  for (let i = 0; i < tries; i++) {
    if (await probeDaemonHttp(target, 1200)) return true;
    await new Promise((r) => setTimeout(r, every));
  }
  return false;
}

async function ensureDaemonHttp() {
  const target = readConfiguredHttpAddr();
  if (await probeDaemonHttp(target)) {
    return { ok: true, target, restarted: false };
  }

  if (!cli.resolveBinary()) {
    return {
      ok: false,
      target,
      message: 'gortex is not installed.',
      detail: 'Install gortex first, then reopen the dashboard.',
    };
  }

  const status = await cli.run(['daemon', 'status', '--format', 'json'], { timeout: 4000 });
  const wasRunning = status.ok;

  if (wasRunning) {
    const stopRes = await cli.run(['daemon', 'stop'], { json: false, timeout: 20000 });
    if (!stopRes.ok) {
      return {
        ok: false,
        target,
        message: 'Could not enable daemon HTTP API.',
        detail: stopRes.error?.message || 'Failed to stop existing daemon.',
      };
    }
  }

  const startRes = await cli.run(
    ['daemon', 'start', '--detach', '--http-addr', target.addr],
    { json: false, timeout: 30000 },
  );
  if (!startRes.ok) {
    return {
      ok: false,
      target,
      message: 'Could not start daemon with HTTP API.',
      detail: startRes.error?.message || '',
    };
  }

  const up = await pollHttpReady(target);
  if (!up) {
    await actions.pollUntilUp({ tries: 5, every: 300 });
    return {
      ok: false,
      target,
      message: 'Daemon HTTP API did not become ready in time.',
      detail: `Tried http://${target.host}:${target.port}/v1/health`,
    };
  }

  return { ok: true, target, restarted: wasRunning };
}

function proxyApiRequest(req, res) {
  const target = readConfiguredHttpAddr();
  const headers = {};
  for (const [key, value] of Object.entries(req.headers)) {
    const lower = key.toLowerCase();
    if (lower === 'host' || lower === 'origin' || lower === 'referer' || lower === 'connection') {
      continue;
    }
    headers[key] = value;
  }
  headers.host = `${target.host}:${target.port}`;
  if (process.env.GORTEX_DAEMON_HTTP_TOKEN && !headers.authorization) {
    headers.authorization = `Bearer ${process.env.GORTEX_DAEMON_HTTP_TOKEN}`;
  }

  const proxyReq = http.request(
    {
      hostname: target.host,
      port: target.port,
      path: req.url,
      method: req.method,
      headers,
    },
    (proxyRes) => {
      const outHeaders = { ...proxyRes.headers };
      const ct = String(outHeaders['content-type'] || '');
      if (ct.includes('text/event-stream')) {
        outHeaders['cache-control'] = 'no-cache, no-transform';
        outHeaders['x-accel-buffering'] = 'no';
      }
      res.writeHead(proxyRes.statusCode || 502, outHeaders);
      if (ct.includes('text/event-stream') && typeof res.flushHeaders === 'function') {
        res.flushHeaders();
      }
      proxyRes.pipe(res);
    },
  );

  const abortUpstream = () => {
    if (!proxyReq.destroyed) proxyReq.destroy();
  };
  req.on('aborted', abortUpstream);
  res.on('close', abortUpstream);

  proxyReq.on('error', (err) => {
    if (res.headersSent) {
      res.end();
      return;
    }
    const body = JSON.stringify({
      error: `Gortex daemon HTTP API is unavailable at http://${target.host}:${target.port} (${err.code || err.message})`,
    });
    res.writeHead(503, {
      'content-type': 'application/json; charset=utf-8',
      'content-length': Buffer.byteLength(body),
    });
    res.end(body);
  });

  req.pipe(proxyReq);
}

function resolveStaticFile(root, pathname) {
  let decoded;
  try {
    decoded = decodeURIComponent(pathname);
  } catch {
    return null;
  }

  const normalized = path.posix.normalize(decoded);
  if (normalized.includes('..')) return null;

  const rel = normalized.replace(/^\/+/, '');
  const candidates = [];

  if (!rel) {
    candidates.push(path.join(root, 'index.html'));
  } else if (normalized.endsWith('/')) {
    candidates.push(path.join(root, rel, 'index.html'));
  } else {
    candidates.push(path.join(root, rel));
    candidates.push(path.join(root, rel, 'index.html'));
    candidates.push(path.join(root, `${rel}.html`));
  }

  for (const candidate of candidates) {
    const resolved = path.resolve(candidate);
    if (!resolved.startsWith(root + path.sep) && resolved !== root) continue;
    try {
      const stat = fs.statSync(resolved);
      if (stat.isFile()) return resolved;
    } catch {
      /* try next candidate */
    }
  }

  const fallback = path.join(root, 'index.html');
  return fs.existsSync(fallback) ? fallback : null;
}

function readAsset(filePath, origin) {
  const ext = path.extname(filePath).toLowerCase();
  const needsRewrite = REWRITE_EXTS.has(ext);
  const cacheKey = `${filePath}\0${origin}`;

  if (needsRewrite && fileCache.has(cacheKey)) {
    return fileCache.get(cacheKey);
  }

  const raw = fs.readFileSync(filePath);
  if (!needsRewrite) return raw;

  if (!raw.includes(ORIGIN_SENTINEL)) {
    fileCache.set(cacheKey, raw);
    return raw;
  }

  const replaced = Buffer.from(raw.toString('utf8').split(ORIGIN_SENTINEL).join(origin), 'utf8');
  fileCache.set(cacheKey, replaced);
  return replaced;
}

function serveStatic(req, res, pathname, root) {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    res.writeHead(405, { 'content-type': 'text/plain; charset=utf-8' });
    res.end('Method Not Allowed');
    return;
  }

  const filePath = resolveStaticFile(root, pathname);
  if (!filePath) {
    res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
    res.end('Not Found');
    return;
  }

  try {
    const origin = `http://127.0.0.1:${serverPort}`;
    const body = readAsset(filePath, origin);
    const ext = path.extname(filePath).toLowerCase();
    const contentType = MIME[ext] || 'application/octet-stream';
    const isImmutable = pathname.startsWith('/_next/static/');
    res.writeHead(200, {
      'content-type': contentType,
      'content-length': body.length,
      'cache-control': isImmutable ? 'public, max-age=31536000, immutable' : 'no-cache',
    });
    if (req.method === 'HEAD') res.end();
    else res.end(body);
  } catch (err) {
    res.writeHead(500, { 'content-type': 'text/plain; charset=utf-8' });
    res.end(`Failed to read asset: ${err.message}`);
  }
}

function listenOn(srv, port) {
  return new Promise((resolve, reject) => {
    const onError = (err) => {
      srv.removeListener('listening', onListening);
      reject(err);
    };
    const onListening = () => {
      srv.removeListener('error', onError);
      resolve(srv.address().port);
    };
    srv.once('error', onError);
    srv.once('listening', onListening);
    srv.listen(port, '127.0.0.1');
  });
}

async function ensureServer(opts = {}) {
  activeIdleMs = resolveIdleMs(opts.idleMs);
  if (server && serverPort) {
    scheduleIdleStop();
    return { ok: true, url: `http://127.0.0.1:${serverPort}` };
  }

  const root = webRoot();
  if (!fs.existsSync(path.join(root, 'index.html'))) {
    return {
      ok: false,
      message: 'Dashboard build not found.',
      detail: 'Run `pnpm build:web` to build the web/ submodule.',
    };
  }

  fileCache = new Map();
  inFlightRequests = 0;
  const srv = http.createServer((req, res) => {
    trackRequest(req, res);

    let urlObj;
    try {
      urlObj = new URL(req.url || '/', `http://127.0.0.1:${serverPort || DEFAULT_DASHBOARD_PORT}`);
    } catch {
      res.writeHead(400);
      res.end('Bad Request');
      return;
    }

    if (urlObj.pathname === '/v1' || urlObj.pathname.startsWith('/v1/')) {
      proxyApiRequest(req, res);
      return;
    }

    serveStatic(req, res, urlObj.pathname, root);
  });

  srv.on('connection', (socket) => {
    activeSockets.add(socket);
    socket.on('close', () => activeSockets.delete(socket));
  });

  try {
    serverPort = await listenOn(srv, DEFAULT_DASHBOARD_PORT);
  } catch (err) {
    if (err && err.code === 'EADDRINUSE') {
      serverPort = await listenOn(srv, 0);
    } else {
      return {
        ok: false,
        message: 'Could not start local dashboard server.',
        detail: err.message,
      };
    }
  }

  server = srv;
  scheduleIdleStop();
  notifyState();
  return { ok: true, url: `http://127.0.0.1:${serverPort}` };
}

async function open() {
  if (pendingOpen) return pendingOpen;

  pendingOpen = (async () => {
    const srvRes = await ensureServer();
    if (!srvRes.ok) return srvRes;

    const daemonRes = await ensureDaemonHttp();
    await shell.openExternal(srvRes.url);

    if (!daemonRes.ok) {
      return {
        ok: false,
        url: srvRes.url,
        message: daemonRes.message,
        detail: daemonRes.detail,
      };
    }

    return {
      ok: true,
      url: srvRes.url,
      restarted: daemonRes.restarted,
      message: daemonRes.restarted ? 'Daemon HTTP enabled · Dashboard opened.' : '',
    };
  })();

  try {
    return await pendingOpen;
  } finally {
    pendingOpen = null;
  }
}

function stop() {
  clearIdleTimer();
  inFlightRequests = 0;
  if (!server) return false;
  for (const socket of activeSockets) {
    try {
      socket.destroy();
    } catch {
      /* ignore */
    }
  }
  activeSockets.clear();
  try {
    server.close();
  } catch {
    /* ignore */
  }
  server = null;
  serverPort = 0;
  fileCache.clear();
  notifyState();
  return true;
}

function isRunning() {
  return Boolean(server && serverPort);
}

function getUrl() {
  return server && serverPort ? `http://127.0.0.1:${serverPort}` : null;
}

module.exports = {
  open,
  stop,
  isRunning,
  getUrl,
  setListener,
  setIdleMs,
  ensureServer,
  ensureDaemonHttp,
  readConfiguredHttpAddr,
  DEFAULT_DASHBOARD_PORT,
  DEFAULT_IDLE_MS,
};
