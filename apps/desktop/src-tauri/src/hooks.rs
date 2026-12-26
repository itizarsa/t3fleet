//! User hooks: executables in `~/.config/t3fleet/hooks/`, named after the event, run on this
//! computer like git hooks. They get the machine in `T3FLEET_*` variables and act on it with
//! `$T3FLEET exec|put <machine> ...` (see `cli`). Output goes to `~/Library/Logs/t3fleet/hooks.log`.
//!
//! - `post-create`: the machine runs T3 and is added to T3 Code. Set it up here.
//! - `post-wake`: after each resume from sleep.
//! - `pre-delete`: before the sandbox is deleted. Its failure doesn't stop the delete.

use crate::process::command;
use crate::store::Machine;
use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug)]
pub enum Event {
    PostCreate,
    PostWake,
    PreDelete,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Self::PostCreate => "post-create",
            Self::PostWake => "post-wake",
            Self::PreDelete => "pre-delete",
        }
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub fn dir() -> PathBuf {
    home().join(".config/t3fleet/hooks")
}

fn log_path() -> PathBuf {
    home().join("Library/Logs/t3fleet/hooks.log")
}

/// Runs the event's hook for `machine`, if there is one. Fails on a nonzero exit, with the end
/// of its output.
pub async fn run(event: Event, machine: &Machine) -> Result<()> {
    let hook = dir().join(event.name());
    if !hook.is_file() {
        return Ok(());
    }
    let log = log_path();
    if let Some(parent) = log.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out = std::fs::OpenOptions::new().create(true).append(true).open(&log)?;
    use std::io::Write;
    writeln!(&out, "\n== {} {} {}", chrono::Local::now().to_rfc3339(), event.name(), machine.name)?;
    let exe = std::env::current_exe().context("locating t3fleet")?;
    let mut child = command(&hook)
        .env("T3FLEET", &exe)
        .env("T3FLEET_EVENT", event.name())
        .env("T3FLEET_MACHINE", &machine.name)
        .env("T3FLEET_MACHINE_ID", &machine.id)
        .env("T3FLEET_PROVIDER", machine.provider.as_str())
        .env("T3FLEET_SANDBOX", &machine.sandbox_id)
        .env("T3FLEET_ENVIRONMENT_ID", &machine.environment_id)
        .env("T3FLEET_LOCAL_URL", format!("http://localhost:{}", machine.local_port))
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("running {}", hook.display()))?;
    let status = match tokio::time::timeout(TIMEOUT, child.wait()).await {
        Ok(status) => status?,
        Err(_) => bail!("{} hook ran over {} minutes; see {}", event.name(), TIMEOUT.as_secs() / 60, log.display()),
    };
    if !status.success() {
        bail!("{} hook failed ({status}); see {}", event.name(), log.display());
    }
    Ok(())
}
