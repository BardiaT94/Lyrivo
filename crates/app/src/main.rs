//! Lyrivo, the app.

mod app;
mod backend;
mod damage;
#[cfg(feature = "demo")]
mod demo;
mod fonts;
mod glass;
mod icons;
mod kit;
// Until real songs bring their covers, only the demo has any.
#[cfg_attr(not(feature = "demo"), allow(dead_code))]
mod light;
mod memory;
mod pictures;
mod settings;
mod theme;
mod themes;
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
    let run = window::run(size, move |ctx| {
        app::App::new(
            ctx,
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
