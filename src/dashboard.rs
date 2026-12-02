use crate::gortex::actions;
use crate::gortex::cli::{self, RunOptions};
use crate::gortex::models::{ActionResult, HttpAddr};
use crate::local_tls;
use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Empty, Full};
use hyper::body::Incoming;
use hyper::header::{self, HeaderName, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as ServerBuilder;
use percent_encoding::percent_decode_str;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, RwLock, broadcast, oneshot};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;

pub const DEFAULT_DASHBOARD_PORT: u16 = 4748;
pub const DEFAULT_IDLE_MS: u64 = 5 * 60 * 1000;
pub const ORIGIN_SENTINEL: &str = "http://__GORTEX_ORIGIN__";

include!(concat!(env!("OUT_DIR"), "/bundled_web.rs"));

#[derive(Debug, Clone)]
enum AssetBackend {
    Bundled,
    Disk(PathBuf),
}

fn has_bundled_web() -> bool {
    lookup_bundled_raw("index.html").is_some()
}

fn lookup_bundled_raw(rel_path: &str) -> Option<&'static [u8]> {
    BUNDLED_WEB_FILES
        .binary_search_by_key(&rel_path, |(path, _)| *path)
        .ok()
        .map(|idx| BUNDLED_WEB_FILES[idx].1)
}

fn resolve_bundled_path(pathname: &str) -> Option<&'static str> {
    let decoded = percent_decode_str(pathname).decode_utf8().ok()?;
    let mut parts: Vec<&str> = Vec::new();
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            s => parts.push(s),
        }
    }

    let trailing_slash = decoded.ends_with('/');
    let rel = parts.join("/");
    let mut candidates = Vec::new();

    if rel.is_empty() {
        candidates.push("index.html".to_string());
    } else if trailing_slash {
        candidates.push(format!("{rel}/index.html"));
    } else {
        candidates.push(rel.clone());
        candidates.push(format!("{rel}/index.html"));
        candidates.push(format!("{rel}.html"));
    }

    for candidate in candidates {
        if let Ok(idx) = BUNDLED_WEB_FILES.binary_search_by_key(&candidate.as_str(), |(p, _)| *p) {
            return Some(BUNDLED_WEB_FILES[idx].0);
        }
    }

    if let Ok(idx) = BUNDLED_WEB_FILES.binary_search_by_key(&"index.html", |(p, _)| *p) {
        Some(BUNDLED_WEB_FILES[idx].0)
    } else {
        None
    }
}

type RespBody = BoxBody<Bytes, hyper::Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardStatus {
    pub running: bool,
    pub url: Option<String>,
}

struct ServerHandle {
    public_url: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    accept_task: JoinHandle<()>,
    conn_tasks: Arc<Mutex<Vec<JoinHandle<()>>>>,
    file_cache: Arc<RwLock<HashMap<String, Bytes>>>,
}

struct DashboardInner {
    server: Option<ServerHandle>,
    configured_idle_ms: Option<u64>,
    active_idle_ms: u64,
    idle_timer_task: Option<JoinHandle<()>>,
    opening: bool,
    web_root_override: Option<PathBuf>,
}

/// Local HTTP server + daemon `/v1/*` reverse proxy for the bundled `web/` submodule.
#[derive(Clone)]
pub struct DashboardServer {
    inner: Arc<Mutex<DashboardInner>>,
    in_flight: Arc<AtomicUsize>,
    idle_generation: Arc<AtomicU64>,
    status_tx: broadcast::Sender<DashboardStatus>,
    client: Client<HttpConnector, Incoming>,
    probe_client: Client<HttpConnector, Empty<Bytes>>,
    runtime: Handle,
}

struct RequestGuard {
    dashboard: DashboardServer,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        let prev = self.dashboard.in_flight.fetch_sub(1, Ordering::SeqCst);
        if prev <= 1 {
            let d = self.dashboard.clone();
            self.dashboard.runtime.spawn(async move {
                d.schedule_idle_stop().await;
            });
        }
    }
}

