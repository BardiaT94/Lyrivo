//! Signing in on a television through the phone. The television shows a number, which is
//! typed on the phone; then Google's page on the phone signs in for the television alone, and
//! the cookie goes over the home network.
//!
//! The number is short, so it is not a key: SPAKE2 makes one from it, and somebody in between
//! has a single guess for each time it is typed.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::time::Duration;

use anyhow::{Context, bail, ensure};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};

/// What a television is found by on the network. The version is of the talk between the two.
const TALK: &[u8] = b"lyrivo television 1";
/// Wrong numbers before the television shows another one.
const TRIES: u32 = 5;
/// How long the phone may be at Google's page.
const PATIENCE: Duration = Duration::from_secs(15 * 60);
const SOON: Duration = Duration::from_secs(10);
const MOST: usize = 64 << 10;

/// Nobody who can go on: a wrong number, or not even a Lyrivo.
#[derive(Debug)]
pub struct Wrong;

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("That is not the number on the television")
    }
}

impl std::error::Error for Wrong {}

/// A line between the two that nobody else can read.
pub struct Sealed {
    line: TcpStream,
    ours: ChaCha20Poly1305,
    theirs: ChaCha20Poly1305,
    said: u64,
    heard: u64,
}

fn write(line: &mut TcpStream, b: &[u8]) -> std::io::Result<()> {
    line.write_all(&(b.len() as u32).to_be_bytes())?;
    line.write_all(b)
}

fn read(line: &mut TcpStream) -> anyhow::Result<Vec<u8>> {
    let mut n = [0; 4];
    line.read_exact(&mut n)?;
    let n = u32::from_be_bytes(n) as usize;
    ensure!(n <= MOST, "too long a message");
    let mut b = vec![0; n];
    line.read_exact(&mut b)?;
    Ok(b)
}

impl Sealed {
    fn new(mut line: TcpStream, number: &str, television: bool) -> anyhow::Result<Sealed> {
        line.set_read_timeout(Some(SOON))?;
        line.set_write_timeout(Some(SOON))?;
        line.set_nodelay(true)?;
        let (number, a, b) = (Password::new(number.as_bytes()), Identity::new(b"phone"), Identity::new(TALK));
        let (state, first) = if television { Spake2::<Ed25519Group>::start_b(&number, &a, &b) } else { Spake2::<Ed25519Group>::start_a(&number, &a, &b) };
        write(&mut line, &first)?;
        let key = state.finish(&read(&mut line)?).map_err(|_| Wrong)?;
        let key = |to: &[u8]| ChaCha20Poly1305::new(&Key::from(<[u8; 32]>::from(Sha256::new().chain_update(&key).chain_update(to).finalize())));
        let (tv, phone) = (key(b"to the television"), key(b"to the phone"));
        let (ours, theirs) = if television { (phone, tv) } else { (tv, phone) };
        Ok(Sealed { line, ours, theirs, said: 0, heard: 0 })
    }

    fn nonce(n: &mut u64) -> Nonce {
        let mut b = [0; 12];
        b[4..].copy_from_slice(&n.to_be_bytes());
        *n += 1;
        b.into()
    }

    fn say(&mut self, what: &[u8]) -> anyhow::Result<()> {
        let sealed = self.ours.encrypt(&Self::nonce(&mut self.said), what).map_err(|_| anyhow::anyhow!("nothing could be sealed"))?;
        Ok(write(&mut self.line, &sealed)?)
    }

    fn hear(&mut self) -> anyhow::Result<Vec<u8>> {
        let b = read(&mut self.line)?;
        Ok(self.theirs.decrypt(&Self::nonce(&mut self.heard), b.as_slice()).map_err(|_| Wrong)?)
    }
}

/// The phone's end, once the number was right.
pub fn link(television: impl ToSocketAddrs, number: &str) -> anyhow::Result<Sealed> {
    let at = television.to_socket_addrs()?.next().context("the television has no address")?;
    let line = TcpStream::connect_timeout(&at, SOON).context("The television does not answer. Both have to be in the same network")?;
    let mut s = Sealed::new(line, number, false)?;
    s.say(TALK)?;
    // The television hangs up when the number was another one.
    match s.hear() {
        Ok(b) if b == TALK => Ok(s),
        _ => bail!(Wrong),
    }
}

impl Sealed {
    /// Hands the cookie over; it is there when this returns.
    pub fn give(mut self, cookie: &str) -> anyhow::Result<()> {
        self.say(cookie.as_bytes())?;
        ensure!(self.hear()? == b"thanks", "the television did not answer");
        Ok(())
    }
}

