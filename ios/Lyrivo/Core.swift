import Foundation
import Network
import Screens
import Security

/// The engine in Rust, for the screens in Kotlin, and what the engine needs of iOS.
final class Core: Bridge {
    static let shared = Core()
    private static let network = NWPathMonitor()

    func start() {
        Self.network.start(queue: .global(qos: .utility))
        let host = LyrivoHost(
            sign_in: { SignIn.ask().flatMap { strdup($0) } },
            load: { id in Keychain.load(String(cString: id!)).flatMap { strdup($0) } },
            save: { id, session in Keychain.save(String(cString: id!), String(cString: session!)) },
            remove: { id in Keychain.remove(String(cString: id!)) },
            log: { line in Log.note(String(cString: line!)) },
            metered: { Core.network.currentPath.isExpensive },
            hear: { Sound.hear() },
            heard: { Sound.heard() },
            cover: { url, side, pixels, length, gone in
                let data = pixels.map { Data(bytes: $0, count: length) }
                Platform_iosKt.cover(url: String(cString: url!), side: Int32(side), pixels: data, gone: gone)
            }
        )
        let files = FileManager.default
        let cache = files.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("engine").path
        var own = files.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        // Songs that can be fetched again have no place in somebody's iCloud.
        try? files.createDirectory(at: own, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? own.setResourceValues(values)
        lyrivo_start(cache, own.appendingPathComponent("data").path, own.appendingPathComponent("config").path, host)
    }

    /// Hands on what the engine tells, for as long as the app lives. Not before the screens are there.
    func follow() {
        let reader = Thread {
            while let raw = lyrivo_news() {
                autoreleasepool {
                    let news = Data(bytes: raw, count: strlen(raw))
                    lyrivo_free(raw)
                    if Platform_iosKt.news(json: news) { DispatchQueue.main.async { Sound.shared.changed() } }
                }
                // Many small changes come at once: together they are one picture.
                Thread.sleep(forTimeInterval: 0.012)
            }
        }
        reader.name = "news"
        reader.stackSize = 4 << 20
        reader.start()
    }

    private func taken(_ text: UnsafeMutablePointer<CChar>?) -> String {
        guard let text else { return "" }
        defer { lyrivo_free(text) }
        return String(cString: text)
    }

    // What the screens ask for.

    func ask(json: String) { lyrivo_ask(json) }
    func position() -> Int64 { Int64(lyrivo_position()) }
    func side(pixels: Int32) -> Int32 { Int32(lyrivo_side(UInt32(max(pixels, 1)))) }
    func askCover(url: String, side: Int32) { lyrivo_ask_cover(url, UInt32(side)) }
    func colors(theme: String, accent: String) -> String { taken(lyrivo_colors(theme, accent)) }
    func themes() -> String { taken(lyrivo_themes()) }
    func languages() -> String { taken(lyrivo_languages()) }

    func light(theme: String, accent: String, glass: Int32) -> Data {
        var light = Data(count: 3 * 128 * 128 * 4)
        let room = light.count
        let count = light.withUnsafeMutableBytes { lyrivo_light(theme, accent, glass, $0.bindMemory(to: UInt8.self).baseAddress!, room) }
        assert(count == room, "the light has another size")
        return light
    }
}

/// What happened, in a file that the Mac can fetch from the phone. It begins anew with each start.
enum Log {
    private static let queue = DispatchQueue(label: "log")
    private static let file: FileHandle? = {
        let url = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("log.txt")
        FileManager.default.createFile(atPath: url.path, contents: nil)
        return try? FileHandle(forWritingTo: url)
    }()

    static func note(_ line: String) {
        let time = Date().formatted(date: .omitted, time: .standard)
        queue.async { file?.write(Data("\(time)  \(line)\n".utf8)) }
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
