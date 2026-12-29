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

fn entry() -> anyhow::Result<keyring::Entry> {
    // Tests keep out of the real entry.
    Ok(keyring::Entry::new(SERVICE, if cfg!(test) { "test" } else { ENTRY })?)
}

pub fn load() -> anyhow::Result<Option<Session>> {
    match entry()?.get_password() {
        Ok(s) => Ok(serde_json::from_str(&s).ok()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("the system keyring did not answer"),
    }
}

pub fn save(session: &Session) -> anyhow::Result<()> {
    entry()?.set_password(&serde_json::to_string(session)?).context("the system keyring did not take the session")
}

pub fn delete() -> anyhow::Result<()> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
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
        save(&session).unwrap();
        let back = load().unwrap();
        delete().unwrap();
        assert!(back == Some(session));
        assert!(load().unwrap().is_none());
    }
}
