//! A song fetched in blocks by a few threads: parts of one file, which `Reader` reads like a
//! local one, or files of a few seconds each. The design follows Aeri (GPL-3.0), src/stream.rs at 730d6a0.
//!
//! Threads take the first missing block at or after the one being read, so the start and
//! jumps come first and the rest fills in behind them.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Fetches a block by its number. Called on threads of its own, so it may block.
type FetchBlock = Arc<dyn Fn(usize) -> Result<Vec<u8>, String> + Send + Sync>;

/// Small, since the sound waits for this one alone.
const FIRST: u64 = 64 * 1024;
const BLOCK: u64 = 256 * 1024;
const WORKERS: usize = 3;
const TRIES: u32 = 5;

enum Block {
    Missing,
    Coming,
    Here(Arc<[u8]>),
}

struct State {
    blocks: Vec<Block>,
    wanted: usize,
    error: Option<String>,
    closed: bool,
}

struct Shared {
    /// Blocks further than this from the one being read are left for later.
    ahead: Option<usize>,
    state: Mutex<State>,
    changed: Condvar,
}

fn block_of(at: u64) -> usize {
    if at < FIRST { 0 } else { ((at - FIRST) / BLOCK + 1) as usize }
}

fn start_of(block: usize) -> u64 {
    if block == 0 { 0 } else { FIRST + (block as u64 - 1) * BLOCK }
}

/// The parts a file of this size is fetched in: the first byte of each, and its last.
pub fn blocks(size: u64) -> impl Iterator<Item = (u64, u64)> {
    (0..).map(start_of).take_while(move |a| *a < size).enumerate().map(move |(k, a)| (a, start_of(k + 1).min(size) - 1))
}

impl Shared {
    fn work(&self, fetch: &FetchBlock) {
        loop {
            let block = {
                let mut s = self.state.lock().unwrap();
                if s.closed || s.error.is_some() {
                    return;
                }
                let missing = |b: &Block| matches!(b, Block::Missing);
                let from = s.wanted.min(s.blocks.len());
                let next = s.blocks[from..].iter().position(missing).map(|i| i + from);
                let next = match self.ahead {
                    None => next.or_else(|| s.blocks.iter().position(missing)),
                    Some(most) => next.filter(|i| *i <= from + most),
                };
                let Some(i) = next else {
                    if self.ahead.is_none() || !s.blocks.iter().any(missing) {
                        return;
                    }
                    // Until somebody has listened further.
                    drop(self.changed.wait(s).unwrap());
                    continue;
                };
                s.blocks[i] = Block::Coming;
                i
            };
            let mut tried = 0;
            let got = loop {
                tried += 1;
                match fetch(block) {
                    Err(_) if tried < TRIES => {}
                    done => break done,
                }
                // Longer each time, and not at all once nobody listens.
                let wait = Duration::from_millis(250 << tried);
                let s = self.state.lock().unwrap();
                if self.changed.wait_timeout_while(s, wait, |s| !s.closed).unwrap().0.closed {
                    return;
                }
            };
            let mut s = self.state.lock().unwrap();
            match got {
                Ok(b) => s.blocks[block] = Block::Here(b.into()),
                Err(e) => s.error = Some(e),
            }
            self.changed.notify_all();
        }
    }
}

/// The blocks of a song. The download stops when this is dropped.
pub(crate) struct Blocks(Arc<Shared>);

impl Blocks {
    pub fn new(count: usize, fetch: FetchBlock, ahead: Option<usize>) -> io::Result<Self> {
        let state = State { blocks: (0..count).map(|_| Block::Missing).collect(), wanted: 0, error: None, closed: false };
        let shared = Arc::new(Shared { ahead, state: Mutex::new(state), changed: Condvar::new() });
        for _ in 0..WORKERS.min(count) {
            let (shared, fetch) = (shared.clone(), fetch.clone());
            std::thread::Builder::new().name("fetch".into()).spawn(move || shared.work(&fetch))?;
        }
        Ok(Self(shared))
    }

    /// Block `i`, once it is here.
    pub fn get(&self, i: usize) -> io::Result<Arc<[u8]>> {
        let mut s = self.0.state.lock().unwrap();
        if s.wanted != i {
            s.wanted = i;
            self.0.changed.notify_all();
        }
        loop {
            if let Block::Here(data) = &s.blocks[i] {
                return Ok(data.clone());
            }
            if let Some(e) = &s.error {
                return Err(io::Error::other(e.clone()));
            }
            s = self.0.changed.wait(s).unwrap();
        }
    }

