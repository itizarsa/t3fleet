//! The app binary as a command line, for hooks and scripts. It asks the running app, which
//! wakes the machine and reaches it through its provider:
//!
//!   t3fleet exec <machine> [--timeout <secs>] [-- <command>...]   # no command: script on stdin
//!   t3fleet put <machine> <remote-path> [--mode <octal>]         # contents on stdin
//!   t3fleet list

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

/// Runs a command line given in `args` (without the program name). `None` when they aren't
/// one, so the app starts as usual.
pub fn main(args: &[String]) -> Option<i32> {
    let command = args.first()?.as_str();
    if !matches!(command, "exec" | "put" | "list" | "help" | "--help") {
        return None;
    }
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    Some(match runtime.block_on(run(command, &args[1..])) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("t3fleet: {e:#}");
            1
        }
    })
}

#[derive(Serialize, Deserialize)]
pub struct ExecRequest {
    pub machine: String,
    pub script: String,
    pub timeout: u64,
}

#[derive(Serialize, Deserialize)]
pub struct ExecResponse {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Serialize, Deserialize)]
pub struct PutRequest {
    pub machine: String,
    pub path: String,
    /// Base64.
    pub content: String,
    pub mode: String,
}

const USAGE: &str = "usage:
  t3fleet exec <machine> [--timeout <secs>] [-- <command>...]   (no command: script on stdin)
  t3fleet put <machine> <remote-path> [--mode <octal>]          (contents on stdin)
  t3fleet list";

async fn run(command: &str, args: &[String]) -> Result<i32> {
    match command {
        "exec" => {
            let (machine, rest) = args.split_first().ok_or_else(|| anyhow!(USAGE))?;
            let (flags, cmd) = match rest.iter().position(|a| a == "--") {
                Some(i) => (&rest[..i], &rest[i + 1..]),
                None => (rest, &[][..]),
            };
            let timeout = flag(flags, "--timeout")?.map(|t| t.parse()).transpose().context("--timeout")?.unwrap_or(600);
            let script = if cmd.is_empty() { stdin()? } else { cmd.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" ") };
            let r: ExecResponse = post("exec", &ExecRequest { machine: machine.clone(), script, timeout }).await?;
            std::io::stdout().write_all(r.stdout.as_bytes())?;
            std::io::stderr().write_all(r.stderr.as_bytes())?;
            Ok(r.exit_code.unwrap_or(1))
        }
        "put" => {
            let [machine, path, flags @ ..] = args else { bail!(USAGE) };
            let mode = flag(flags, "--mode")?.unwrap_or("600").to_owned();
            let content = base64::engine::general_purpose::STANDARD.encode(stdin_bytes()?);
            let _: serde_json::Value = post("put", &PutRequest { machine: machine.clone(), path: path.clone(), content, mode }).await?;
            Ok(0)
        }
        "list" => {
            let v: serde_json::Value = post("list", &serde_json::json!({})).await?;
            for m in v.as_array().into_iter().flatten() {
                println!("{}\t{}\t{}", m["name"].as_str().unwrap_or(""), m["state"].as_str().unwrap_or(""), m["id"].as_str().unwrap_or(""));
            }
            Ok(0)
        }
        _ => {
            println!("{USAGE}");
            Ok(0)
        }
    }
}

fn flag<'a>(flags: &'a [String], name: &str) -> Result<Option<&'a str>> {
    match flags.iter().position(|f| f == name) {
        Some(i) => flags.get(i + 1).map(|v| Some(v.as_str())).ok_or_else(|| anyhow!("{name} needs a value")),
        None => Ok(None),
    }
}

fn stdin_bytes() -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf)?;
    Ok(buf)
}

fn stdin() -> Result<String> {
    String::from_utf8(stdin_bytes()?).context("script on stdin isn't UTF-8")
}

fn shell_quote(arg: &str) -> String {
    if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c)) {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

async fn post<T: Serialize, R: for<'de> Deserialize<'de>>(path: &str, body: &T) -> Result<R> {
    let url = format!("http://127.0.0.1:{}/cli/{path}", crate::mcp::MCP_PORT);
    let res = reqwest::Client::new().post(&url).json(body).send().await.context("t3fleet isn't running")?;
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        bail!("{}", text.trim());
    }
    Ok(serde_json::from_str(&text)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_what_needs_it() {
        assert_eq!(shell_quote("ls"), "ls");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn other_arguments_start_the_app() {
        assert_eq!(main(&[]), None);
        assert_eq!(main(&["-psn_0_123".into()]), None);
    }
}