impl DashboardServer {
    pub fn new(runtime: Handle) -> Self {
        let (status_tx, _) = broadcast::channel(32);
        let client = Client::builder(TokioExecutor::new()).build_http();
        let probe_client = Client::builder(TokioExecutor::new()).build_http();
        Self {
            inner: Arc::new(Mutex::new(DashboardInner {
                server: None,
                configured_idle_ms: None,
                active_idle_ms: DEFAULT_IDLE_MS,
                idle_timer_task: None,
                opening: false,
                web_root_override: None,
            })),
            in_flight: Arc::new(AtomicUsize::new(0)),
            idle_generation: Arc::new(AtomicU64::new(0)),
            status_tx,
            client,
            probe_client,
            runtime,
        }
    }

    #[cfg(test)]
    pub fn set_web_root_override(&self, path: PathBuf) {
        let inner = self.inner.clone();
        self.runtime.block_on(async move {
            inner.lock().await.web_root_override = Some(path);
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DashboardStatus> {
        self.status_tx.subscribe()
    }

    pub fn is_running_blocking(&self) -> bool {
        self.inner
            .try_lock()
            .map(|g| g.server.is_some())
            .unwrap_or(false)
    }

    pub async fn is_running(&self) -> bool {
        self.inner.lock().await.server.is_some()
    }

    pub async fn url(&self) -> Option<String> {
        self.inner
            .lock()
            .await
            .server
            .as_ref()
            .map(|s| s.public_url.clone())
    }

    fn resolve_idle_ms_locked(inner: &DashboardInner, override_ms: Option<u64>) -> u64 {
        if let Some(ms) = override_ms {
            return ms;
        }
        if let Some(ms) = inner.configured_idle_ms {
            return ms;
        }
        if let Ok(env_val) = env::var("GX_DASHBOARD_IDLE_MS")
            && let Ok(parsed) = env_val.trim().parse::<u64>()
        {
            return parsed;
        }
        DEFAULT_IDLE_MS
    }

    pub async fn set_idle_ms(&self, ms: u64) {
        let should_reschedule = {
            let mut guard = self.inner.lock().await;
            guard.configured_idle_ms = Some(ms);
            guard.active_idle_ms = ms;
            guard.server.is_some() && self.in_flight.load(Ordering::SeqCst) == 0
        };
        if should_reschedule {
            self.schedule_idle_stop().await;
        }
    }

    pub fn set_idle_ms_bg(&self, ms: u64) {
        let d = self.clone();
        self.runtime.spawn(async move {
            d.set_idle_ms(ms).await;
        });
    }

    async fn clear_idle_timer(&self) {
        self.idle_generation.fetch_add(1, Ordering::SeqCst);
        let mut guard = self.inner.lock().await;
        if let Some(task) = guard.idle_timer_task.take() {
            task.abort();
        }
    }

    async fn schedule_idle_stop(&self) {
        let generation = self.idle_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let idle_ms = {
            let mut guard = self.inner.lock().await;
            if let Some(task) = guard.idle_timer_task.take() {
                task.abort();
            }
            if guard.server.is_none()
                || self.in_flight.load(Ordering::SeqCst) > 0
                || guard.active_idle_ms == 0
            {
                return;
            }
            guard.active_idle_ms
        };

        let d = self.clone();
        let timer_task = self.runtime.spawn(async move {
            let mut wait_ms = idle_ms;
            loop {
                tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                if d.idle_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                if d.in_flight.load(Ordering::SeqCst) > 0 {
                    continue;
                }
                let next_wait = {
                    let guard = d.inner.lock().await;
                    if guard.server.is_none() || guard.active_idle_ms == 0 {
                        return;
                    }
                    if guard.opening {
                        Some(guard.active_idle_ms)
                    } else {
                        None
                    }
                };
                if let Some(ms) = next_wait {
                    wait_ms = ms;
                    continue;
                }
                let _ = d.stop().await;
                return;
            }
        });

        let mut guard = self.inner.lock().await;
        if self.idle_generation.load(Ordering::SeqCst) == generation {
            guard.idle_timer_task = Some(timer_task);
        } else {
            timer_task.abort();
        }
    }

    async fn notify_state(&self) {
        let status = {
            let guard = self.inner.lock().await;
            match guard.server.as_ref() {
                Some(s) => DashboardStatus {
                    running: true,
                    url: Some(s.public_url.clone()),
                },
                None => DashboardStatus {
                    running: false,
                    url: None,
                },
            }
        };
        let _ = self.status_tx.send(status);
    }

    pub async fn web_root(&self) -> PathBuf {
        if let Some(custom) = self.inner.lock().await.web_root_override.clone() {
            return custom;
        }
        resolve_web_root()
    }

    pub async fn ensure_server(&self, idle_override: Option<u64>) -> ActionResult {
        self.ensure_server_with_tls(idle_override, None).await
    }

    pub async fn ensure_server_with_tls(
        &self,
        idle_override: Option<u64>,
        tls_acceptor: Option<TlsAcceptor>,
    ) -> ActionResult {
        {
            let mut guard = self.inner.lock().await;
            guard.active_idle_ms = Self::resolve_idle_ms_locked(&guard, idle_override);
            if let Some(ref srv) = guard.server {
                let url = srv.public_url.clone();
                drop(guard);
                self.schedule_idle_stop().await;
                return ActionResult {
                    ok: true,
                    url: Some(url),
                    running: true,
                    ..Default::default()
                };
            }
        }

        let backend = self.resolve_asset_backend().await;
        let Some(backend) = backend else {
            return ActionResult::fail(
                "Dashboard build not found.",
                "Run `node scripts/build-web.mjs` and rebuild gortex-bar to bundle the web/ submodule.",
            );
        };

        let want_https = tls_acceptor.is_some();
        let (listener, port, active_tls) = match TcpListener::bind(SocketAddr::from((
            [127, 0, 0, 1],
            DEFAULT_DASHBOARD_PORT,
        )))
        .await
        {
            Ok(l) => {
                let p = l.local_addr().map(|a| a.port()).unwrap_or(DEFAULT_DASHBOARD_PORT);
                (l, p, tls_acceptor)
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                // If 4748 is occupied by another process, fall back to an ephemeral HTTP port
                // because the pf 443 -> 4748 redirect targets 4748 specifically.
                match TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await {
                    Ok(l) => {
                        let p = match l.local_addr() {
                            Ok(addr) => addr.port(),
                            Err(e) => {
                                return ActionResult::fail(
                                    "Could not determine dashboard server port.",
                                    e.to_string(),
                                );
                            }
                        };
                        (l, p, None)
                    }
                    Err(e) => {
                        return ActionResult::fail(
                            "Could not start local dashboard server.",
                            e.to_string(),
                        );
                    }
                }
            }
            Err(err) => {
                return ActionResult::fail(
                    "Could not start local dashboard server.",
                    err.to_string(),
                );
            }
        };

        let (public_origin, public_url) = if active_tls.is_some() && want_https {
            (
                local_tls::DASHBOARD_PUBLIC_ORIGIN.to_string(),
                local_tls::DASHBOARD_PUBLIC_URL.to_string(),
            )
        } else {
            let orig = format!("http://127.0.0.1:{port}");
            (orig.clone(), orig)
        };

        let file_cache: Arc<RwLock<HashMap<String, Bytes>>> = Arc::new(RwLock::new(HashMap::new()));
        let conn_tasks: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();

        let d = self.clone();
        let cache_for_accept = file_cache.clone();
        let tasks_for_accept = conn_tasks.clone();
        let backend_for_accept = backend;
        let origin_for_accept = Arc::new(public_origin);

        let accept_task = self.runtime.spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        break;
                    }
                    accepted = listener.accept() => {
                        let Ok((stream, _peer)) = accepted else {
                            continue;
                        };
                        let d_conn = d.clone();
                        let cache_conn = cache_for_accept.clone();
                        let backend_conn = backend_for_accept.clone();
                        let origin_conn = origin_for_accept.clone();
                        let tls_conn = active_tls.clone();

                        let task = d.runtime.spawn(async move {
                            let service = service_fn(move |req: Request<Incoming>| {
                                let d_req = d_conn.clone();
                                let cache_req = cache_conn.clone();
                                let backend_req = backend_conn.clone();
                                let origin_req = origin_conn.clone();
                                async move {
                                    Ok::<_, std::convert::Infallible>(
                                        d_req.handle_request(req, &origin_req, &backend_req, &cache_req).await,
                                    )
                                }
                            });
                            if let Some(acceptor) = tls_conn {
                                if let Ok(tls_stream) = acceptor.accept(stream).await {
                                    let io = TokioIo::new(tls_stream);
                                    let _ = ServerBuilder::new(TokioExecutor::new())
                                        .serve_connection(io, service)
                                        .await;
                                }
                            } else {
                                let io = TokioIo::new(stream);
                                let _ = ServerBuilder::new(TokioExecutor::new())
                                    .serve_connection(io, service)
                                    .await;
                            }
                        });

                        let mut list = tasks_for_accept.lock().await;
                        list.retain(|t| !t.is_finished());
                        list.push(task);
                    }
                }
            }
        });

        self.in_flight.store(0, Ordering::SeqCst);
        {
            let mut guard = self.inner.lock().await;
            guard.server = Some(ServerHandle {
                public_url: public_url.clone(),
                shutdown_tx: Some(shutdown_tx),
                accept_task,
                conn_tasks,
                file_cache,
            });
        }

        self.schedule_idle_stop().await;
        self.notify_state().await;

        ActionResult {
            ok: true,
            url: Some(public_url),
            running: true,
            ..Default::default()
        }
    }

    async fn resolve_asset_backend(&self) -> Option<AssetBackend> {
        if let Some(custom) = self.inner.lock().await.web_root_override.clone() {
            return if custom.join("index.html").is_file() {
                Some(AssetBackend::Disk(fs::canonicalize(&custom).unwrap_or(custom)))
            } else {
                None
            };
        }
        if has_bundled_web() {
            return Some(AssetBackend::Bundled);
        }
        let disk = resolve_web_root();
        if disk.join("index.html").is_file() {
            return Some(AssetBackend::Disk(fs::canonicalize(&disk).unwrap_or(disk)));
        }
        None
    }

    async fn handle_request(
        &self,
        req: Request<Incoming>,
        origin: &str,
        backend: &AssetBackend,
        file_cache: &Arc<RwLock<HashMap<String, Bytes>>>,
    ) -> Response<RespBody> {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        self.clear_idle_timer().await;
        let _guard = RequestGuard {
            dashboard: self.clone(),
        };

        let path = req.uri().path();
        if path == "/v1" || path.starts_with("/v1/") {
            return self.proxy_api_request(req).await;
        }

        serve_static(req.method(), path, origin, backend, file_cache).await
    }

    async fn proxy_api_request(&self, req: Request<Incoming>) -> Response<RespBody> {
        let target = actions::read_configured_http_addr();
        let path_and_query = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/");
        let uri_str = format!("http://{}:{}{}", target.host, target.port, path_and_query);
        let Ok(uri) = uri_str.parse::<Uri>() else {
            return text_response(StatusCode::BAD_REQUEST, "Bad Request");
        };

        let (parts, body) = req.into_parts();
        let mut builder = Request::builder().method(parts.method).uri(uri);

        let mut has_auth = false;
        for (name, value) in &parts.headers {
            let lower = name.as_str().to_ascii_lowercase();
            if matches!(lower.as_str(), "host" | "origin" | "referer" | "connection") {
                continue;
            }
            if lower == "authorization" {
                has_auth = true;
            }
            builder = builder.header(name, value);
        }

        let host_header = format!("{}:{}", target.host, target.port);
        if let Ok(hv) = HeaderValue::from_str(&host_header) {
            builder = builder.header(header::HOST, hv);
        }
        if !has_auth
            && let Ok(token) = env::var("GORTEX_DAEMON_HTTP_TOKEN")
            && !token.is_empty()
            && let Ok(hv) = HeaderValue::from_str(&format!("Bearer {token}"))
        {
            builder = builder.header(header::AUTHORIZATION, hv);
        }

        let Ok(proxy_req) = builder.body(body) else {
            return text_response(StatusCode::INTERNAL_SERVER_ERROR, "Proxy request failed");
        };

        match self.client.request(proxy_req).await {
            Ok(proxy_res) => {
                let (mut res_parts, res_body) = proxy_res.into_parts();
                let is_sse = res_parts
                    .headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|ct| ct.contains("text/event-stream"))
                    .unwrap_or(false);
                if is_sse {
                    res_parts.headers.insert(
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("no-cache, no-transform"),
                    );
                    res_parts.headers.insert(
                        HeaderName::from_static("x-accel-buffering"),
                        HeaderValue::from_static("no"),
                    );
                }
                Response::from_parts(res_parts, res_body.boxed())
            }
            Err(err) => {
                let payload = serde_json::json!({
                    "error": format!(
                        "Gortex daemon HTTP API is unavailable at http://{}:{} ({})",
                        target.host, target.port, err
                    )
                })
                .to_string();
                Response::builder()
                    .status(StatusCode::SERVICE_UNAVAILABLE)
                    .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                    .header(header::CONTENT_LENGTH, payload.len())
                    .body(full_body(payload))
                    .unwrap_or_else(|_| text_response(StatusCode::SERVICE_UNAVAILABLE, "Unavailable"))
            }
        }
    }

    pub async fn probe_daemon_http(&self, target: &HttpAddr, timeout_ms: u64) -> bool {
        let uri_str = format!("http://{}:{}/v1/health", target.host, target.port);
        let Ok(uri) = uri_str.parse::<Uri>() else {
            return false;
        };
        let Ok(req) = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header(header::HOST, format!("{}:{}", target.host, target.port))
            .body(Empty::<Bytes>::new())
        else {
            return false;
        };

        match tokio::time::timeout(
            Duration::from_millis(timeout_ms),
            self.probe_client.request(req),
        )
        .await
        {
            Ok(Ok(res)) => {
                let code = res.status().as_u16();
                (200..500).contains(&code)
            }
            _ => false,
        }
    }

    async fn poll_http_ready(&self, target: &HttpAddr, tries: usize, every_ms: u64) -> bool {
        for _ in 0..tries {
            if self.probe_daemon_http(target, 1_200).await {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(every_ms)).await;
        }
        false
    }

    pub async fn ensure_daemon_http(&self) -> ActionResult {
        let target = actions::read_configured_http_addr();
        if self.probe_daemon_http(&target, 1_500).await {
            return ActionResult {
                ok: true,
                restarted: false,
                ..Default::default()
            };
        }

        if cli::resolve_binary().is_none() {
            return ActionResult::fail(
                "gortex is not installed.",
                "Install gortex first, then reopen the dashboard.",
            );
        }

        let status = cli::run(
            &["daemon", "status", "--format", "json"],
            RunOptions {
                timeout_ms: 4_000,
                json: true,
                cwd: None,
            },
        )
        .await;
        let was_running = status.ok;

        if was_running {
            let stop_res = cli::run(
                &["daemon", "stop"],
                RunOptions {
                    timeout_ms: 20_000,
                    json: false,
                    cwd: None,
                },
            )
            .await;
            if !stop_res.ok {
                return ActionResult::fail(
                    "Could not enable daemon HTTP API.",
                    stop_res
                        .error
                        .map(|e| e.message)
                        .unwrap_or_else(|| "Failed to stop existing daemon.".into()),
                );
            }
        }

        let start_res = cli::run(
            &["daemon", "start", "--detach", "--http-addr", &target.addr],
            RunOptions {
                timeout_ms: 30_000,
                json: false,
                cwd: None,
            },
        )
        .await;
        if !start_res.ok {
            return ActionResult::fail(
                "Could not start daemon with HTTP API.",
                start_res.error.map(|e| e.message).unwrap_or_default(),
            );
        }

        if !self.poll_http_ready(&target, 40, 400).await {
            let _ = actions::poll_until_up(5, 300).await;
            return ActionResult::fail(
                "Daemon HTTP API did not become ready in time.",
                format!("Tried http://{}:{}/v1/health", target.host, target.port),
            );
        }

        ActionResult {
            ok: true,
            restarted: was_running,
            ..Default::default()
        }
    }

    pub async fn open<F>(&self, open_browser: F) -> ActionResult
    where
        F: FnOnce(&str),
    {
        {
            let mut guard = self.inner.lock().await;
            if guard.opening {
                return ActionResult {
                    ok: true,
                    url: guard.server.as_ref().map(|s| s.public_url.clone()),
                    running: guard.server.is_some(),
                    ..Default::default()
                };
            }
            guard.opening = true;
        }

        let result = async {
            let mut fallback_notice: Option<String> = None;
            let tls_acceptor = if env::var("GX_NO_LOCAL_DOMAIN").as_deref() == Ok("1") {
                None
            } else {
                let setup_res = tokio::task::spawn_blocking(|| {
                    local_tls::ensure_local_domain_setup(DEFAULT_DASHBOARD_PORT)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));

                match setup_res {
                    Ok(()) => match local_tls::load_tls_acceptor() {
                        Ok(acc) => Some(acc),
                        Err(err) => {
                            fallback_notice = Some(format!(
                                "Local HTTPS cert could not be loaded ({err}); opened on localhost."
                            ));
                            None
                        }
                    },
                    Err(reason) => {
                        fallback_notice = Some(format!(
                            "Opened on localhost ({reason}). Run scripts/setup-local-domain.sh for https://dash.gortex.local/."
                        ));
                        None
                    }
                }
            };

            let srv_res = self.ensure_server_with_tls(None, tls_acceptor).await;
            if !srv_res.ok {
                return srv_res;
            }
            let url = srv_res.url.clone().unwrap_or_default();

            let daemon_res = self.ensure_daemon_http().await;
            open_browser(&url);

            if !daemon_res.ok {
                return ActionResult {
                    ok: false,
                    url: Some(url),
                    message: daemon_res.message,
                    detail: daemon_res.detail,
                    running: true,
                    restarted: false,
                };
            }

            let (message, detail) = if daemon_res.restarted {
                (
                    "Daemon HTTP enabled · Dashboard opened.".to_string(),
                    fallback_notice.unwrap_or_default(),
                )
            } else if let Some(notice) = fallback_notice {
                ("Dashboard opened on localhost.".to_string(), notice)
            } else {
                (String::new(), String::new())
            };

            ActionResult {
                ok: true,
                url: Some(url),
                restarted: daemon_res.restarted,
                running: true,
                message,
                detail,
            }
        }
        .await;

        {
            let mut guard = self.inner.lock().await;
            guard.opening = false;
        }
        result
    }

    pub async fn stop(&self) -> bool {
        self.clear_idle_timer().await;
        self.in_flight.store(0, Ordering::SeqCst);

        let srv = {
            let mut guard = self.inner.lock().await;
            guard.server.take()
        };

        let Some(mut handle) = srv else {
            return false;
        };

        if let Some(tx) = handle.shutdown_tx.take() {
            let _ = tx.send(());
        }
        handle.accept_task.abort();
        {
            let mut tasks = handle.conn_tasks.lock().await;
            for t in tasks.drain(..) {
                t.abort();
            }
        }
        handle.file_cache.write().await.clear();
        self.notify_state().await;
        true
    }

    pub fn stop_blocking(&self) -> bool {
        self.runtime.block_on(self.stop())
    }
}

