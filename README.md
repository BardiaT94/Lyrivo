<p align="center">
  <img src="assets/hero.png" alt="Lyrivo on a computer and on a phone: your music, with the lyrics at the center" width="100%">
</p>

Lyrivo is a free music player for **Linux, Windows, macOS, Android and the iPhone**. It plays from YouTube Music with your own
account. It is a program of its own, written in Rust, so there is no browser hidden inside it, and it does nothing
while nothing moves.

<p align="center">
  <b>Install it on &nbsp;<a href="#linux">Linux</a> &nbsp;·&nbsp; <a href="#windows-10-or-11">Windows</a> &nbsp;·&nbsp; <a href="#macos-12-or-newer">macOS</a> &nbsp;·&nbsp; <a href="#android-8-or-newer">Android</a> &nbsp;·&nbsp; <a href="#television-with-android-tv-or-google-tv">Television</a> &nbsp;·&nbsp; <a href="#iphone-ios-17-or-newer">iPhone</a></b>
</p>

## Follow every word

<img src="assets/lyrics.gif" alt="The words of a song light up as they are sung, then the song is shown in Spanish with the original below each line" width="100%">

The words light up as they are sung. One press puts another language beside them, and Lyrivo translates whole
verses, so a sentence that runs over two lines stays one sentence. There are 42 languages.

The seek bar is made of the song's own lines. You see where the verses are, and a click takes you to one.

## A calm Home

It has the song you stopped at, mixes made for you, what you heard lately, and one shelf to look around in. The
rest has its own place:

- **New** shows what came out lately, with the artists you follow and play first.
- **Search** takes a song, a name, a line or a mood, and has playlists for moods and genres, Persian ones too.
- **Which song is this?** Press the note with the waves in the search while music plays around you. Lyrivo tells you the song
  and has it ready to play. On Android there is a button for it among the quick settings, too.
- **Say it** instead of typing: on Android, the iPhone and the Mac the search has a microphone for the name of a song or an
  artist. It understands the languages your system understands.
- **Concerts** lists the tours of artists you follow or hear most, anywhere in the world, and others near you.
- **Start mix** is one large button. It works from any song.
- **Add** puts a song into the playlist you always use with one click, and a second click takes it out.

## The same on your phone

<img src="assets/phone.png" alt="Lyrivo on Android: Home, the lyrics page, and the menu of a song" width="100%">

Songs you have heard play again without the internet, up to a size you choose. "Save data" uses less of your plan.
With YouTube Premium you can download whole playlists. The lock screen and the buttons of a headset work too.

## In your colors

<img src="assets/colors.png" alt="The lyrics page in four of the themes" width="100%">

15 themes, dark and light, and 14 colors that go with each of them. The light behind the panels comes from the cover
of the song. You can turn it down or off.

## And more

- Send a link that starts at a line of the song, or a picture of its words.
- Read what people wrote under the song on YouTube, or go to its music video.
- Use several accounts, a sleep timer, media keys and an icon in the tray.
- Lyrivo tells you when a newer version is out. When YouTube changes something, it can often adapt without
  one.

