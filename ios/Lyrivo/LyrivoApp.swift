import SwiftUI

/// A first try on an iPhone, before there are any screens: does signing in work and last, does
/// the sound go on with the screen off, and how much memory does it take?
@main
struct LyrivoApp: App {
    @Environment(\.scenePhase) private var phase

    init() {
        Engine.shared.start()
        Sound.shared.start()
        if ProcessInfo.processInfo.environment["LYRIVO_SIGN_IN"] != nil { Engine.shared.ask("sign_in") }
        // In the simulator, without a finger: searches for these words and plays the first song, unheard.
        if let words = ProcessInfo.processInfo.environment["LYRIVO_TRY"] {
            Engine.shared.ask("volume", ["to": 0])
            Engine.shared.ask("search", ["words": words])
            Timer.scheduledTimer(withTimeInterval: 6, repeats: false) { _ in
                MainActor.assumeIsolated { Engine.shared.ask("play", ["from": ["in": "found"], "at": 0]) }
            }
            Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
                MainActor.assumeIsolated { Engine.shared.note("\(Engine.shared.going), song at \(lyrivo_position() / 1000) s, \(memory()) MB") }
            }
        }
    }

    var body: some Scene {
        WindowGroup { Proof() }
            .onChange(of: phase) { _, now in
                let at = lyrivo_position() / 1000
                Engine.shared.note("\(now == .active ? "on the screen" : now == .background ? "in the background" : "between"), song at \(at) s, \(memory()) MB")
            }
    }
}

/// What iOS counts against the app.
func memory() -> Int {
    var info = task_vm_info_data_t()
    var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<integer_t>.size)
    let done = withUnsafeMutablePointer(to: &info) { p in
        p.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
    }
    return done == KERN_SUCCESS ? Int(info.phys_footprint / 1_000_000) : 0
}

struct Proof: View {
    @ObservedObject private var engine = Engine.shared
    @ObservedObject private var signIn = SignIn.shared
    @State private var words = ""
    @State private var most = 0

    var body: some View {
        NavigationStack {
            List {
                Section("1. Account") {
                    switch engine.who {
                    case "someone": Label("\(engine.name), \(engine.premium ? "Premium" : "without Premium")", systemImage: "checkmark.circle")
                    case "signing_in": Text("Google's page is open")
                    case "unknown": Text("Looking who is signed in")
                    default: Button("Sign in with Google") { engine.ask("sign_in") }
                    }
                }
                Section("2. Find a song and tap it") {
                    TextField("Song or artist", text: $words).submitLabel(.search).autocorrectionDisabled()
                        .onSubmit { engine.ask("search", ["words": words]) }
                    ForEach(Array(engine.found.enumerated()), id: \.offset) { k, song in
                        Button {
                            Sound.shared.wake()
                            engine.ask("play", ["from": ["in": "found"], "at": k])
                        } label: {
                            VStack(alignment: .leading) {
                                Text(song.title)
                                Text(song.artist).font(.footnote).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                Section("3. Playing. Lock the phone for a few minutes") {
                    TimelineView(.periodic(from: .now, by: 1)) { _ in
                        let now = memory()
                        VStack(alignment: .leading, spacing: 4) {
                            Text(engine.title.isEmpty ? "Nothing yet" : "\(engine.title), \(engine.artist)")
                            Text("\(clock(Int(lyrivo_position()))) of \(clock(engine.lengthMs)), \(engine.going == "yes" ? "playing" : engine.going == "soon" ? "on its way" : "paused")").monospacedDigit()
                            Text("Memory \(now) MB, at most \(max(most, now)) MB. Kept here: \(engine.kept)").font(.footnote).foregroundStyle(.secondary)
                        }
                        .onChange(of: now) { _, n in most = max(most, n) }
                    }
                    HStack {
                        Button("Previous") { engine.ask("previous") }
                        Spacer()
                        Button(engine.playing ? "Pause" : "Play") {
                            Sound.shared.wake()
                            engine.ask("toggle")
                        }
                        Spacer()
                        Button("Next") { engine.ask("next") }
                    }
                    .buttonStyle(.bordered)
                    if !engine.said.isEmpty { Text(engine.said).font(.footnote) }
                }
                Section("4. What happened") {
                    ShareLink("Send this list", item: engine.log.joined(separator: "\n"))
                    ForEach(Array(engine.log.suffix(25).reversed().enumerated()), id: \.offset) { Text($1).font(.caption2) }
                }
            }
            .navigationTitle("Lyrivo test")
            .navigationBarTitleDisplayMode(.inline)
        }
        .sheet(isPresented: $signIn.open, onDismiss: { signIn.finish(nil) }) {
            NavigationStack {
                if let web = signIn.web {
                    SignInPage(web: web).navigationTitle("Google").navigationBarTitleDisplayMode(.inline)
                        .toolbar { Button("Close") { signIn.finish(nil) } }
                }
            }
        }
    }

    private func clock(_ ms: Int) -> String { String(format: "%d:%02d", ms / 60_000, ms / 1000 % 60) }
}