pub fn resolve_web_root() -> PathBuf {
    if let Ok(exe) = env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        // Inside macOS .app bundle: Contents/MacOS/gortex-bar -> Contents/Resources/build/web
        let bundle_res = exe_dir.join("../Resources/build/web");
        if bundle_res.join("index.html").is_file() {
            return bundle_res;
        }
        let sibling = exe_dir.join("build/web");
        if sibling.join("index.html").is_file() {
            return sibling;
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let candidate = cwd.join("build/web");
        if candidate.join("index.html").is_file() {
            return candidate;
        }
    }
    let manifest_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("build/web");
    if manifest_candidate.join("index.html").is_file() {
        return manifest_candidate;
    }
    PathBuf::from("build/web")
}

fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn needs_origin_rewrite(ext: &str) -> bool {
    matches!(ext, "js" | "mjs" | "html" | "txt")
}

pub fn resolve_static_file(root: &Path, pathname: &str) -> Option<PathBuf> {
    let decoded = percent_decode_str(pathname).decode_utf8().ok()?;
    let mut parts: Vec<&str> = Vec::new();
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            s => parts.push(s),
        }
    }

    let trailing_slash = decoded.ends_with('/');
    let rel = parts.join("/");
    let mut candidates = Vec::new();

    if rel.is_empty() {
        candidates.push(root.join("index.html"));
    } else if trailing_slash {
        candidates.push(root.join(&rel).join("index.html"));
    } else {
        candidates.push(root.join(&rel));
        candidates.push(root.join(&rel).join("index.html"));
        candidates.push(root.join(format!("{rel}.html")));
    }

    for candidate in candidates {
        // Reject any component traversal before touching disk
        if candidate
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            continue;
        }
        if let Ok(resolved) = fs::canonicalize(&candidate)
            && (resolved.starts_with(root) || resolved == root)
            && resolved.is_file()
        {
            return Some(resolved);
        }
    }

    let fallback = root.join("index.html");
    if fallback.is_file() {
        Some(fallback)
    } else {
        None
    }
}

