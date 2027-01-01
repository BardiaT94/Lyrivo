//! Tries the engine from a terminal, before there is a window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use model::{Address, Track};
use player::{Media, Player, Source, State};
use ytm::YouTube;

const HELP: &str = "\
probe login | logout | account | playlists   (the first account of the app;
--account ID: another one, by its id in the app's accounts.json, for every command)
probe playlist ID | search WORDS | videos WORDS | mix SONG
probe rating SONG | lyrics SONG... | comments SONG | video SONG
probe translate SONG LANGUAGE            its lyrics as the app translates them (fa, es ...)
probe concerts SONG ARTIST | followed | releases | about WORDS
probe stream SONG...                    the audio on offer, with times
(--segments: as where YouTube cuts files off; --anonymous: without your account;
--little: to save data)
probe play SONG [--volume 0.3] [--seconds N] [--seek S]
probe file PATH...                       plays a .webm or .m4a, or .aac segments of 5 s
probe hear [--seconds 12]              which song the microphone hears, as the app asks
probe solver                            does the solver work on today's player script
These change your account and need --yes:
probe new-playlist NAME --yes | add PLAYLIST SONG --yes | remove PLAYLIST SONG --yes
probe delete-playlist ID --yes          only an empty one
probe follow CHANNEL --yes | unfollow CHANNEL --yes";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,ytm=info")).format_timestamp_millis().init();
    let start = Instant::now();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("a runtime");
    if let Err(e) = runtime.block_on(run(&args, start)) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn option<T: std::str::FromStr>(args: &[String], name: &str) -> anyhow::Result<Option<T>> {
    let Some(i) = args.iter().position(|a| a == name) else { return Ok(None) };
    let value = args.get(i + 1).and_then(|v| v.parse().ok());
    value.map(Some).ok_or_else(|| anyhow::anyhow!("{name} needs a value"))
}

async fn run(args: &[String], start: Instant) -> anyhow::Result<()> {
    let dirs = directories::ProjectDirs::from("", "", "lyrivo").ok_or_else(|| anyhow::anyhow!("no home folder"))?;
    let yt = Arc::new(YouTube::new(dirs.cache_dir(), &dirs.config_dir().join("rules"))?);
    let words: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with("--")).collect();
    let agreed = args.iter().any(|a| a == "--yes");
    let anonymous = args.iter().any(|a| a == "--anonymous");

    if args.iter().any(|a| a == "--segments") {
        yt.prefer_segments();
    }
    // One word with the id in it would be taken for no option at all, and the first account asked.
    anyhow::ensure!(!args.iter().any(|a| a.starts_with("--account") && a != "--account"), "--account and the id are two words");
    let account: String = option(args, "--account")?.unwrap_or_default();
    let before = if anonymous { None } else { login::load(&account)? };
    // Without this a mistyped id would look like an account without anything in it.
    anyhow::ensure!(anonymous || account.is_empty() || before.is_some(), "no account with the id {account} is signed in");
    yt.set_session(before.clone()).await;
    let result = command(&yt, &words, args, &account, agreed, start, dirs.cache_dir()).await;
    // Google may have replaced cookies meanwhile, and wants the new ones next time.
    let after = yt.session();
    if words.first() != Some(&"logout")
        && let Some(session) = after.filter(|a| Some(a) != before.as_ref())
    {
        login::save(&account, &session)?;
    }
    result
}

