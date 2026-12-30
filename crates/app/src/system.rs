//! What the backend needs of a desktop: the keyring, the sign-in window, and a process of its
//! own for YouTube's player script.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command as Program, Stdio};
use std::sync::Arc;

use lyrivo_core::pictures::Line;
use lyrivo_core::system::{Memory, System};
use tokio::sync::Notify;
use ytm::Session;

use crate::backend::{Backend, Folders};
use crate::window::{Wake, Waker};

/// The argument that makes the program only prepare YouTube's player script: from its
/// input, to its output. The folder of newer rules follows it.
pub const PREPARE: &str = "--prepare-player";

/// Where the program lives on this computer, and how much of it it touches.
pub struct Place {
    pub folders: Folders,
    /// Use the sign-in in the keyring. Not where the demo is to be nobody.
    pub keyring: bool,
    /// Be there for the tray and the media keys: the desktop has one Lyrivo.
    pub outside: bool,
}

impl Place {
    pub fn usual() -> Option<Place> {
        let d = directories::ProjectDirs::from("", "", "lyrivo")?;
        let folders = Folders { cache: d.cache_dir().into(), data: d.data_dir().into(), config: d.config_dir().into() };
        Some(Place { folders, keyring: true, outside: true })
    }
}

/// `wake` tells the window what happens outside of it.
pub fn start(place: Place, line: Arc<Line>, wake: Waker) -> Backend {
    let changed = Arc::new(Notify::new());
    let computer = Computer { memory: (!place.keyring).then(Memory::default), wake: wake.clone(), changed: changed.clone() };
    Backend::start(place.folders, Arc::new(computer), line, move |backend| {
        #[cfg(target_os = "linux")]
        if place.outside {
            tokio::spawn(crate::desktop::run(backend, changed, wake));
        }
        #[cfg(not(target_os = "linux"))]
        drop((backend, changed, wake, place.outside));
    })
}

struct Computer {
    /// Sessions here instead of in the keyring.
    memory: Option<Memory>,
    wake: Waker,
    /// The same news as `wake`, for the tray and the media keys on Linux.
    changed: Arc<Notify>,
}

impl System for Computer {
    fn ask(&self) -> anyhow::Result<Option<String>> {
        login::ask(&std::env::temp_dir().join(format!("lyrivo-{}", std::process::id())))
    }

    fn load(&self, id: &str) -> anyhow::Result<Option<Session>> {
        self.memory.as_ref().map_or_else(|| login::load(id), |m| m.load(id))
    }

    fn save(&self, id: &str, session: &Session) -> anyhow::Result<()> {
        self.memory.as_ref().map_or_else(|| login::save(id, session), |m| m.save(id, session))
    }

    fn delete(&self, id: &str) -> anyhow::Result<()> {
        self.memory.as_ref().map_or_else(|| login::delete(id), |m| m.delete(id))
    }

    /// Runs the program as its own helper. When a process ends, all of its memory goes back.
    fn prepare(&self, rules: &Path, base: &str) -> anyhow::Result<String> {
        let mut child = Program::new(std::env::current_exe()?)
            .arg(PREPARE)
            .arg(rules)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // It reads all of its input before it writes.
        let wrote = child.stdin.take().map(|mut i| i.write_all(base.as_bytes()));
        let out = child.wait_with_output()?;
        anyhow::ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
        wrote.transpose()?;
        Ok(String::from_utf8(out.stdout)?)
    }

    fn changed(&self) {
        self.changed.notify_one();
        (self.wake)(Wake::Changed);
    }
}

/// Opens an address of our own making in the browser.
pub fn open(url: &str) -> std::io::Result<()> {
    let mut program = if cfg!(target_os = "macos") {
        Program::new("open")
    } else if cfg!(windows) {
        let mut p = Program::new("rundll32");
        p.arg("url.dll,FileProtocolHandler");
        p
    } else {
        Program::new("xdg-open")
    };
    let mut child = program.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    // Somebody has to wait for it, or it stays as a dead process.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// That helper: `lyrivo --prepare-player RULES`.
pub fn prepare(rules: &Path) -> anyhow::Result<()> {
    let base = std::io::read_to_string(std::io::stdin())?;
    std::io::stdout().write_all(ytm::prepare_player(rules, &base)?.as_bytes())?;
    Ok(())
}
