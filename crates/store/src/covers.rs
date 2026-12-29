//! Covers on disk, one file each, as they came from the network. The ones not looked at
//! for longest go first when they get too many.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Covers {
    dir: PathBuf,
    most: u64,
    /// Written since the folder was last looked through.
    since: std::sync::atomic::AtomicU64,
}

impl Covers {
    /// `most`: how many bytes they may take together.
    pub fn new(dir: &Path, most: u64) -> Covers {
        // The first one written looks the folder through.
        Covers { dir: dir.to_owned(), most, since: most.into() }
    }

    fn file(&self, url: &str) -> PathBuf {
        // FNV-1a, 128 bits: the same in every version of Rust, unlike its own hasher.
        let hash = url.bytes().fold(0x6c62272e07bb014262b821756295c58d_u128, |h, b| (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013b));
        self.dir.join(format!("{hash:032x}"))
    }

    pub fn get(&self, url: &str) -> Option<Vec<u8>> {
        let file = self.file(url);
        let bytes = std::fs::read(&file).ok().filter(|b| !b.is_empty())?;
        // Its time says when it was last wanted; once a day is close enough.
        let old = |t: SystemTime| t.elapsed().is_ok_and(|e| e.as_secs() > 24 * 3600);
        if let Ok(f) = std::fs::File::options().write(true).open(&file)
            && f.metadata().and_then(|m| m.modified()).is_ok_and(old)
        {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(bytes)
    }

    pub fn put(&self, url: &str, bytes: &[u8]) -> std::io::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        std::fs::create_dir_all(&self.dir)?;
        let file = self.file(url);
        let part = file.with_extension("part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &file)?;
        if self.since.fetch_add(bytes.len() as u64, Relaxed) >= self.most / 10 {
            self.since.store(0, Relaxed);
            self.tidy()?;
        }
        Ok(())
    }

    /// Down to nine tenths, so that it does not run at every cover.
    fn tidy(&self) -> std::io::Result<()> {
        let mut all: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(&self.dir)?
            .flatten()
            .filter_map(|f| f.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), f.path()))))
            .collect();
        let mut sum: u64 = all.iter().map(|f| f.1).sum();
        if sum <= self.most {
            return Ok(());
        }
        all.sort();
        for (_, size, file) in all {
            if sum <= self.most / 10 * 9 {
                break;
            }
            std::fs::remove_file(file)?;
            sum -= size;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_covers_wanted_last_stay() {
        let dir = std::env::temp_dir().join(format!("covers-test-{}", std::process::id()));
        let c = Covers::new(&dir, 1000);
        assert!(c.get("x").is_none());
        for k in 0..10 {
            c.put(&format!("https://example.com/{k}"), &[k; 100]).unwrap();
            let then = SystemTime::now() - Duration::from_secs(1000 - k as u64);
            std::fs::File::options().write(true).open(c.file(&format!("https://example.com/{k}"))).unwrap().set_modified(then).unwrap();
        }
        c.put("https://example.com/new", &[9; 100]).unwrap();
        assert!(c.get("https://example.com/0").is_none(), "the oldest went");
        assert_eq!(c.get("https://example.com/9").unwrap(), [9; 100]);
        assert_eq!(c.get("https://example.com/new").unwrap(), [9; 100]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