async fn command(yt: &Arc<YouTube>, words: &[&str], args: &[String], account: &str, agreed: bool, start: Instant, cache: &std::path::Path) -> anyhow::Result<()> {
    let consent = || agreed.then_some(()).ok_or_else(|| anyhow::anyhow!("this changes your account; add --yes to do it"));
    match words {
        ["login"] => {
            let Some(cookie) = login::ask(cache)? else { anyhow::bail!("the window was closed before signing in") };
            yt.sign_in(&cookie).await?;
            println!("signed in");
        }
        ["hear"] => {
            let seconds = option(args, "--seconds")?.unwrap_or(12usize);
            let ear = player::Ear::open(listen::RATE, seconds)?;
            while ear.count() < seconds * listen::RATE as usize {
                anyhow::ensure!(start.elapsed() < Duration::from_secs(seconds as u64 + 20), "only {} samples came", ear.count());
                tokio::time::sleep(Duration::from_millis(500)).await;
                print!("{:.2} ", ear.loud());
            }
            let t = Instant::now();
            let mark = listen::Mark::of(&ear.last(usize::MAX));
            println!("\nmark after {:?}", t.elapsed());
            println!("{:?} after {:?}", listen::Service::new()?.find(&mark).await?, t.elapsed());
        }
        ["logout"] => {
            login::delete(account)?;
            println!("signed out");
        }
        ["account"] => {
            let a = yt.account().await?;
            println!("{} | Premium: {}", a.name, if a.premium { "yes" } else { "no" });
        }
        ["playlists"] => {
            let t = Instant::now();
            let all = yt.library_playlists().await?;
            all.iter().for_each(|p| println!("{} | {} | {} | {}", p.id, p.title, p.subtitle, if p.own { "own" } else if p.adds { "shared" } else { "theirs" }));
            println!("{} playlists in {:?}", all.len(), t.elapsed());
        }
        ["raw", endpoint, body] => {
            // For reading only: the commands that change the account have their own names.
            anyhow::ensure!(["browse", "next", "search", "music/get_search_suggestions", "playlist/get_add_to_playlist"].contains(endpoint), "not an endpoint that only reads");
            println!("{}", yt.raw(endpoint, serde_json::from_str(body)?).await?);
        }
        ["playlist", id] => {
            let t = Instant::now();
            let (title, tracks) = yt.playlist(id).await?;
            print(&tracks);
            let ours = tracks.iter().filter(|t| t.can_go()).count();
            println!("{title}: {} songs in {:?}, {ours} can be taken out", tracks.len(), t.elapsed());
        }
        ["search", rest @ ..] if !rest.is_empty() => print(&yt.search_songs(&rest.join(" ")).await?),
        ["videos", rest @ ..] if !rest.is_empty() => print(&yt.search_videos(&rest.join(" ")).await?),
        ["mix", song] => {
            let t = Instant::now();
            let tracks = yt.mix(song).await?;
            print(&tracks);
            println!("{} songs in {:?}", tracks.len(), t.elapsed());
        }
        ["rating", song] => println!("{:?}", yt.rating(song).await?),
        ["lyrics", songs @ ..] if !songs.is_empty() => for song in songs {
            let t = Instant::now();
            let found = yt.lyrics(song).await?.map(|l| (l.lines.len(), l.timed));
            println!("{song}: {found:?} (lines, timed) in {:?}", t.elapsed());
        }
        ["concerts", song, rest @ ..] => {
            let t = Instant::now();
            let found = yt.concerts(song, &rest.join(" ")).await?;
            for e in &found.all {
                let sellers = e.sellers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ");
                println!("{} {}/{} {} | {} | {} | {sellers}", e.weekday, e.month, e.day, e.time, e.city, e.venue);
            }
            println!("{} concerts in {:?}{}", found.all.len(), t.elapsed(), if found.cut { ", perhaps more" } else { "" });
        }
        ["followed"] => {
            let all = yt.followed().await?;
            all.iter().for_each(|a| println!("{} | {} | {}", a.id, a.title, a.subtitle));
            println!("{} artists", all.len());
        }
        ["releases"] => {
            let t = Instant::now();
            let (all, mix) = yt.releases(true).await?;
            all.iter().take(20).for_each(|r| println!("{} | {} | {}", r.card.id, r.card.title, r.card.subtitle));
            println!("{} albums and singles, a mix of new songs: {}, in {:?}", all.len(), mix.is_some(), t.elapsed());
        }
        ["about", rest @ ..] if !rest.is_empty() => {
            for s in yt.playlists_about(&rest.join(" ")).await? {
                println!("## {}", s.title);
                s.cards.iter().for_each(|c| println!("{} | {} | {}", c.id, c.title, c.subtitle));
            }
        }
        ["follow", channel] => {
            consent()?;
            yt.follow(channel, true).await?;
            println!("followed");
        }
        ["unfollow", channel] => {
            consent()?;
            yt.follow(channel, false).await?;
            println!("no longer followed");
        }
        ["video", song] => println!("{}", yt.music_video(song).await?.map_or("no video".into(), |id| format!("https://www.youtube.com/watch?v={id}"))),
        ["translate", song, to] => {
            let Some(l) = yt.lyrics(song).await? else { anyhow::bail!("YouTube has no lyrics for it") };
            let t = lyrics::translate::Google::new()?.translate(&l.lines, to).await?;
            println!("from {}", t.from);
            l.lines.iter().zip(&t.lines).for_each(|(a, b)| println!("{}{}\n    {b}", if a.verse { "\n" } else { "" }, a.text));
        }
        ["comments", song] => {
            let Some(first) = yt.comments(song).await? else { anyhow::bail!("nobody can write under this song") };
            println!("{} comments, {} here, more: {}", first.count.as_deref().unwrap_or("?"), first.all.len(), first.next.is_some());
            let answered = first.all.iter().find_map(|c| c.answers.clone());
            first.all.iter().take(5).for_each(|c| println!("{} ({}, {} likes, {} answers): {:?}", c.by, c.when, c.likes, c.count, c.text));
            if let Some(token) = answered {
                yt.more_comments(&token, true).await?.all.iter().for_each(|c| println!("  answer {}: {:?}", c.by, c.text));
            }
        }
        ["solver"] => {
            for _ in 0..2 {
                let t = Instant::now();
                let n = yt.check_solver().await?;
                println!("solved to {} characters in {:?}", n.len(), t.elapsed());
            }
        }
        ["stream", songs @ ..] if !songs.is_empty() => for song in songs {
            let t = Instant::now();
            let s = yt.stream(song, args.iter().any(|a| a == "--little")).await?;
            println!("address in {:?}", t.elapsed());
            println!("{} itag {} | {} kbps | {} s | loudness {:?} dB", s.client, s.itag, s.bitrate / 1000, s.duration_ms / 1000, s.loudness_db);
            match &s.address {
                // Refused songs give their first MiB and stop there.
                Address::File { size, .. } => {
                    for from in [0, 1_100_000, size.saturating_sub(65_536)] {
                        let t = Instant::now();
                        let got = yt.bytes(&s, from, (from + 65_535).min(size - 1)).await?;
                        println!("{} bytes from {from} of {size} in {:?}", got.len(), t.elapsed());
                    }
                }
                Address::Segments(all) => {
                    for i in [0, all.len() / 2, all.len() - 1] {
                        let t = Instant::now();
                        println!("segment {i} of {}: {} bytes in {:?}", all.len(), yt.segment(&s, i).await?.len(), t.elapsed());
                    }
                }
            }
        }
        ["play", song] => play(yt, song, args, start).await?,
        ["file", paths @ ..] if !paths.is_empty() => {
            let read = |p: &str| std::fs::read(p).map_err(|e| anyhow::anyhow!("{p}: {e}"));
            let files = paths.iter().map(|p| read(p)).collect::<anyhow::Result<Vec<_>>>()?;
            let media = if paths[0].ends_with(".aac") {
                Media::Segments { starts: (0..files.len() as u64).map(|i| i * 5000).collect(), fetch: Arc::new(move |i| Ok(files[i].clone())) }
            } else {
                let file = files.into_iter().next().unwrap_or_default();
                Media::File { size: file.len() as u64, opus: paths[0].ends_with(".webm"), fetch: Arc::new(move |a, b| Ok(file[a as usize..=b as usize].to_vec())) }
            };
            listen(Source { media, loudness_db: None, ahead_ms: None, length_ms: 0 }, args, start, start).await?;
        }
        ["new-playlist", name @ ..] if !name.is_empty() => {
            consent()?;
            println!("{}", yt.create_playlist(&name.join(" ")).await?);
        }
        ["delete-playlist", id] => {
            consent()?;
            let (title, songs) = yt.playlist(id).await?;
            anyhow::ensure!(songs.is_empty(), "{title} has {} songs; this deletes only empty ones", songs.len());
            yt.delete_playlist(id).await?;
            println!("{title} is deleted");
        }
        ["add", playlist, song] => {
            consent()?;
            match yt.add_to_playlist(playlist, song).await? {
                Some(entry) => println!("added as {entry}"),
                None => println!("it was there already"),
            }
        }
        ["remove", playlist, song] => {
            consent()?;
            let (_, tracks) = yt.playlist(playlist).await?;
            let set_id = tracks.iter().find(|t| t.id == *song).and_then(|t| t.set_id.as_deref());
            yt.remove_from_playlist(playlist, song, set_id.ok_or_else(|| anyhow::anyhow!("the song is not in this playlist"))?).await?;
            println!("removed");
        }
        _ => println!("{HELP}"),
    }
    Ok(())
}

