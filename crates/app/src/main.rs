//! Lyrivo, the app.

// Without it Windows opens a terminal beside the window.
#![cfg_attr(all(windows, not(feature = "demo")), windows_subsystem = "windows")]

mod accounts;
mod app;
mod backend;
mod artist;
mod bar;
mod cards;
mod damage;
mod deck;
mod desktop;
mod edits;
#[cfg(feature = "demo")]
mod demo;
mod fonts;
mod glass;
mod home;
mod icons;
mod kit;
mod light;
mod memory;
mod menus;
mod pages;
mod pictures;
mod rows;
mod search;
mod settings;
mod sheet;
mod theme;
mod themes;
mod verses;
mod window;

const HELP: &str = "Lyrivo, a music player for YouTube Music

Usage: lyrivo [OPTIONS]

  -h, --help     Show this help
  -V, --version  Show the version
";

fn main() -> std::process::ExitCode {
    memory::tune();
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return Default::default();
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("lyrivo {}", env!("CARGO_PKG_VERSION"));
        return Default::default();
    }
    if let [a, rules] = &args[..]
        && a == backend::PREPARE
    {
        return match backend::prepare(rules.as_ref()) {
            Ok(()) => Default::default(),
            Err(e) => {
                eprintln!("{e:#}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    #[cfg(feature = "demo")]
    let demo = demo::Demo::from_args(&args);
    #[cfg(feature = "demo")]
    let size = demo.size;
    #[cfg(not(feature = "demo"))]
    let size = [1240.0, 800.0];
    // A second start only brings the first one's window back.
    #[cfg(not(feature = "demo"))]
    if desktop::is_running() {
        return Default::default();
    }
    let run = window::run(size, move |ctx, wake| {
        app::App::new(
            ctx,
            wake,
            #[cfg(feature = "demo")]
            demo,
        )
    });
    if let Err(e) = run {
        eprintln!("lyrivo: the window could not be opened: {e}");
        return std::process::ExitCode::FAILURE;
    }
    Default::default()
}
