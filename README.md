# Lyrivo

Lyrivo is a music player for the desktop, for Linux, macOS and Windows. It plays from YouTube
Music with your own account, is written in Rust, and has no web browser inside.

![The design of Lyrivo's window: playlists on the left, mixes in the middle, and the player bar below](assets/design-preview.png)

*This is the design. The app itself is being built now, and there is nothing to install yet.*

## What it will do

- **Lyrics at the center.** The seek bar is made of the song's own lines, so you see its verses and jump to
  any of them. Lyrics follow the song and can be translated.
- **Start a mix from any song** with one large button.
- **Add with one click** to the playlist you always use, and take a song out the same way.
- **Your playlists, artists and albums** always one click away, with concerts near you.
- **Light on the computer.** It is built and measured on a small laptop.
- **Your colors.** Light and dark themes, with glass if you like it and without if you don't.

## What works today

The part that talks to YouTube Music and the part that plays: searching, mixes, playlists, adding songs, and
sound in the best quality your account has. A small terminal program, `probe`, tries them out.

You need [Rust](https://rustup.rs). On Linux you also need the development files of WebKitGTK 4.1, ALSA
and D-Bus:

```sh
# Arch
sudo pacman -S --needed webkit2gtk-4.1 alsa-lib dbus
# Debian and Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libasound2-dev libdbus-1-dev
```

```sh
git clone https://github.com/BardiaT94/Lyrivo.git
cd Lyrivo
cargo build --release
target/release/probe
```

The app itself, `target/release/lyrivo`, shows your playlists, plays them, starts mixes and changes your lists. To look at the window without an
account, with made-up songs in it:

```sh
cargo run --release -p lyrivo --features demo
```

Your sign-in happens on Google's own page and is kept in your system's keyring.

## How it is laid out

| Folder | What it does |
|---|---|
| `crates/app` | the app: window, themes, glass, pages |
| `crates/ytm` | talks to YouTube Music; what YouTube changes often is in `rules/`, as data |
| `crates/player` | fetches, decodes and plays a song; the queue |
| `crates/lyrics` | lyrics from LRCLIB, where YouTube Music has no timed ones |
| `crates/store` | playlists, lyrics and covers on disk |
| `crates/login` | the keyring, and asking for the sign-in window |
| `crates/sign-in` | the sign-in window, a program of its own |
| `crates/model` | what the others pass to each other |
| `crates/probe` | the terminal program |

## License

[GPL-3.0](LICENSE). Parts are adapted from [Aeri](https://github.com/grapedjuice/aeri) and others, listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Lyrivo is a personal project. It is free and independent, and has no connection to Google or YouTube.
YouTube Music is a trademark of Google LLC.
