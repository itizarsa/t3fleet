//! Who hosts a machine: Boat (its CLI, `boat`) or instabox (its REST API, `instabox`). Each
//! machine names its own; everything that acts on a machine goes through here.

use crate::boat::{Attached, Boat, ExecResult, Forward, Listing, Resume, Sandbox, Usage};
use crate::instabox::Instabox;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Boat,
    Instabox,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Boat => "boat",
            Self::Instabox => "instabox",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Boat => "Boat",
            Self::Instabox => "instabox",
        }
    }

    /// What deletes a machine by hand, for a delete the app can't confirm.
    pub fn delete_command(self) -> &'static str {
        match self {
            Self::Boat => "boat delete",
            Self::Instabox => "instabox rm",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Provider {
    Boat(Boat),
    Instabox(Instabox),
}

/// What instabox machines don't do yet: a background job followed from here, a port forwarded.
fn unsupported<T>(what: &str) -> Result<T> {
    bail!("{what} isn't available on instabox machines yet")
}

impl Provider {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Boat(_) => Kind::Boat,
            Self::Instabox(_) => Kind::Instabox,
        }
    }

    /// The new sandbox's id. `snapshot`: Boat's saved snapshot its disk starts from.
    pub async fn create(&self, name: &str, size: &str, snapshot: Option<&str>) -> Result<String> {
        match self {
            Self::Boat(b) => b.create(&crate::machine::provision::sandbox_name(name), size, snapshot).await,
            Self::Instabox(i) => i.create(name).await,
        }
    }

    pub async fn info(&self, id: &str) -> Result<Sandbox> {
        match self {
            Self::Boat(b) => b.info(id).await,
            Self::Instabox(i) => i.info(id).await,
        }
    }

    pub async fn find(&self, id: &str) -> Result<Option<Sandbox>> {
        match self {
            Self::Boat(b) => b.find(id).await,
            Self::Instabox(i) => i.find(id).await,
        }
    }

    pub async fn list(&self) -> Result<Listing> {
        match self {
            Self::Boat(b) => b.list().await,
            Self::Instabox(i) => i.list().await,
        }
    }

    /// Brings a stopped machine back. Boat resumes onto `size`; instabox starts it (or resumes a
    /// paused one) at its own size.
    pub async fn resume(&self, id: &str, size: &str) -> Result<Resume> {
        match self {
            Self::Boat(b) => b.resume(id, size).await,
            Self::Instabox(i) => i.start(id).await,
        }
    }

    pub async fn stop(&self, id: &str) -> Result<()> {
        match self {
            Self::Boat(b) => b.stop(id).await,
            Self::Instabox(i) => i.stop(id).await,
        }
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        match self {
            Self::Boat(b) => b.delete(id).await,
            Self::Instabox(i) => i.delete(id).await,
        }
    }

    /// Saves Boat's snapshot of a stopped sandbox. instabox keeps a stopped machine's disks until
    /// it is deleted: nothing to save.
    pub async fn save_snapshot(&self, id: &str, name: &str) -> Result<()> {
        match self {
            Self::Boat(b) => b.save_snapshot(id, name).await,
            Self::Instabox(_) => Ok(()),
        }
    }

    /// Boat's trial lifetime; instabox sets none.
    pub async fn extend_trial(&self, id: &str) -> Result<()> {
        match self {
            Self::Boat(b) => b.extend_trial(id).await,
            Self::Instabox(_) => Ok(()),
        }
    }

    pub async fn host_public(&self, id: &str, port: u16) -> Result<String> {
        match self {
            Self::Boat(b) => b.host_public(id, port).await,
            Self::Instabox(i) => i.host_public(id, port).await,
        }
    }

    pub async fn exec(&self, id: &str, script: &str, timeout_secs: u64) -> Result<ExecResult> {
        match self {
            Self::Boat(b) => b.exec(id, script, timeout_secs).await,
            Self::Instabox(i) => i.exec(id, script, timeout_secs).await,
        }
    }

    /// Runs `script` and fails unless it exits 0. Returns stdout.
    pub async fn exec_ok(&self, id: &str, script: &str, timeout_secs: u64) -> Result<String> {
        match self {
            Self::Boat(b) => b.exec_ok(id, script, timeout_secs).await,
            Self::Instabox(i) => {
                let r = i.exec(id, script, timeout_secs).await?;
                if r.exit_code != Some(0) {
                    let detail = if r.stderr.trim().is_empty() { r.stdout.trim() } else { r.stderr.trim() };
                    bail!("command on the machine failed ({:?}): {detail}", r.exit_code);
                }
                Ok(r.stdout)
            }
        }
    }

    pub async fn exec_detached(&self, id: &str, script: &str) -> Result<u64> {
        match self {
            Self::Boat(b) => b.exec_detached(id, script).await,
            Self::Instabox(_) => unsupported("A sign-in run from t3fleet"),
        }
    }

    pub fn attach(&self, id: &str, pid: u64) -> Result<Attached> {
        match self {
            Self::Boat(b) => b.attach(id, pid),
            Self::Instabox(_) => unsupported("A sign-in run from t3fleet"),
        }
    }

    pub async fn kill(&self, id: &str, pid: u64) -> Result<()> {
        match self {
            Self::Boat(b) => b.kill(id, pid).await,
            Self::Instabox(_) => unsupported("A sign-in run from t3fleet"),
        }
    }

    pub async fn forward(&self, id: &str, port: u16) -> Result<Forward> {
        match self {
            Self::Boat(b) => b.forward(id, port).await,
            Self::Instabox(_) => unsupported("Forwarding a sign-in's callback"),
        }
    }

    pub async fn upload(&self, id: &str, local: &Path, remote_path: &str) -> Result<()> {
        match self {
            Self::Boat(b) => b.upload(id, local, remote_path).await,
            Self::Instabox(i) => i.upload(id, local, remote_path).await,
        }
    }

    pub async fn usage_since(&self, id: &str, since_unix: i64) -> Result<Usage> {
        match self {
            Self::Boat(b) => b.usage_since(id, since_unix).await,
            Self::Instabox(i) => i.usage_since(id, since_unix).await,
        }
    }
}
