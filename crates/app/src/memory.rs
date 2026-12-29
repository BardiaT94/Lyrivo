//! glibc's allocator, set for how Lyrivo uses memory; after `memory.rs` of Mochi and Maia
//! (GPL-3.0). A list of thousands of songs is read as a few dozen large answers, unpacked on
//! several threads. Left as it comes, glibc keeps most of what they used, each thread its
//! own. Here large blocks go back when they are freed, and the rest is handed back when
//! nothing is happening.

/// Before any thread starts.
pub fn tune() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: plain settings of the allocator.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
        libc::mallopt(libc::M_ARENA_MAX, 4);
    }
}

/// Called when nothing is due to be drawn. Counting is cheap; handing back takes a few
/// milliseconds, and only happens when 8 MB more lie free than after the last time.
pub fn idle() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        static AFTER: AtomicUsize = AtomicUsize::new(0);
        // SAFETY: both only look at, or give back, what the allocator holds unused.
        let free = || unsafe { libc::mallinfo2() }.fordblks;
        let now = free();
        if now > AFTER.load(Relaxed) + (8 << 20) {
            unsafe { libc::malloc_trim(0) };
            AFTER.store(free(), Relaxed);
        } else {
            AFTER.fetch_min(now, Relaxed);
        }
    }
}