    /// Tells why the download gave up, if it did.
    pub fn failure(&self) -> impl Fn() -> Option<String> + Send + 'static {
        // Weak, or whoever asks would keep the blocks in memory.
        let shared = Arc::downgrade(&self.0);
        move || shared.upgrade()?.state.lock().unwrap().error.clone()
    }
}

impl Drop for Blocks {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().closed = true;
        self.0.changed.notify_all();
    }
}

/// One file, read through its blocks.
pub(crate) struct Reader {
    pub blocks: Blocks,
    pub size: u64,
    pos: u64,
}

impl Reader {
    pub fn new(size: u64, fetch: crate::FetchRange, ahead: impl Fn(usize) -> Option<usize>) -> io::Result<Self> {
        let count = if size == 0 { 0 } else { block_of(size - 1) + 1 };
        let block = move |i: usize| {
            let (from, to) = (start_of(i), start_of(i + 1).min(size) - 1);
            let got = fetch(from, to)?;
            if got.len() as u64 == to - from + 1 { Ok(got) } else { Err("a block came back too short".into()) }
        };
        Ok(Self { blocks: Blocks::new(count, Arc::new(block), ahead(count))?, size, pos: 0 })
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || out.is_empty() {
            return Ok(0);
        }
        let block = block_of(self.pos);
        let data = self.blocks.get(block)?;
        let from = (self.pos - start_of(block)) as usize;
        let n = out.len().min(data.len() - from);
        out[..n].copy_from_slice(&data[from..from + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
        };
        self.pos = at.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a jump before the start"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn file(size: usize) -> Arc<Vec<u8>> {
        Arc::new((0..size).map(|i| (i * 7 % 251) as u8).collect())
    }

    #[test]
    fn blocks_cover_the_file_without_gaps() {
        for at in [0, FIRST - 1, FIRST, FIRST + BLOCK - 1, FIRST + BLOCK, 10 * BLOCK] {
            let b = block_of(at);
            assert!(start_of(b) <= at && at < start_of(b + 1), "{at}");
        }
    }

    #[test]
    fn reads_the_whole_file_and_after_jumps() {
        for size in [0, 1, FIRST as usize, FIRST as usize + 1, 1_000_000] {
            let data = file(size);
            let d = data.clone();
            let mut r = Reader::new(size as u64, Arc::new(move |a, b| Ok(d[a as usize..=b as usize].to_vec())), |_| None).unwrap();
            let mut all = Vec::new();
            r.read_to_end(&mut all).unwrap();
            assert!(all == *data);
            if size > 100 {
                r.seek(SeekFrom::End(-10)).unwrap();
                let mut end = Vec::new();
                r.read_to_end(&mut end).unwrap();
                assert_eq!(end, data[size - 10..]);
            }
        }
    }

    #[test]
    fn a_dropped_connection_is_tried_again() {
        let (data, failed) = (file(1000), AtomicU32::new(0));
        let fetch: crate::FetchRange = Arc::new(move |a, b| if failed.fetch_add(1, Ordering::Relaxed) == 0 { Err("lost".into()) } else { Ok(data[a as usize..=b as usize].to_vec()) });
        let mut all = Vec::new();
        Reader::new(1000, fetch, |_| None).unwrap().read_to_end(&mut all).unwrap();
        assert_eq!(all.len(), 1000);
    }

    #[test]
    fn no_more_is_fetched_than_somebody_hears() {
        let fetched = Arc::new(Mutex::new(vec![]));
        let f = fetched.clone();
        let fetch = move |i: usize| {
            f.lock().unwrap().push(i);
            Ok(vec![i as u8])
        };
        let blocks = Blocks::new(20, Arc::new(fetch), Some(3)).unwrap();
        // Long enough for all twenty, if they were wanted.
        let settled = || {
            std::thread::sleep(Duration::from_millis(80));
            let mut all = fetched.lock().unwrap().clone();
            all.sort();
            all
        };
        assert_eq!(settled(), [0, 1, 2, 3]);
        assert_eq!(*blocks.get(2).unwrap(), [2]);
        assert_eq!(settled(), [0, 1, 2, 3, 4, 5]);
        // A jump: what was passed over stays where it is.
        assert_eq!(*blocks.get(15).unwrap(), [15]);
        assert_eq!(settled(), [0, 1, 2, 3, 4, 5, 15, 16, 17, 18]);
        assert_eq!(*blocks.get(19).unwrap(), [19]);
        assert_eq!(settled().len(), 11);
    }
}
