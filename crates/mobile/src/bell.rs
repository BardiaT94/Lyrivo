//! How the backend's threads tell the app's that there is something new.

use std::sync::{Condvar, Mutex};

/// Wakes the thread that waits for something new.
#[derive(Default)]
pub struct News {
    there: Mutex<bool>,
    bell: Condvar,
}

impl News {
    pub fn ring(&self) {
        *self.there.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.bell.notify_one();
    }

    pub fn wait(&self) {
        let mut there = self.there.lock().unwrap_or_else(|e| e.into_inner());
        while !*there {
            there = self.bell.wait(there).unwrap_or_else(|e| e.into_inner());
        }
        *there = false;
    }
}
