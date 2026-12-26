//! instabox.sh over its REST API. The user's API key is read from `key_path()` at each use and
//! sent only to the API, in a header: never to a machine, a command line or a log.

use crate::boat::{ExecResult, Listing, Resume, Sandbox, Usage};
use anyhow::{anyhow, bail, Context, Result};
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const API: &str = "https://api.instabox.sh";
/// Every new machine starts from it: Debian with systemd, Node and passwordless sudo.
const TEMPLATE: &str = "agent-browser";
/// The guest user's home, where a relative path lands.
const HOME: &str = "/data/home";
/// List prices: per vCPU-hour and per GiB-hour of memory, billed per second while running.
const VCPU_HOUR_USD: f64 = 0.004;
const GIB_HOUR_USD: f64 = 0.00225;
/// A size instabox sells on every plan; the free plan sells only this one.
pub const SPEC: &str = "4 vCPU · 8 GB";
pub const HOURLY_USD: f64 = 4.0 * VCPU_HOUR_USD + 8.0 * GIB_HOUR_USD;
/// The API's longest command run.
const EXEC_MAX_SECS: u64 = 600;
/// Retryable refusals (a box still booting, an operation in flight) are retried this long.
const RETRY_FOR: Duration = Duration::from_secs(90);
const OPERATION_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct Instabox {
    base: String,
    key: String,
    http: reqwest::Client,
}

impl std::fmt::Debug for Instabox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instabox").field("base", &self.base).finish_non_exhaustive()
    }
}

/// What the API refused, from its error body.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    retryable: bool,
    retry_after: Option<u64>,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "instabox: {} ({})", self.message.trim_end_matches('.'), self.code)
    }
}

impl std::error::Error for ApiError {}

impl ApiError {
    fn new(status: StatusCode, body: &str, retry_after: Option<u64>) -> Self {
        let v: Value = serde_json::from_str(body).unwrap_or_default();
        let e = &v["error"];
        Self {
            status,
            code: e["code"].as_str().unwrap_or("http_error").to_owned(),
            message: e["message"].as_str().map_or_else(|| format!("HTTP {status}"), str::to_owned),
            retryable: e["retryable"] == true,
            retry_after: e["retryAfterSeconds"].as_u64().or(retry_after),
        }
    }
}

fn api_error(e: &anyhow::Error) -> Option<&ApiError> {
    e.downcast_ref::<ApiError>()
}

/// Where the user keeps their API key (`ibk_...`), only they can read it.
pub fn key_path() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".config/t3fleet/instabox-api-key")
}

/// A machine as t3fleet sees it, in the states `Power` reads. A paused machine counts as
/// stopped: a start resumes it.
pub fn sandbox(v: &Value) -> Result<Sandbox> {
    let id = v["id"].as_str().ok_or_else(|| anyhow!("instabox machine without id"))?.to_owned();
    let raw = v["state"].as_str().unwrap_or_default();
    let state = match raw {
        // Up, but not answering exec and files yet.
        "running" if v["runtime"]["ready"] == false => "starting",
        "running" => "running",
        "stopped" | "suspended" => "stopped",
        "stopping" | "suspending" => "stopping",
        "creating" | "starting" | "resuming" => "starting",
        other => other,
    };
    // No stop time in the API: its last change, once it is down.
    let stopped_at = (state == "stopped")
        .then(|| v["updatedAt"].as_str().and_then(|t| t.parse().ok()))
        .flatten();
    Ok(Sandbox { id, state: state.to_owned(), stopped_at, archive_after: None, ttl_seconds: None })
}

/// The machine's name on instabox: lowercase letters, digits and dashes, as t3fleet's names are.
pub fn machine_name(name: &str) -> String {
    format!("t3fleet-{name}")
}

/// A relative path is under the guest's home, as Boat's `scp` takes it.
fn absolute(path: &str) -> String {
    if path.starts_with('/') { path.to_owned() } else { format!("{HOME}/{path}") }
}

/// Whether new machines can go to instabox, for the UI: ready once the key file exists and the
/// API answers with it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub ready: bool,
    /// Where the key goes, `~`-relative.
    pub key_path: String,
    /// Why it isn't ready, with a key there.
    pub error: Option<String>,
    pub spec: &'static str,
    pub hourly: f64,
}

