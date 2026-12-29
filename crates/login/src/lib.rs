//! Signing in to Google. The window follows Aeri (GPL-3.0), src/login.rs at 730d6a0.
//!
//! Google's own page opens in the system's web view, in a process of its own that ends with
//! the sign-in: that gives all its memory back, and two window libraries never meet in one
//! process. The session is kept in the system's keyring, never in a file.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::Context;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebContext, WebViewBuilder};
use ytm::Session;

/// The argument that makes the program only show the sign-in window. The page's profile
/// folder follows it.
pub const FLAG: &str = "--sign-in-window";
const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const HOME: &str = "https://music.youtube.com/";
/// Only a signed-in session has this cookie.
const KEY_COOKIE: &str = "SAPISID";
const SERVICE: &str = "lyrivo";
const ENTRY: &str = "google session";

/// Shows the window and waits for it. `None`: closed without signing in. The answer goes
/// to `YouTube::sign_in`.
pub fn ask(cache: &Path) -> anyhow::Result<Option<String>> {
    let profile = cache.join("sign-in");
    forget(&profile);
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg(FLAG).arg(&profile).stdin(Stdio::null()).stdout(Stdio::piped());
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

/// The sign-in window's process. Its only output is one line for `ask`, through a pipe.
pub fn window(profile: PathBuf) -> anyhow::Result<()> {
    let mut events = EventLoopBuilder::<()>::with_user_event().build();
    let window = WindowBuilder::new().with_title("Sign in with Google").with_inner_size(tao::dpi::LogicalSize::new(480.0, 720.0)).build(&events)?;
    let arrived = events.create_proxy();
    let mut context = WebContext::new(Some(profile));
    let builder = WebViewBuilder::new_with_web_context(&mut context).with_url(START).with_on_page_load_handler(move |event, url| {
        if matches!(event, PageLoadEvent::Finished) && url.starts_with(HOME) {
            let _ = arrived.send_event(());
        }
    });
    // WebKit's own user agent names no browser, and YouTube Music then shows a page about
    // unsupported ones. The store is one that forgets, as there is no profile folder here.
    #[cfg(target_os = "macos")]
    let builder = builder.with_incognito(true).with_user_agent(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    );
    // Google ties a sign-in made in Edge's web view to a key that never leaves it, and the
    // session taken out of it would then end within hours.
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,DeviceBoundSessions,EnableBoundSessionCredentials")
    };
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().context("the window has no box")?)?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;

    let mut answer = "closed".to_owned();
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            // The page can also open signed out; then the window stays.
            Event::UserEvent(()) => {
                if let Ok(cookies) = cookies(&view)
                    && cookies.iter().any(|c| c.name() == KEY_COOKIE)
                {
                    let all: Vec<String> = cookies.iter().map(|c| format!("{}={}", c.name(), c.value())).collect();
                    answer = format!("cookie {}", all.join("; "));
                    *flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
    drop(view);
    println!("{answer}");
    Ok(())
}

/// The cookies the browser would send to YouTube Music.
#[cfg(not(target_os = "macos"))]
fn cookies(view: &wry::WebView) -> wry::Result<Vec<wry::cookie::Cookie<'static>>> {
    view.cookies_for_url(HOME)
}

/// On macOS `cookies_for_url` leaves out those set for all of youtube.com, Google's among them.
#[cfg(target_os = "macos")]
fn cookies(view: &wry::WebView) -> wry::Result<Vec<wry::cookie::Cookie<'static>>> {
    const HOST: &str = "music.youtube.com";
    let ours = |domain: &str| {
        let domain = domain.trim_start_matches('.');
        HOST == domain || HOST.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
    };
    Ok(view.cookies()?.into_iter().filter(|c| c.domain().is_some_and(ours)).collect())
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