async fn play(yt: &Arc<YouTube>, song: &str, args: &[String], start: Instant) -> anyhow::Result<()> {
    let asked = Instant::now();
    let stream = yt.stream(song, args.iter().any(|a| a == "--little")).await?;
    println!("{} itag {} | {} kbps | address after {:?}", stream.client, stream.itag, stream.bitrate / 1000, asked.elapsed());
    let (opus, loudness_db) = (stream.opus, stream.loudness_db);
    let (yt, handle) = (yt.clone(), tokio::runtime::Handle::current());
    let media = match &stream.address {
        Address::File { size, .. } => {
            let size = *size;
            Media::File { size, opus, fetch: Arc::new(move |from, to| {
                let t = Instant::now();
                let got = handle.block_on(yt.bytes(&stream, from, to));
                log::debug!("bytes {from}-{to} in {:?}, {}", t.elapsed(), if got.is_ok() { "whole" } else { "failed" });
                got.map_err(|e| format!("{e:#}"))
            }) }
        }
        Address::Segments(all) => {
            let starts = all.iter().map(|(at, _)| *at).collect();
            Media::Segments { starts, fetch: Arc::new(move |i| handle.block_on(yt.segment(&stream, i)).map_err(|e| format!("{e:#}"))) }
        }
    };
    listen(Source { media, loudness_db, ahead_ms: None, length_ms: 0 }, args, asked, start).await
}

