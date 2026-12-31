<img src="crates/app/assets/icon/128.png" alt="" width="96">

# Lyrivo

Lyrivo is a music player for Linux, macOS, Windows and Android. It plays from YouTube Music with your
own account, its engine is written in Rust, and it is no web page in a window.

![Lyrivo's window: playlists on the left, the song from last time and mixes in the middle, and the player bar below](assets/home.png)

- **Lyrics at the center.** The seek bar is made of the song's own lines, so you see its verses and jump to
  any of them. On the lyrics page the words light up as they are sung, and one press shows them in another
  language beside the original. What people wrote under the song on YouTube is one tab away.
- **Easy on your data.** Songs you have heard stay on the device, up to a size you choose, and play again without
  the internet. With YouTube Premium, a whole playlist can be downloaded, or as much of it as you want. "Save data" fetches a smaller version, and no more of a song than you listen to.
- **Start a mix from any song** with one large button.
- **Add with one click** to the playlist you always use, and take a song out the same way. Pin the others you need
  to the top, and put them in your own order.
- **Share** a link that starts at a line of the song, or a picture of its words.
- **Concerts** of the artists you follow and hear most, wherever in the world they play, and of others near you, with a
  link to the tickets. Your city stays on the device.
- **Home, search, artists and albums**, with the charts of 70 countries. A search takes a mood as well as a name.
- **Light on the computer.** It is built and measured on a small laptop, and does nothing while nothing moves.
- **Your colors.** 15 themes that each look different, dark and light, and 14 colors for any of them, with glass if you like it and without if you don't.
- **There when you need it.** Media keys, an icon in the tray, a sleep timer, and several accounts.

![The lyrics page: the line that is sung is lit up to the word the singer is at](assets/lyrics.png)

*The songs in these pictures are made up. Lyrivo is young, above all on macOS and Windows.*

## Install

**macOS** 12 or newer, with [Homebrew](https://brew.sh):

```sh
brew install --cask bardiat94/lyrivo/lyrivo
```

Lyrivo is not notarized by Apple, so macOS stops it the first time. Open it once, then go to
**System Settings > Privacy & Security** and click **Open Anyway**.

**Windows** 10 or newer: `LyrivoSetup.exe` from the [releases](https://github.com/BardiaT94/Lyrivo/releases). It is
not signed, so Windows warns the first time: **More info**, then **Run anyway**.

**Linux**: unpack `lyrivo-linux-x86_64.tar.gz` from the [releases](https://github.com/BardiaT94/Lyrivo/releases) and run
`install.sh` in it. It needs WebKitGTK 4.1 for the sign-in page.

**Android** 8 or newer: `lyrivo-android.apk` from the [releases](https://github.com/BardiaT94/Lyrivo/releases). Open it on the
phone and allow your browser to install apps when Android asks. The same file is for televisions with Android TV or
Google TV, where you sign in with your phone; that part has not been tried on a real television yet.

### From the source, on Linux

You need [Rust](https://rustup.rs) and the development files of WebKitGTK 4.1, ALSA and D-Bus:

```sh
# Arch
sudo pacman -S --needed webkit2gtk-4.1 alsa-lib dbus
# Debian and Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libasound2-dev libdbus-1-dev
```

```sh
git clone https://github.com/BardiaT94/Lyrivo.git
cd Lyrivo
packaging/linux/install.sh
```

It needs no root: the program goes to `~/.local/bin` and into your menu of programs.
`packaging/linux/install.sh --remove` takes it away again.

GNOME shows icons in the tray only with the extension
[AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/).

To look at the window without an account, with made-up songs in it:

```sh
cargo run --release -p lyrivo --features demo
```

### From the source, on Android

You need the Android SDK with its NDK, and the Rust targets `aarch64-linux-android` and `armv7-linux-androideabi`:

```sh
tools/android-engine.sh
cd android && ./gradlew :app:assembleDebug
```

Your sign-in happens on Google's own page and is kept in your system's keyring, on Android sealed by its Keystore.
When you translate a song, its words go to Google Translate; nothing is sent there before you ask for it.

## How it is laid out

| Folder | What it does |
|---|---|
| `crates/app` | the app: window, themes, glass, pages |
| `crates/core` | the app without its window: account, library, pages, what plays; no egui in it |
| `crates/mobile` | that core for Android and iOS, and signing in on a television through the phone |
| `android/app` | the app for Android phones and televisions, in Kotlin with Compose |
| `android/shared` | the phone's screens, for Android and the iPhone alike |
| `ios` | the app for the iPhone, in Swift around those screens; not finished yet |
| `crates/ytm` | talks to YouTube Music; what YouTube changes often is in `rules/`, as data |
| `crates/player` | fetches, decodes and plays a song; the queue |
| `crates/lyrics` | lyrics from LRCLIB, where YouTube Music has no timed ones, and their translation |
| `crates/store` | playlists, lyrics, covers and the songs heard on disk |
| `crates/login` | the keyring, and asking for the sign-in window |
| `crates/sign-in` | the sign-in window, a program of its own |
| `crates/model` | what the others pass to each other |
| `crates/probe` | the terminal program |

## License

[GPL-3.0](LICENSE). Parts are adapted from [Aeri](https://github.com/grapedjuice/aeri) and others, listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Lyrivo is a personal project. It is free and independent, and has no connection to Google or YouTube.
YouTube Music is a trademark of Google LLC.