fn rewrite_origin_bytes(raw: &[u8], ext: &str, origin: &str) -> Bytes {
    if !needs_origin_rewrite(ext) {
        return Bytes::copy_from_slice(raw);
    }
    match std::str::from_utf8(raw) {
        Ok(text) => {
            if text.contains(ORIGIN_SENTINEL) {
                Bytes::from(text.replace(ORIGIN_SENTINEL, origin).into_bytes())
            } else {
                Bytes::copy_from_slice(raw)
            }
        }
        Err(_) => Bytes::copy_from_slice(raw),
    }
}

async fn read_disk_asset(
    file_path: &Path,
    origin: &str,
    cache: &Arc<RwLock<HashMap<String, Bytes>>>,
) -> Result<Bytes, std::io::Error> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let rewrite = needs_origin_rewrite(&ext);
    let cache_key = format!("disk:{}\0{origin}", file_path.display());

    if rewrite
        && let Some(hit) = cache.read().await.get(&cache_key)
    {
        return Ok(hit.clone());
    }

    let raw = tokio::fs::read(file_path).await?;
    if !rewrite {
        return Ok(Bytes::from(raw));
    }

    let bytes = rewrite_origin_bytes(&raw, &ext, origin);
    cache.write().await.insert(cache_key, bytes.clone());
    Ok(bytes)
}

