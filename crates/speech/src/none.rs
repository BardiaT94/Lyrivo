//! Systems without a speech service for programs.

use crate::Said;

pub fn language() -> Option<String> {
    None
}

pub fn allowed() -> bool {
    false
}

pub struct Listener(());

impl Listener {
    pub fn open(_: &str, _: u32) -> anyhow::Result<Listener> {
        anyhow::bail!("this system understands no speech")
    }

    pub fn feed(&self, _: Vec<i16>) {}

    pub fn end(&self) {}

    pub fn said(&self) -> Said {
        Said::default()
    }
}
