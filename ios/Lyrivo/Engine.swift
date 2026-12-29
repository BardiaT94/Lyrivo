import Foundation
import Security

typealias Json = [String: Any]

/// What the engine shows, and what is asked of it.
@MainActor
final class Engine: ObservableObject {
    static let shared = Engine()

    @Published private(set) var who = "unknown"
    @Published private(set) var name = ""
    @Published private(set) var premium = false
    @Published private(set) var title = ""
    @Published private(set) var artist = ""
    @Published private(set) var going = "not"
    @Published private(set) var lengthMs = 0
    @Published private(set) var found: [(id: String, title: String, artist: String)] = []
    @Published private(set) var kept = ""
    @Published private(set) var said = ""
    @Published private(set) var log: [String] = []

    var playing: Bool { going != "not" }

    private let file: FileHandle? = {
        let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0].appendingPathComponent("log.txt")
        FileManager.default.createFile(atPath: url.path, contents: nil)
        return try? FileHandle(forWritingTo: url)
    }()

    func start() {
        let host = LyrivoHost(
            sign_in: { SignIn.ask().flatMap { strdup($0) } },
            load: { id in Keychain.load(String(cString: id!)).flatMap { strdup($0) } },
            save: { id, session in Keychain.save(String(cString: id!), String(cString: session!)) },
            remove: { id in Keychain.remove(String(cString: id!)) },
            log: { line in
                let text = String(cString: line!)
                Task { @MainActor in Engine.shared.note(text) }
            }
        )
        let files = FileManager.default
        let cache = files.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("engine").path
        let own = files.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        lyrivo_start(cache, own.appendingPathComponent("data").path, own.appendingPathComponent("config").path, host)
        let reader = Thread {
            while let raw = lyrivo_news() {
                let data = Data(bytes: raw, count: strlen(raw))
                lyrivo_free(raw)
                guard let news = try? JSONSerialization.jsonObject(with: data) as? Json else { continue }
                DispatchQueue.main.async { Engine.shared.take(news) }
                Thread.sleep(forTimeInterval: 0.012)
            }
        }
        reader.stackSize = 1 << 20
        reader.start()
    }

    func ask(_ what: String, _ more: Json = [:]) {
        let wish = more.merging(["do": what]) { a, _ in a }
        guard let data = try? JSONSerialization.data(withJSONObject: wish), let text = String(data: data, encoding: .utf8) else { return }
        lyrivo_ask(text)
    }

    func note(_ line: String) {
        let time = Date().formatted(date: .omitted, time: .standard)
        log.append("\(time)  \(line)")
        if log.count > 200 { log.removeFirst(log.count - 200) }
        // Also in a file, which the Mac can read out of the simulator.
        file?.write(Data("\(time)  \(line)\n".utf8))
    }

    private func take(_ news: Json) {
        if let w = news["who"] as? Json {
            who = w["state"] as? String ?? ""
            let account = w["account"] as? Json
            name = account?["name"] as? String ?? ""
            premium = account?["premium"] as? Bool ?? false
        }
        if let d = news["deck"] as? Json {
            let song = d["song"] as? Json
            title = song?["title"] as? String ?? ""
            artist = Self.artists(song)
            going = d["going"] as? String ?? "not"
            lengthMs = d["length_ms"] as? Int ?? 0
            Sound.shared.changed(self)
        }
        if let look = news["look"] as? Json, let it = (look["found"] as? Json)?["it"] as? Json, let songs = it["songs"] as? [Json] {
            found = songs.prefix(4).map { ($0["id"] as? String ?? "", $0["title"] as? String ?? "", Self.artists($0)) }
        }
        if let room = news["room"] as? Json { kept = room["used"] as? String ?? "" }
        if let s = news["said"] as? Json { said = s["text"] as? String ?? "" }
    }

    private static func artists(_ song: Json?) -> String {
        (song?["artists"] as? [Json] ?? []).compactMap { $0["name"] as? String }.joined(separator: ", ")
    }
}

/// The sessions: only on this phone, and only after it was unlocked once.
enum Keychain {
    private static func item(_ id: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: "Lyrivo", kSecAttrAccount: "session \(id)"]
    }

    static func load(_ id: String) -> String? {
        var found: CFTypeRef?
        let ask = item(id).merging([kSecReturnData: true]) { a, _ in a }
        guard SecItemCopyMatching(ask as CFDictionary, &found) == errSecSuccess, let data = found as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func save(_ id: String, _ session: String) -> Bool {
        let value: [CFString: Any] = [kSecValueData: Data(session.utf8), kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        let changed = SecItemUpdate(item(id) as CFDictionary, value as CFDictionary)
        if changed == errSecSuccess { return true }
        return SecItemAdd(item(id).merging(value) { a, _ in a } as CFDictionary, nil) == errSecSuccess
    }

    static func remove(_ id: String) { SecItemDelete(item(id) as CFDictionary) }
}