async fn read_bundled_asset(
    rel_path: &str,
    origin: &str,
    cache: &Arc<RwLock<HashMap<String, Bytes>>>,
) -> Option<Bytes> {
    let ext = Path::new(rel_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let rewrite = needs_origin_rewrite(&ext);
    let cache_key = format!("bundled:{rel_path}\0{origin}");

    if rewrite
        && let Some(hit) = cache.read().await.get(&cache_key)
    {
        return Some(hit.clone());
    }

    let raw = lookup_bundled_raw(rel_path)?;
    if !rewrite {
        return Some(Bytes::from_static(raw));
    }

    let bytes = rewrite_origin_bytes(raw, &ext, origin);
    cache.write().await.insert(cache_key, bytes.clone());
    Some(bytes)
}

async fn serve_static(
    method: &Method,
    pathname: &str,
    origin: &str,
    backend: &AssetBackend,
    file_cache: &Arc<RwLock<HashMap<String, Bytes>>>,
) -> Response<RespBody> {
    if method != Method::GET && method != Method::HEAD {
        return text_response(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
    }

    let (ext, body_res) = match backend {
        AssetBackend::Bundled => {
            let Some(rel_path) = resolve_bundled_path(pathname) else {
                return text_response(StatusCode::NOT_FOUND, "Not Found");
            };
            let ext = Path::new(rel_path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let body = match read_bundled_asset(rel_path, origin, file_cache).await {
                Some(b) => Ok(b),
                None => return text_response(StatusCode::NOT_FOUND, "Not Found"),
            };
            (ext, body)
        }
        AssetBackend::Disk(root) => {
            let Some(file_path) = resolve_static_file(root, pathname) else {
                return text_response(StatusCode::NOT_FOUND, "Not Found");
            };
            let ext = file_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let body = read_disk_asset(&file_path, origin, file_cache).await;
            (ext, body)
        }
    };

    match body_res {
        Ok(body) => {
            let content_type = mime_for_ext(&ext);
            let cache_control = if pathname.starts_with("/_next/static/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let len = body.len();
            let out_body = if method == Method::HEAD {
                Empty::<Bytes>::new()
                    .map_err(|never| match never {})
                    .boxed()
            } else {
                Full::new(body).map_err(|never| match never {}).boxed()
            };
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::CONTENT_LENGTH, len)
                .header(header::CACHE_CONTROL, cache_control)
                .body(out_body)
                .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "Error"))
        }
        Err(err) => text_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to read asset: {err}"),
        ),
    }
}

