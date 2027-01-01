import Screens
import SwiftUI

/// The window. Everything in it is drawn by `android/shared`, the same as on an Android phone.
@main
struct LyrivoApp: App {
    @Environment(\.scenePhase) private var phase
    @ObservedObject private var signIn = SignIn.shared
    private let screens: UIViewController

    init() {
        Core.shared.start()
        screens = MainKt.screens(engine: Core.shared)
        Sound.shared.start()
        Core.shared.follow()
        #if targetEnvironment(simulator)
        let given = ProcessInfo.processInfo.environment
        if let page = given["LYRIVO_PAGE"] {
            DispatchQueue.main.asyncAfter(deadline: .now() + 5) {
                MainKt.demo(json: given["LYRIVO_DEMO"].flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) }, page: page)
            }
        }
        #endif
    }

    var body: some Scene {
        WindowGroup {
            Shown(screens: screens).ignoresSafeArea()
                .onReceive(NotificationCenter.default.publisher(for: UIApplication.didReceiveMemoryWarningNotification)) { _ in Covers.shared.forget() }
                .sheet(isPresented: $signIn.open, onDismiss: { signIn.finish(nil) }) {
                    NavigationStack {
                        if let web = signIn.web {
                            SignInPage(web: web).navigationTitle("Google").navigationBarTitleDisplayMode(.inline)
                                .toolbar { Button("Close") { signIn.finish(nil) } }
                        }
                    }
                }
        }
        .onChange(of: phase) { before, now in
            if now == .active, before != .active { MainKt.back() }
            if now == .background { MainKt.away() }
        }
    }
}

private struct Shown: UIViewControllerRepresentable {
    let screens: UIViewController
    func makeUIViewController(context _: Context) -> UIViewController { screens }
    func updateUIViewController(_: UIViewController, context _: Context) {}
}
