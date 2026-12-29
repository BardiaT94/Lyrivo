//! The sign-in window. It follows Aeri (GPL-3.0), src/login.rs at 730d6a0.
//!
//! A program of its own, which `login::ask` starts: it ends with the sign-in, which gives
//! all its memory back; two window libraries never meet in one process; and Lyrivo starts
//! without loading a web browser.

// Without it Windows opens a terminal beside the page.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

#[cfg(target_os = "linux")]
use anyhow::Context;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebContext, WebViewBuilder};

const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const HOME: &str = "https://music.youtube.com/";
/// Only a signed-in session has this cookie.
const KEY_COOKIE: &str = "SAPISID";

/// The only argument is the folder for the page's profile.
fn main() -> std::process::ExitCode {
    let Some(profile) = std::env::args_os().nth(1) else {
        eprintln!("Lyrivo starts this program itself, to sign in.");
        return std::process::ExitCode::FAILURE;
    };
    window(profile.into()).map_or(std::process::ExitCode::FAILURE, |()| std::process::ExitCode::SUCCESS)
}

/// Its only output is one line for `ask`, through a pipe.
fn window(profile: PathBuf) -> anyhow::Result<()> {
    let mut events = EventLoopBuilder::<()>::with_user_event().build();
    let window = WindowBuilder::new().with_title("Sign in with Google").with_inner_size(tao::dpi::LogicalSize::new(480.0, 720.0)).build(&events)?;
    #[cfg(target_os = "macos")]
    let _menu = edit_menu();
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

/// macOS hands Copy and Paste to a web page only through the program's Edit menu: without it
/// nobody could paste a password.
#[cfg(target_os = "macos")]
fn edit_menu() -> Option<muda::Menu> {
    use muda::{Menu, PredefinedMenuItem as Item, Submenu};
    // The first menu always has the program's name.
    let app = Submenu::with_items("", true, &[&Item::close_window(None)]).ok()?;
    let edit = [Item::undo(None), Item::redo(None), Item::separator(), Item::cut(None), Item::copy(None), Item::paste(None), Item::select_all(None)];
    let edit = Submenu::with_items("Edit", true, &edit.each_ref().map(|i| i as &dyn muda::IsMenuItem)).ok()?;
    let menu = Menu::with_items(&[&app, &edit]).ok()?;
    menu.init_for_nsapp();
    Some(menu)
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