fn full_body(data: impl Into<Bytes>) -> RespBody {
    Full::new(data.into())
        .map_err(|never| match never {})
        .boxed()
}

fn text_response(status: StatusCode, msg: &str) -> Response<RespBody> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(full_body(msg.to_string()))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_file_serving_and_origin_rewrite() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = std::env::temp_dir().join(format!("gortex-bar-web-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("_next/static")).unwrap();
        fs::write(
            dir.join("index.html"),
            format!("<html><script>const API = \"{ORIGIN_SENTINEL}\";</script></html>"),
        )
        .unwrap();
        fs::write(dir.join("_next/static/app.js"), "console.log('ok');").unwrap();

        let srv = DashboardServer::new(rt.handle().clone());
        srv.set_web_root_override(dir.clone());

        rt.block_on(async {
            let started = srv.ensure_server(Some(0)).await;
            assert!(started.ok, "server failed: {:?}", started);
            let url = started.url.unwrap();

            let client: Client<HttpConnector, Empty<Bytes>> =
                Client::builder(TokioExecutor::new()).build_http();

            // 1. Origin sentinel gets rewritten to live origin
            let res = client
                .get(format!("{url}/").parse::<Uri>().unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let body = res.into_body().collect().await.unwrap().to_bytes();
            let text = String::from_utf8(body.to_vec()).unwrap();
            assert!(text.contains(&url), "expected {url} in {text}");
            assert!(!text.contains(ORIGIN_SENTINEL));

            // 2. Immutable cache header for /_next/static/*
            let res = client
                .get(format!("{url}/_next/static/app.js").parse::<Uri>().unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(
                res.headers().get(header::CACHE_CONTROL).unwrap(),
                "public, max-age=31536000, immutable"
            );

            // 3. Path traversal blocked
            assert!(resolve_static_file(&fs::canonicalize(&dir).unwrap(), "/../Cargo.toml").is_none());

            // 4. Clean stop
            assert!(srv.stop().await);
            assert!(!srv.is_running().await);
        });

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_web_assets_resolve_and_reject_traversal() {
        assert!(
            has_bundled_web(),
            "expected build/web to be embedded at compile time"
        );
        assert_eq!(resolve_bundled_path("/"), Some("index.html"));
        assert_eq!(resolve_bundled_path("/graph/"), Some("graph/index.html"));
        assert_eq!(resolve_bundled_path("/../Cargo.toml"), None);
    }
}