async fn listen(source: Source, args: &[String], asked: Instant, start: Instant) -> anyhow::Result<()> {
    let volume = option::<f32>(args, "--volume")?.unwrap_or(0.3);
    let seconds = option::<u64>(args, "--seconds")?;
    let seek = option::<u64>(args, "--seek")?;
    let player = Player::start(source, volume)?;
    let mut told = false;
    let mut jumped = false;
    loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if let Some(t) = player.first_sound().filter(|_| !told) {
            println!("first sound {:?} after asking, {:?} after the program started", t - asked, t - start);
            told = true;
        }
        if let Some(s) = seek.filter(|_| told && !jumped) {
            player.seek(s * 1000);
            jumped = true;
        }
        match player.state() {
            State::Ended => break println!("played to the end"),
            State::Failed => anyhow::bail!(player.error().unwrap_or_default()),
            _ if seconds.is_some_and(|s| asked.elapsed() > Duration::from_secs(s)) => break,
            _ => {}
        }
    }
    println!("at {:.1} s | {} underruns", player.position_ms() as f64 / 1000.0, player.underruns());
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        status.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")).for_each(|l| println!("{l}"));
    }
    Ok(())
}

fn print(tracks: &[Track]) {
    for t in tracks {
        let (m, s) = t.duration_s.map_or((0, 0), |d| (d / 60, d % 60));
        println!("{} | {} | {} | {m}:{s:02}", t.id, t.title, t.artist_names());
    }
}
