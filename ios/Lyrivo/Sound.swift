import AVFAudio
import MediaPlayer
import Screens

/// What iOS wants of an app that plays while it is not on the screen: the sound session, the
/// lock screen with its buttons, and silence when somebody calls or pulls the headphones out.
@MainActor
final class Sound {
    static let shared = Sound()
    private var active = false
    private var resumes = false
    /// The cover on the lock screen, and the address it is from.
    private var picture: MPMediaItemArtwork?
    private var pictureOf: String?

    private var playing: Bool { Now.shared.deck.on }

    func start() {
        let session = AVAudioSession.sharedInstance()
        do { try session.setCategory(.playback, mode: .default) } catch { Log.note("sound session: \(error)") }
        let center = NotificationCenter.default
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: session, queue: .main) { n in
            let type = (n.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init)
            let options = AVAudioSession.InterruptionOptions(rawValue: n.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
            MainActor.assumeIsolated { Sound.shared.interrupted(type, again: options.contains(.shouldResume)) }
        }
        center.addObserver(forName: AVAudioSession.routeChangeNotification, object: session, queue: .main) { n in
            let why = (n.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt).flatMap(AVAudioSession.RouteChangeReason.init)
            MainActor.assumeIsolated { if why == .oldDeviceUnavailable { Sound.shared.set(false) } }
        }
        let remote = MPRemoteCommandCenter.shared()
        func on(_ c: MPRemoteCommand, _ what: @escaping @MainActor () -> Void) {
            c.addTarget { _ in
                Task { @MainActor in what() }
                return .success
            }
        }
        on(remote.playCommand) { Sound.shared.set(true) }
        on(remote.pauseCommand) { Sound.shared.set(false) }
        on(remote.togglePlayPauseCommand) { Sound.shared.set(!Sound.shared.playing) }
        on(remote.nextTrackCommand) { Ask.shared.next() }
        on(remote.previousTrackCommand) { Ask.shared.previous() }
        remote.changePlaybackPositionCommand.addTarget { e in
            guard let to = (e as? MPChangePlaybackPositionCommandEvent)?.positionTime else { return .commandFailed }
            Task { @MainActor in Ask.shared.seek(ms: Int64(to * 1000)) }
            return .success
        }
    }

    private func set(_ on: Bool) {
        if on { wake() }
        if on != playing { Ask.shared.toggle() }
    }

    private func interrupted(_ type: AVAudioSession.InterruptionType?, again: Bool) {
        Log.note("interrupted: \(type == .began ? "begins" : "ends")")
        if type == .began {
            resumes = playing
            active = false
            set(false)
        } else if resumes, again {
            resumes = false
            set(true)
        }
    }

    /// For the microphone: asks somebody the first time, on a thread of the engine's, and lets the
    /// sound session take sound in.
    nonisolated static func hear() -> Bool {
        #if targetEnvironment(simulator)
        // A file takes the place of the Mac's microphone: crates/player/src/ear.rs.
        if ProcessInfo.processInfo.environment["LYRIVO_VOICE"] != nil { return true }
        #endif
        let done = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var allowed = false
        AVAudioApplication.requestRecordPermission { allowed = $0; done.signal() }
        done.wait()
        guard allowed else { return false }
        do {
            try AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetoothA2DP])
            try AVAudioSession.sharedInstance().setActive(true)
        } catch { Log.note("sound session: \(error)") }
        return true
    }

    nonisolated static func heard() {
        do { try AVAudioSession.sharedInstance().setCategory(.playback, mode: .default) } catch { Log.note("sound session: \(error)") }
    }

    /// Before a song sounds: from here on the app may go on in the background.
    private func wake() {
        do {
            try AVAudioSession.sharedInstance().setActive(true)
            active = true
        } catch { Log.note("sound session: \(error)") }
    }

    /// What plays has changed.
    func changed() {
        let deck = Now.shared.deck
        if deck.on, !active { wake() }
        guard let song = deck.song else { return }
        // The phone's own buttons set how loud it is; a second volume would only confuse.
        if deck.volume < 1 { Ask.shared.volume(to: 1) }
        if song.cover != pictureOf {
            (pictureOf, picture) = (song.cover, nil)
            if let url = song.cover {
                Platform_iosKt.artwork(url: url) { image in
                    guard let image, Sound.shared.pictureOf == url else { return }
                    Sound.shared.picture = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
                    Sound.shared.show()
                }
            }
        }
        show()
    }

    private func show() {
        let deck = Now.shared.deck
        guard let song = deck.song else { return }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: song.title,
            MPMediaItemPropertyArtist: song.by,
            MPMediaItemPropertyPlaybackDuration: Double(deck.lengthMs) / 1000,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(lyrivo_position()) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: deck.going == "yes" ? 1.0 : 0.0,
        ]
        if let album = song.album { info[MPMediaItemPropertyAlbumTitle] = album.name }
        if let picture { info[MPMediaItemPropertyArtwork] = picture }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        MPNowPlayingInfoCenter.default().playbackState = deck.on ? .playing : .paused
    }
}