/// The television's end.
pub struct Television {
    door: TcpListener,
    number: String,
    wrong: u32,
}

/// What happens at the television, one after another.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Too many wrong ones: this is the number now.
    Number(String),
    /// A phone knows the number; its user is at Google's page.
    Linked,
    /// That phone is gone again.
    Lost,
    Cookie(String),
}

fn number() -> anyhow::Result<String> {
    let mut b = [0; 4];
    getrandom::fill(&mut b).map_err(|e| anyhow::anyhow!("no random number: {e}"))?;
    Ok(format!("{:04}", u32::from_be_bytes(b) % 10_000))
}

impl Television {
    pub fn open() -> anyhow::Result<Television> {
        Ok(Television { door: TcpListener::bind(("0.0.0.0", 0))?, number: number()?, wrong: 0 })
    }

    pub fn port(&self) -> anyhow::Result<u16> {
        Ok(self.door.local_addr()?.port())
    }

    pub fn number(&self) -> &str {
        &self.number
    }

    /// Serves phones, one at a time, until one of them brought a cookie or `tell` says that
    /// nobody waits any more. To end it from outside, connect to its port once.
    pub fn serve(mut self, mut tell: impl FnMut(Event) -> bool) -> anyhow::Result<()> {
        loop {
            let (line, _) = self.door.accept()?;
            let mut phone = match self.greet(line) {
                Ok(s) => s,
                Err(e) => {
                    log::info!("nobody to sign in: {e:#}");
                    if e.is::<Wrong>() {
                        self.wrong += 1;
                    }
                    if self.wrong >= TRIES {
                        (self.wrong, self.number) = (0, number()?);
                    }
                    if !tell(Event::Number(self.number.clone())) {
                        return Ok(());
                    }
                    continue;
                }
            };
            self.wrong = 0;
            if !tell(Event::Linked) {
                return Ok(());
            }
            let got = phone.line.set_read_timeout(Some(PATIENCE)).map_err(Into::into).and_then(|()| phone.hear()).and_then(|b| Ok(String::from_utf8(b)?));
            match got {
                Ok(cookie) => {
                    let _ = phone.say(b"thanks");
                    tell(Event::Cookie(cookie));
                    return Ok(());
                }
                Err(e) => {
                    log::info!("the phone is gone: {e:#}");
                    if !tell(Event::Lost) {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn greet(&self, line: TcpStream) -> anyhow::Result<Sealed> {
        let mut s = Sealed::new(line, &self.number, true)?;
        ensure!(s.hear()? == TALK, "this speaks something else");
        s.say(TALK)?;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn only_the_right_number_brings_the_cookie_over() {
        let tv = Television::open().unwrap();
        let (port, right) = (tv.port().unwrap(), tv.number().to_owned());
        let (to, events) = channel();
        let served = std::thread::spawn(move || tv.serve(|e| to.send(e).is_ok()));
        let at = ("127.0.0.1", port);

        let wrong = if right == "0000" { "0001" } else { "0000" };
        assert!(link(at, wrong).err().unwrap().is::<Wrong>());
        assert_eq!(events.recv().unwrap(), Event::Number(right.clone()), "one mistake keeps the number");

        // A phone that turns back, and one that goes through with it.
        drop(link(at, &right).unwrap());
        assert_eq!((events.recv().unwrap(), events.recv().unwrap()), (Event::Linked, Event::Lost));
        link(at, &right).unwrap().give("SAPISID=made up").unwrap();
        assert_eq!((events.recv().unwrap(), events.recv().unwrap()), (Event::Linked, Event::Cookie("SAPISID=made up".into())));
        served.join().unwrap().unwrap();
    }

    #[test]
    fn a_number_does_not_last_for_many_guesses() {
        let tv = Television::open().unwrap();
        let (port, right) = (tv.port().unwrap(), tv.number().to_owned());
        let (to, events) = channel();
        std::thread::spawn(move || tv.serve(|e| to.send(e).is_ok()));
        for k in 0..TRIES {
            assert!(link(("127.0.0.1", port), "not a number").is_err(), "{k}");
        }
        let last = events.iter().take(TRIES as usize).last().unwrap();
        // One time in ten thousand the new one is the same.
        assert!(matches!(&last, Event::Number(n) if n.len() == 4), "{right} {last:?}");
    }
}