pub async fn status(http: reqwest::Client) -> Status {
    let key_path = format!("~/{}", key_path().strip_prefix(dirs::home_dir().unwrap_or_default()).unwrap_or(&key_path()).display());
    let (ready, error) = match Instabox::locate(http) {
        None => (false, None),
        Some(ib) => match ib.ready().await {
            Ok(()) => (true, None),
            Err(e) => (false, Some(format!("{e:#}"))),
        },
    };
    Status { ready, key_path, error, spec: SPEC, hourly: HOURLY_USD }
}

fn usage_from(v: &Value) -> Usage {
    let vcpu_secs = v["vcpuSeconds"].as_f64().unwrap_or(0.0);
    let mem_secs = v["memGiBSeconds"].as_f64().unwrap_or(0.0);
    Usage {
        dollars: (vcpu_secs * VCPU_HOUR_USD + mem_secs * GIB_HOUR_USD) / 3600.0,
        seconds: v["runningSeconds"].as_u64().unwrap_or(0),
    }
}

impl Instabox {
    /// With the key in `key_path()`, if there is one.
    pub fn locate(http: reqwest::Client) -> Option<Self> {
        Self::from_file(&key_path(), API, http)
    }

    pub fn from_file(path: &Path, base: &str, http: reqwest::Client) -> Option<Self> {
        let key = std::fs::read_to_string(path).ok()?.trim().to_owned();
        (!key.is_empty()).then(|| Self { base: base.trim_end_matches('/').to_owned(), key, http })
    }