The songs in these pictures are made up. Lyrivo is young, above all on macOS and Windows. If something breaks, please
[tell me](https://github.com/BardiaT94/Lyrivo/issues).

## Install

### Linux

Open a terminal, paste this line and press Enter:

```sh
curl -fsSL https://bardiat94.github.io/lyrivo-packages/install.sh | sh
```

Then look for **Lyrivo** in your menu of programs. On Debian, Ubuntu, Mint, Fedora and Arch the line adds
[Lyrivo's package repository](https://github.com/BardiaT94/lyrivo-packages), so `apt`, `dnf` or `pacman` updates Lyrivo
with the rest of your system. On any other Linux it installs Lyrivo for you alone, and the same line updates it.

It needs Ubuntu 24.04, Debian 13, Fedora 40, Arch or anything newer, on a 64-bit Intel or AMD computer.

- **Remove:** `sudo apt remove lyrivo`, `sudo dnf remove lyrivo` or `sudo pacman -Rs lyrivo`. Your settings stay.
- **Without root:** this line installs and updates Lyrivo in your home folder. With `| sh -s -- --remove` at its end it
  takes Lyrivo away again.

  ```sh
  curl -fsSL https://raw.githubusercontent.com/BardiaT94/Lyrivo/main/packaging/linux/get.sh | sh
  ```

- **No icon in the tray on GNOME?** It needs the extension
  [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/).

### Windows 10 or 11

1. Download [LyrivoSetup.exe](https://github.com/BardiaT94/Lyrivo/releases/download/v0.6.1/LyrivoSetup.exe) and open it.
2. Windows warns you, because Lyrivo is not signed yet. Click **More info**, then **Run anyway**.

It installs for you alone and needs no admin rights.

### macOS 12 or newer

1. Open Terminal, paste this line and press Enter. It needs [Homebrew](https://brew.sh).

   ```sh
   brew install --cask bardiat94/lyrivo/lyrivo
   ```

2. Open Lyrivo. macOS stops it the first time, because Apple has not checked it.
3. Go to **System Settings > Privacy & Security**, scroll down and click **Open Anyway**.

It runs on Apple silicon and on Intel. `brew upgrade --cask lyrivo` brings it up to date.

### Android 8 or newer

1. On your phone, download [lyrivo-android.apk](https://github.com/BardiaT94/Lyrivo/releases/download/android-v0.6.1/lyrivo-android.apk) and open it.
2. Android asks whether your browser may install apps. Allow it, go back and tap **Install**.

### Television with Android TV or Google TV

1. On the television, install **Downloader by AFTVnews** from the Play Store.
2. Open it, type `github.com/BardiaT94/Lyrivo/releases` and choose **Go**. Under the newest "Lyrivo for Android",
   choose `lyrivo-android.apk`.
3. The television asks whether Downloader may install apps. Choose **Settings**, switch it on, go back and choose
   **Install**. Some televisions hide this in **Settings > Apps > Security & restrictions > Unknown sources**.
4. Open Lyrivo there and choose **Sign in with your phone**. The television shows a number.
5. On your phone, in the same Wi-Fi, open Lyrivo, go to **Settings > Sign in on a television**, and type the number.

Nobody has tried this on a real television yet, only on a simulated one. Televisions by Samsung (Tizen) and LG (webOS)
cannot run Android apps.

### iPhone, iOS 17 or newer

Lyrivo is not in the App Store, so there is no file to download. With a Mac you can put it on your own iPhone, and a
free Apple ID is enough. You need Xcode, [Rust](https://rustup.rs) and a JDK of 17 or newer. The first build takes a
while and downloads about 1 GB.

1. In Terminal on the Mac:

   ```sh
   git clone https://github.com/BardiaT94/Lyrivo.git
   cd Lyrivo
   rustup target add aarch64-apple-ios
   tools/ios-engine.sh
   tools/ios-screens.sh
   ```

   Apple wants a name for the app that nobody else uses. Put your own in place of `yourname`:

   ```sh
   sed -i '' 's/io.github.bardiat94/yourname/' ios/Lyrivo/Settings.xcconfig
   open ios/Lyrivo.xcodeproj
   ```

2. Connect the iPhone with a cable. In Xcode, open **Settings > Apple Accounts** and add your Apple ID.
3. Click **Lyrivo** at the top left, then **Signing & Capabilities**, and choose yourself as the **Team**.
4. Choose your iPhone at the top and press the **Run** button.
5. The iPhone asks for two things once: **Developer Mode** in Settings > Privacy & Security, and that you trust yourself
   as a developer in Settings > General > VPN & Device Management.

#### Keep it on the iPhone

Apple lets an app that is signed with a free Apple ID open for **7 days**. After that it does not start any more, but
nothing on the iPhone is lost: the app, your sign-in and your songs are still there. Each time the app is signed again,
the 7 days begin anew.

Your Mac can do that by itself. Set it up once, with the iPhone unlocked and connected:

```sh
tools/iphone-renew.py setup
```

If macOS asks whether codesign may use a key, type the password of the Mac and choose **Always Allow**. Wait for the
word "Done". From then on:

- The Mac has to be on now and then and reach the iPhone: in the same Wi-Fi, on the iPhone's own hotspot, or with the
  cable. It tries from the third day on, when fewer than 4 days are left.
- While Lyrivo is open on the iPhone the Mac waits, so that the music does not stop. With fewer than 2 days left it no
  longer waits.
- With less than a day and a half left, a message on the Mac says what is wrong.

| You want to | Do this |
|---|---|
| see how long the app still opens | `tools/iphone-renew.py status` |
| renew it now, or bring it back after the 7 days | connect the cable, unlock the iPhone, `tools/iphone-renew.py run` |
| stop the Mac from doing it | `tools/iphone-renew.py remove` |

Do not delete the app from the iPhone when it has stopped opening, or you have to sign in again. After an update of iOS
you may have to connect the cable once and tap **Trust**.

For a newer Lyrivo, get the new source with `git pull --autostash`, run `tools/ios-engine.sh` and `tools/ios-screens.sh`, and then
`tools/iphone-renew.py setup` again. Or let the Mac do that part too: with `setup --from FOLDER` it looks into that folder, builds a newer
version that is laid ready there, and puts it on the iPhone while Lyrivo is closed. How a version is laid ready stands at the top of `tools/iphone-renew.py`.

## Your account and your data

You sign in on Google's own page. Lyrivo keeps the sign-in in your system's keyring, on Android sealed by its Keystore, on the iPhone in its keychain.
When you translate a song, its words go to Google Translate, and only then. The microphone opens only when you press a button for it, and
closes after about 20 seconds at most. When Lyrivo looks for the song around you, the sound stays on the device: Shazam's service
gets a fingerprint of it, from which the sound cannot be made again. When you say a name, the speech service of your system
makes the words, and Google (on Android) or Apple may get the sound for that. Your city, for the concerts, stays on the
device. Once a day Lyrivo reads a small file on this page, to learn whether there is a newer version or something at
YouTube has changed. Nothing about you is collected.

## Build it yourself

<details>
<summary><b>Linux</b></summary>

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

To look at the window without an account, with made-up songs in it:

```sh
cargo run --release -p lyrivo --features demo
```

</details>

<details>
<summary><b>Android</b></summary>

You need the Android SDK with its NDK, and the Rust targets `aarch64-linux-android` and `armv7-linux-androideabi`:

```sh
tools/android-engine.sh
cd android && ./gradlew :app:assembleDebug
```

</details>

<details>
<summary><b>How the source is laid out</b></summary>

| Folder | What it does |
|---|---|
| `crates/app` | the app: window, themes, glass, pages |
| `crates/core` | the app without its window: account, library, pages, what plays; no egui in it |
| `crates/mobile` | that core for Android and iOS, and signing in on a television through the phone |
| `android/app` | the app for Android phones and televisions, in Kotlin with Compose |
| `android/shared` | the phone's screens, for Android and the iPhone alike |
| `ios` | the app for the iPhone, in Swift around those screens |
| `crates/ytm` | talks to YouTube Music; what YouTube changes often is in `rules/`, as data |
| `crates/player` | fetches, decodes and plays a song; the queue |
| `crates/lyrics` | lyrics from LRCLIB, where YouTube Music has no timed ones, and their translation |
| `crates/listen` | recognizes a song by its sound |
| `crates/store` | playlists, lyrics, covers and the songs heard on disk |
| `crates/login` | the keyring, and asking for the sign-in window |
| `crates/sign-in` | the sign-in window, a program of its own |
| `crates/model` | what the others pass to each other |
| `crates/probe` | the terminal program |

</details>

## License

[GPL-3.0](LICENSE). Parts are adapted from [Aeri](https://github.com/grapedjuice/aeri) and others, listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Lyrivo is a personal project. It is free and independent, and has no connection to Google, YouTube or Shazam.
YouTube Music is a trademark of Google LLC.
