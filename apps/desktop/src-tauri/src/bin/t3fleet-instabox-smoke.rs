//! Smoke test of the instabox provider against the real API, with the key in
//! `~/.config/t3fleet/instabox-api-key`. Creates `t3fleet-smoke`, provisions it, checks T3 on its
//! public URL, exec and upload, sleeps it through its watchdog (a poweroff from inside), starts it
//! again, and deletes it, failed or not. Refuses to run while the account has any machine: the
//! free plan allows one, and others are not this test's to touch.

use anyhow::{bail, Context, Result};
use std::time::{Duration, Instant};
use t3fleet_lib::instabox::Instabox;
use t3fleet_lib::machine::provision;
use t3fleet_lib::provider::Provider;
use t3fleet_lib::store::Machine;

const NAME: &str = "smoke";

fn log(started: Instant, msg: impl AsRef<str>) {
    println!("[{:>6.1}s] {}", started.elapsed().as_secs_f64(), msg.as_ref());
}

#[tokio::main]
async fn main() -> Result<()> {
    let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build()?;
    let ib = Instabox::locate(http.clone()).context("no instabox API key")?;
    let p = Provider::Instabox(ib);
    let before = p.list().await?;
    if !before.sandboxes.is_empty() {
        bail!("the account has machines already; this test only runs on an empty one");
    }
    let version = std::env::var("T3_VERSION").unwrap_or_else(|_| "0.1.18".into());
    let started = Instant::now();
    let created = std::sync::Mutex::new(None::<String>);
    let result = run(&p, &http, &version, started, &created).await;
    if let Err(e) = &result {
        log(started, format!("FAILED: {e:#}"));
    }
    // Deleted whatever happened, and confirmed gone.
    let id = created.lock().unwrap().clone();
    let leftover = p.list().await.map(|l| l.sandboxes.into_iter().map(|s| s.id).collect::<Vec<_>>());
    let ids: Vec<String> = id.into_iter().chain(leftover.unwrap_or_default()).collect();
    for id in &ids {
        log(started, format!("deleting {id}"));
        if let Err(e) = p.delete(id).await {
            log(started, format!("delete {id}: {e:#}"));
        }
    }
    for _ in 0..60 {
        let left = p.list().await?.sandboxes;
        if left.is_empty() {
            log(started, "machines left: none");
            return result;
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    bail!("machines still listed after delete: delete them by hand")
}

async fn run(p: &Provider, http: &reqwest::Client, version: &str, started: Instant, created: &std::sync::Mutex<Option<String>>) -> Result<()> {
    log(started, format!("creating and provisioning (T3 {version})"));
    let m: Machine = provision::create(
        p,
        NAME,
        provision::INSTABOX_SIZE,
        version,
        0,
        |id| {
            *created.lock().unwrap() = Some(id.to_owned());
            log(started, format!("created {id}"));
        },
        |step| log(started, step),
    )
    .await?;
    let id = m.sandbox_id.clone();
    log(started, format!("provisioned: t3 {} watchdog {}", m.upstream_url, m.watchdog_url));

    let t = Instant::now();
    wait_t3(http, &m, Duration::from_secs(120)).await?;
    log(started, format!("T3 answers on its public URL ({:.1}s)", t.elapsed().as_secs_f64()));

    let r = p.exec(&id, "echo hello from $(hostname) as $(id -un) in $PWD", 60).await?;
    log(started, format!("exec: exit {:?}: {}", r.exit_code, r.stdout.trim()));
    let local = std::env::temp_dir().join(format!("t3fleet-smoke-{}", std::process::id()));
    std::fs::write(&local, "uploaded ok\n")?;
    let up = p.upload(&id, &local, ".t3fleet-smoke/file.txt").await;
    let _ = std::fs::remove_file(&local);
    up?;
    let cat = p.exec_ok(&id, "cat ~/.t3fleet-smoke/file.txt", 60).await?;
    log(started, format!("upload: {}", cat.trim()));
    let services = p.exec(&id, "systemctl --user is-active t3code.service t3fleet-watchdog.service; loginctl show-user $(id -un) -p Linger", 60).await?;
    log(started, format!("services: {}", services.stdout.split_whitespace().collect::<Vec<_>>().join(" ")));

    // The watchdog's own sleep, as "Sleep now" starts it: a drain, no ack, then its poweroff.
    let status = watchdog(http, &m, reqwest::Method::POST, "/drain").await?;
    log(started, format!("drain asked: phase {}", status["phase"]));
    let t = Instant::now();
    loop {
        let sb = p.info(&id).await?;
        if sb.state == "stopped" {
            log(started, format!("stopped by its watchdog ({:.1}s after the drain), stoppedAt {:?}", t.elapsed().as_secs_f64(), sb.stopped_at));
            break;
        }
        if t.elapsed() > Duration::from_secs(300) {
            bail!("the watchdog did not stop it");
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    let offline = http.get(format!("{}/.well-known/t3/environment", m.upstream_url)).timeout(Duration::from_secs(10)).send().await;
    log(started, format!("public URL while stopped: {:?}", offline.map(|r| r.status())));
    // Stays stopped (the stop time doesn't move on its own).
    tokio::time::sleep(Duration::from_secs(20)).await;
    log(started, format!("still: {:?}", p.info(&id).await?));

    let t = Instant::now();
    p.resume(&id, provision::INSTABOX_SIZE).await?;
    log(started, format!("start done ({:.1}s)", t.elapsed().as_secs_f64()));
    wait_t3(http, &m, Duration::from_secs(180)).await?;
    log(started, format!("T3 answers again after the cold start ({:.1}s from start)", t.elapsed().as_secs_f64()));
    let status = watchdog(http, &m, reqwest::Method::GET, "/status").await?;
    log(started, format!("watchdog back: phase {}", status["phase"]));
    let url = p.host_public(&id, 3773).await?;
    log(started, format!("republished keeps the URL: {}", url == m.upstream_url));
    Ok(())
}

async fn wait_t3(http: &reqwest::Client, m: &Machine, limit: Duration) -> Result<()> {
    let t = Instant::now();
    loop {
        let res = http.get(format!("{}/.well-known/t3/environment", m.upstream_url)).timeout(Duration::from_secs(10)).send().await;
        if let Ok(res) = res
            && res.status().is_success()
            && let Ok(v) = res.json::<serde_json::Value>().await
            && v["environmentId"].as_str() == Some(&m.environment_id)
        {
            return Ok(());
        }
        if t.elapsed() > limit {
            bail!("T3 did not answer on {}", m.upstream_url);
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn watchdog(http: &reqwest::Client, m: &Machine, method: reqwest::Method, path: &str) -> Result<serde_json::Value> {
    let res = http
        .request(method, format!("{}{path}", m.watchdog_url))
        .bearer_auth(&m.watchdog_secret)
        .timeout(Duration::from_secs(20))
        .send()
        .await?;
    let status = res.status();
    let v: serde_json::Value = res.json().await.unwrap_or_default();
    if !status.is_success() {
        bail!("watchdog {path}: {status} {v}");
    }
    Ok(v)
}