    async fn send(&self, method: Method, path: &str, body: Option<Body>, timeout: Duration) -> Result<Value> {
        let started = Instant::now();
        // One per request, kept across its retries: a change is never applied twice.
        let idempotency = crate::proxy::auth::random_token();
        loop {
            let mut req = self
                .http
                .request(method.clone(), format!("{}{path}", self.base))
                .header("X-API-Key", &self.key)
                .timeout(timeout);
            if method != Method::GET {
                req = req.header("Idempotency-Key", &idempotency);
            }
            req = match &body {
                Some(Body::Json(v)) => req.json(v),
                Some(Body::Bytes(b)) => req.body(b.clone()),
                Some(Body::Confirm(id)) => req.header("X-Confirm-Delete", id),
                None => req,
            };
            // Only the route in errors: queries can hold paths, never the key.
            let route = path.split('?').next().unwrap_or(path);
            let res = req.send().await.with_context(|| format!("instabox {method} {route}"))?;
            let status = res.status();
            let retry_after = res.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok());
            let text = res.text().await.with_context(|| format!("instabox {method} {route}"))?;
            if status.is_success() {
                return Ok(if text.is_empty() { Value::Null } else { serde_json::from_str(&text)? });
            }
            let e = ApiError::new(status, &text, retry_after);
            if e.retryable && started.elapsed() < RETRY_FOR {
                tokio::time::sleep(Duration::from_secs(e.retry_after.unwrap_or(5).clamp(1, 30))).await;
                continue;
            }
            return Err(e.into());
        }
    }

    async fn get(&self, path: &str) -> Result<Value> {
        self.send(Method::GET, path, None, Duration::from_secs(30)).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        self.send(Method::POST, path, Some(Body::Json(body)), Duration::from_secs(60)).await
    }

    /// Follows an operation until it ends; fails with its error.
    async fn finish(&self, op: &Value) -> Result<Value> {
        let id = op["id"].as_str().ok_or_else(|| anyhow!("instabox gave no operation: {op}"))?;
        let started = Instant::now();
        let mut op = op.clone();
        loop {
            match op["state"].as_str() {
                Some("succeeded") => return Ok(op),
                Some("failed") => {
                    let e = &op["error"];
                    bail!(
                        "instabox {} failed: {} ({})",
                        op["type"].as_str().unwrap_or("operation"),
                        e["message"].as_str().unwrap_or("no reason given"),
                        e["code"].as_str().unwrap_or("unknown")
                    );
                }
                _ if started.elapsed() > OPERATION_TIMEOUT => bail!("instabox operation {id} did not finish"),
                _ => op = self.get(&format!("/v1/operations/{id}?wait=25s")).await?,
            }
        }
    }

    /// The key works: the API answers with it.
    pub async fn ready(&self) -> Result<()> {
        self.get("/v1/machines?limit=1").await.map(drop)
    }

    /// Returns the new machine's id once it runs. The default size, the only one on every plan.
    pub async fn create(&self, name: &str) -> Result<String> {
        let op = self.post("/v1/machines", json!({ "name": machine_name(name), "templateId": TEMPLATE })).await?;
        let id = op["machineId"].as_str().ok_or_else(|| anyhow!("instabox create gave no machine id"))?.to_owned();
        self.finish(&op).await.with_context(|| format!("creating instabox machine {id}"))?;
        Ok(id)
    }

    pub async fn info(&self, id: &str) -> Result<Sandbox> {
        sandbox(&self.get(&format!("/v1/machines/{id}")).await?)
    }

    /// `info`, `None` when instabox has no such machine.
    pub async fn find(&self, id: &str) -> Result<Option<Sandbox>> {
        match self.info(id).await {
            Ok(s) => Ok(Some(s)),
            Err(e) if api_error(&e).is_some_and(|a| a.status == StatusCode::NOT_FOUND) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn list(&self) -> Result<Listing> {
        let v = self.get("/v1/machines?limit=200").await?;
        let machines = v["machines"].as_array().ok_or_else(|| anyhow!("instabox listed no machines: {v}"))?;
        Ok(Listing {
            sandboxes: machines.iter().map(sandbox).collect::<Result<_>>()?,
            complete: v["nextCursor"].is_null(),
        })
    }

    /// Starts a stopped machine (a cold boot) or resumes a paused one; returns once it runs.
    pub async fn start(&self, id: &str) -> Result<Resume> {
        let op = self.post(&format!("/v1/machines/{id}/start"), json!({})).await?;
        self.finish(&op).await?;
        Ok(Resume::Resumed)
    }

    /// Asks it to power off; returns once instabox took the stop.
    pub async fn stop(&self, id: &str) -> Result<()> {
        self.post(&format!("/v1/machines/{id}/stop"), json!({})).await.map(drop)
    }

    /// Asks for the delete; gone already counts as done.
    pub async fn delete(&self, id: &str) -> Result<()> {
        let path = format!("/v1/machines/{id}");
        match self.send(Method::DELETE, &path, Some(Body::Confirm(id.to_owned())), Duration::from_secs(60)).await {
            Err(e) if api_error(&e).is_some_and(|a| a.status == StatusCode::NOT_FOUND) => Ok(()),
            result => result.map(drop),
        }
    }

    /// Publishes `port` on its public HTTPS URL. Publishing again keeps the URL.
    pub async fn host_public(&self, id: &str, port: u16) -> Result<String> {
        let v = self.post(&format!("/v1/machines/{id}/ports"), json!({ "port": port, "name": format!("t3fleet {port}") })).await?;
        v["url"].as_str().map(str::to_owned).ok_or_else(|| anyhow!("instabox published no url"))
    }

    /// Runs `script` with `bash -lc` as the guest user, in its home.
    pub async fn exec(&self, id: &str, script: &str, timeout_secs: u64) -> Result<ExecResult> {
        let secs = timeout_secs.min(EXEC_MAX_SECS);
        let body = json!({ "cmd": script, "timeoutSeconds": secs });
        let v = self
            .send(Method::POST, &format!("/v1/machines/{id}/exec"), Some(Body::Json(body)), Duration::from_secs(secs + 60))
            .await?;
        Ok(ExecResult {
            exit_code: v["exitCode"].as_i64().map(|c| c as i32),
            stdout: v["stdout"].as_str().unwrap_or_default().to_owned(),
            stderr: v["stderr"].as_str().unwrap_or_default().to_owned(),
        })
    }

    /// Copies a local file to `remote_path` on the machine (relative: under its home).
    pub async fn upload(&self, id: &str, local: &Path, remote_path: &str) -> Result<()> {
        let bytes = tokio::fs::read(local).await.with_context(|| format!("reading {}", local.display()))?;
        let path = format!("/v1/machines/{id}/files?parents=true&path={}", urlencoding::encode(&absolute(remote_path)));
        self.send(Method::PUT, &path, Some(Body::Bytes(bytes.into())), Duration::from_secs(1800)).await.map(drop)
    }

    pub async fn usage_since(&self, id: &str, since_unix: i64) -> Result<Usage> {
        let from = chrono::DateTime::from_timestamp(since_unix, 0).ok_or_else(|| anyhow!("bad time {since_unix}"))?;
        let from = urlencoding::encode(&from.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)).into_owned();
        Ok(usage_from(&self.get(&format!("/v1/machines/{id}/usage?from={from}")).await?))
    }
}

