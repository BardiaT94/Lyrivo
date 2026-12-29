//! Signing in to Google, and keeping the session.
//!
//! Google's own page opens in the system's web view, in the program `lyrivo-sign-in`, which
//! lies beside this one. The session is kept in the system's keyring, never in a file.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::Context;
use ytm::Session;

const PROGRAM: &str = "lyrivo-sign-in";
const SERVICE: &str = "lyrivo";
const ENTRY: &str = "google session";

fn program() -> anyhow::Result<PathBuf> {
    let file = std::env::current_exe()?.with_file_name(format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX));
    anyhow::ensure!(file.exists(), "{PROGRAM} is missing beside this program");
    Ok(file)
}

/// Shows the window and waits for it. `None`: closed without signing in. The answer goes
/// to `YouTube::sign_in`.
pub fn ask(cache: &Path) -> anyhow::Result<Option<String>> {
    let profile = cache.join("sign-in");
    forget(&profile);
    let mut cmd = Command::new(program()?);
    cmd.arg(&profile).stdin(Stdio::null()).stdout(Stdio::piped());
    // The web view's own messages can quote addresses and cookies.
    cmd.stderr(Stdio::null());
    // WebKitGTK stays blank with NVIDIA's driver on many cards unless told this.
    if Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        cmd.env("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    let out = cmd.output().context("the sign-in window did not open")?;
    forget(&profile);
    let said = String::from_utf8_lossy(&out.stdout);
    let line = said.lines().last().unwrap_or_default();
    if let Some(cookie) = line.strip_prefix("cookie ") {
        return Ok(Some(cookie.to_owned()));
    }
    anyhow::ensure!(line == "closed", "the sign-in window failed ({})", out.status);
    Ok(None)
}

fn forget(profile: &Path) {
    if let Err(e) = std::fs::remove_dir_all(profile)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("could not delete the sign-in window's profile: {e}");
    }
}

/// Windows takes 2560 bytes in one entry at most, and a session has about 3000: there it is
/// kept in several.
const PART: usize = if cfg!(windows) { 2400 } else { usize::MAX };
/// More parts than any session needs.
const PARTS: usize = 16;

/// One entry for each account, and for each part of its session after the first. The first
/// account's has no id behind it.
fn entry(account: &str, part: usize) -> anyhow::Result<keyring::Entry> {
    // Tests keep out of the real entries.
    let name = if cfg!(test) { "test" } else { ENTRY };
    let part = if part == 0 { String::new() } else { format!(" part {}", part + 1) };
    Ok(keyring::Entry::new(SERVICE, format!("{}{part}", format!("{name} {account}").trim_end()).as_str())?)
}

fn read(account: &str, part: usize) -> anyhow::Result<Option<Vec<u8>>> {
    match entry(account, part)?.get_secret() {
        Ok(s) => Ok(Some(s)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("the system keyring did not answer"),
    }
}

pub fn load(account: &str) -> anyhow::Result<Option<Session>> {
    let Some(mut all) = read(account, 0)? else { return Ok(None) };
    // A part that is full has another one after it.
    let mut last = all.len();
    for part in 1..PARTS {
        if last < PART {
            break;
        }
        let Some(more) = read(account, part)? else { break };
        last = more.len();
        all.extend(more);
    }
    Ok(serde_json::from_slice(&all).ok())
}

pub fn save(account: &str, session: &Session) -> anyhow::Result<()> {
    let all = serde_json::to_vec(session)?;
    let parts: Vec<&[u8]> = all.chunks(PART).collect();
    anyhow::ensure!(parts.len() < PARTS, "the session is too large for the keyring");
    for (k, part) in parts.iter().enumerate() {
        entry(account, k)?.set_secret(part).context("the system keyring did not take the session")?;
    }
    // Where the last part is full, an empty one says that nothing follows.
    if parts.last().is_some_and(|p| p.len() == PART) {
        entry(account, parts.len())?.set_secret(b" ")?;
    }
    Ok(())
}

pub fn delete(account: &str) -> anyhow::Result<()> {
    for part in 0..if PART == usize::MAX { 1 } else { PARTS } {
        match entry(account, part)?.delete_credential() {
            Ok(()) => {}
            Err(keyring::Error::NoEntry) => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a desktop's keyring: `cargo test -p login -- --ignored`.
    #[test]
    #[ignore = "writes to the system keyring"]
    fn a_session_survives_the_keyring() {
        let json = r#"{"cookie":"SAPISID=made-up","index":0,"page_id":null,"visitor":null}"#;
        let session: Session = serde_json::from_str(json).unwrap();
        save("2", &session).unwrap();
        let (back, other) = (load("2").unwrap(), load("").unwrap());
        delete("2").unwrap();
        assert!(back == Some(session) && other.is_none());
        assert!(load("2").unwrap().is_none());
    }
}
