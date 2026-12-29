import AVFAudio
import MediaPlayer

/// What iOS wants of an app that plays while it is not on the screen: the sound session, the
/// lock screen with its buttons, and silence when somebody calls or pulls the headphones out.
@MainActor
final class Sound {
    static let shared = Sound()
    private var active = false
    private var resumes = false

    func start() {
        let session = AVAudioSession.sharedInstance()
        do { try session.setCategory(.playback, mode: .default) } catch { Engine.shared.note("sound session: \(error)") }
        let center = NotificationCenter.default
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: session, queue: .main) { n in
            let type = (n.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init)
            let options = AVAudioSession.InterruptionOptions(rawValue: n.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
            MainActor.assumeIsolated { Sound.shared.interrupted(type, again: options.contains(.shouldResume)) }
        }
        center.addObserver(forName: AVAudioSession.routeChangeNotification, object: session, queue: .main) { n in
            let why = (n.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt).flatMap(AVAudioSession.RouteChangeReason.init)
            MainActor.assumeIsolated {
                Engine.shared.note("the sound goes elsewhere: \(why.map { "\($0.rawValue)" } ?? "?")")
                if why == .oldDeviceUnavailable, Engine.shared.playing { Engine.shared.ask("toggle") }
            }
        }
        let remote = MPRemoteCommandCenter.shared()
        func on(_ c: MPRemoteCommand, _ what: @escaping @MainActor () -> Void) {
            c.addTarget { _ in
                Task { @MainActor in what() }
                return .success
            }
        }
        on(remote.playCommand) { if !Engine.shared.playing { Engine.shared.ask("toggle") } }
        on(remote.pauseCommand) { if Engine.shared.playing { Engine.shared.ask("toggle") } }
        on(remote.togglePlayPauseCommand) { Engine.shared.ask("toggle") }
        on(remote.nextTrackCommand) { Engine.shared.ask("next") }
        on(remote.previousTrackCommand) { Engine.shared.ask("previous") }
    }

    private func interrupted(_ type: AVAudioSession.InterruptionType?, again: Bool) {
        Engine.shared.note("interrupted: \(type == .began ? "begins" : "ends")")
        if type == .began {
            resumes = Engine.shared.playing
            if resumes { Engine.shared.ask("toggle") }
        } else if resumes, again {
            resumes = false
            wake()
            Engine.shared.ask("toggle")
        }
    }

    /// Before a song sounds: from here on the app may go on in the background.
    func wake() {
        do {
            try AVAudioSession.sharedInstance().setActive(true)
            active = true
        } catch { Engine.shared.note("sound session: \(error)") }
    }

    func changed(_ e: Engine) {
        if e.playing, !active { wake() }
        guard !e.title.isEmpty else { return }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: e.title,
            MPMediaItemPropertyArtist: e.artist,
            MPMediaItemPropertyPlaybackDuration: Double(e.lengthMs) / 1000,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(lyrivo_position()) / 1000,
            MPNowPlayingInfoPropertyPlaybackRate: e.going == "yes" ? 1.0 : 0.0,
        ]
        MPNowPlayingInfoCenter.default().playbackState = e.playing ? .playing : .paused
    }
}