enum Body {
    Json(Value),
    Bytes(bytes::Bytes),
    /// A delete, confirmed by naming what it deletes.
    Confirm(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::{Path as UrlPath, Query, State};
    use axum::http::HeaderMap;
    use axum::routing::{get, post, put};
    use axum::{Json, Router};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[test]
    fn states_read_as_power_does() {
        let state = |v: Value| sandbox(&v).unwrap().state;
        assert_eq!(state(json!({"id": "m_1", "state": "running", "runtime": {"ready": true}})), "running");
        assert_eq!(state(json!({"id": "m_1", "state": "running", "runtime": {"ready": false}})), "starting");
        assert_eq!(state(json!({"id": "m_1", "state": "suspended"})), "stopped");
        assert_eq!(state(json!({"id": "m_1", "state": "suspending"})), "stopping");
        assert_eq!(state(json!({"id": "m_1", "state": "resuming"})), "starting");
        assert_eq!(state(json!({"id": "m_1", "state": "error"})), "error");
        let stopped = sandbox(&json!({"id": "m_1", "state": "stopped", "updatedAt": "2026-12-26T10:00:00Z"})).unwrap();
        assert_eq!(stopped.stopped_at, Some("2026-12-26T10:00:00Z".parse().unwrap()));
        assert_eq!(stopped.trial_deadline(), None);
        let running = sandbox(&json!({"id": "m_1", "state": "running", "updatedAt": "2026-12-26T10:00:00Z"})).unwrap();
        assert_eq!(running.stopped_at, None);
    }

    #[test]
    fn usage_is_priced_from_its_vcpu_and_memory_seconds() {
        // One hour of the 4 vCPU / 8 GiB size.
        let u = usage_from(&json!({"runningSeconds": 3600, "vcpuSeconds": 14400, "memGiBSeconds": 28800.0}));
        assert_eq!(u.seconds, 3600);
        assert!((u.dollars - HOURLY_USD).abs() < 1e-9, "{}", u.dollars);
        assert!((HOURLY_USD - 0.034).abs() < 1e-9);
    }

    #[test]
    fn paths_are_under_the_guest_home_unless_absolute() {
        assert_eq!(absolute("a/b.txt"), "/data/home/a/b.txt");
        assert_eq!(absolute("/tmp/x"), "/tmp/x");
    }

    #[derive(Default)]
    struct Seen {
        keys: Vec<String>,
        confirm: Option<String>,
        uploaded: Option<(String, Vec<u8>)>,
        exec_tries: u32,
    }

    type Shared = Arc<Mutex<Seen>>;

    fn seen_key(s: &Shared, h: &HeaderMap) {
        s.lock().unwrap().keys.push(h.get("x-api-key").unwrap().to_str().unwrap().to_owned());
    }

    async fn mock() -> (Instabox, Shared, tempdir::Dir) {
        let seen: Shared = Arc::default();
        let app = Router::new()
            .route(
                "/v1/machines",
                post(|State(s): State<Shared>, h: HeaderMap, Json(body): Json<Value>| async move {
                    seen_key(&s, &h);
                    assert!(h.contains_key("idempotency-key"));
                    assert_eq!(body["templateId"], "agent-browser");
                    assert_eq!(body["name"], "t3fleet-smoke");
                    Json(json!({"id": "op_1", "machineId": "m_new", "type": "create", "state": "queued"}))
                }),
            )
            .route(
                "/v1/operations/{id}",
                get(|State(s): State<Shared>, h: HeaderMap| async move {
                    seen_key(&s, &h);
                    Json(json!({"id": "op_1", "machineId": "m_new", "type": "create", "state": "succeeded"}))
                }),
            )
            .route(
                "/v1/machines/{id}",
                get(|UrlPath(id): UrlPath<String>| async move {
                    if id == "m_gone" {
                        return (StatusCode::NOT_FOUND, Json(json!({"error": {"code": "not_found", "message": "no such machine"}})));
                    }
                    (StatusCode::OK, Json(json!({"id": id, "state": "running", "runtime": {"ready": true}})))
                })
                .delete(|State(s): State<Shared>, h: HeaderMap| async move {
                    s.lock().unwrap().confirm = h.get("x-confirm-delete").map(|v| v.to_str().unwrap().to_owned());
                    (StatusCode::ACCEPTED, Json(json!({"id": "op_2", "type": "delete", "state": "queued"})))
                }),
            )
            .route(
                "/v1/machines/{id}/exec",
                post(|State(s): State<Shared>, Json(body): Json<Value>| async move {
                    let tries = {
                        let mut s = s.lock().unwrap();
                        s.exec_tries += 1;
                        s.exec_tries
                    };
                    // Booting: retryable, as the API answers right after a start.
                    if tries == 1 {
                        return (
                            StatusCode::SERVICE_UNAVAILABLE,
                            [("retry-after", "1")],
                            Json(json!({"error": {"code": "host_unavailable", "message": "booting", "retryable": true}})),
                        );
                    }
                    assert_eq!(body["timeoutSeconds"], 600, "capped at the API's longest");
                    (StatusCode::OK, [("retry-after", "0")], Json(json!({"stdout": body["cmd"], "stderr": "", "exitCode": 3})))
                }),
            )
            .route(
                "/v1/machines/{id}/files",
                put(|State(s): State<Shared>, Query(q): Query<HashMap<String, String>>, body: bytes::Bytes| async move {
                    assert_eq!(q.get("parents").map(String::as_str), Some("true"));
                    s.lock().unwrap().uploaded = Some((q["path"].clone(), body.to_vec()));
                    (StatusCode::CREATED, Json(json!({"created": true})))
                }),
            )
            .with_state(seen.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempdir::Dir::new("instabox-key");
        let key = dir.0.join("key");
        std::fs::write(&key, "ibk_test\n").unwrap();
        (Instabox::from_file(&key, &base, reqwest::Client::new()).unwrap(), seen, dir)
    }

    mod tempdir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new(name: &str) -> Self {
                let p = std::env::temp_dir().join(format!("t3fleet-{name}-{}-{}", std::process::id(), crate::proxy::auth::random_token()));
                std::fs::create_dir_all(&p).unwrap();
                Self(p)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    #[tokio::test]
    async fn talks_to_the_api_with_the_key_in_a_header() {
        let (ib, seen, _dir) = mock().await;
        assert_eq!(ib.create("smoke").await.unwrap(), "m_new");
        assert_eq!(ib.find("m_gone").await.unwrap(), None);
        assert_eq!(ib.info("m_new").await.unwrap().state, "running");
        let r = ib.exec("m_new", "echo hi", 3600).await.unwrap();
        assert_eq!((r.exit_code, r.stdout.as_str()), (Some(3), "echo hi"));
        ib.delete("m_new").await.unwrap();
        let local = _dir.0.join("f");
        std::fs::write(&local, b"secret").unwrap();
        ib.upload("m_new", &local, ".config/x").await.unwrap();
        let s = seen.lock().unwrap();
        assert!(!s.keys.is_empty() && s.keys.iter().all(|k| k == "ibk_test"));
        assert_eq!(s.confirm.as_deref(), Some("m_new"));
        assert_eq!(s.exec_tries, 2, "a retryable refusal is retried");
        assert_eq!(s.uploaded, Some(("/data/home/.config/x".to_owned(), b"secret".to_vec())));
        assert!(!format!("{ib:?}").contains("ibk_"), "the key never reaches a log");
    }

    #[test]
    fn refusals_read_plainly() {
        let e = ApiError::new(StatusCode::CONFLICT, r#"{"error":{"code":"machine_cooldown","message":"cooling down."}}"#, None);
        assert_eq!(e.to_string(), "instabox: cooling down (machine_cooldown)");
        assert_eq!(ApiError::new(StatusCode::BAD_GATEWAY, "<html>", None).code, "http_error");
    }
}
