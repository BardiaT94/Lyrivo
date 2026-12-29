import SwiftUI
import WebKit

/// Google's own sign-in page. It forgets everything afterwards: the session is the engine's alone.
@MainActor
final class SignIn: NSObject, ObservableObject, WKNavigationDelegate {
    static let shared = SignIn()
    private static let home = "https://music.youtube.com/"

    @Published var open = false
    private(set) var web: WKWebView?
    private var answer: ((String?) -> Void)?

    /// Waits, on a thread of the engine's, for the cookie; nil when somebody closed the page.
    nonisolated static func ask() -> String? {
        let done = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var cookie: String?
        DispatchQueue.main.async {
            SignIn.shared.begin {
                cookie = $0
                done.signal()
            }
        }
        done.wait()
        return cookie
    }

    private func begin(_ answer: @escaping (String?) -> Void) {
        finish(nil)
        self.answer = answer
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = .nonPersistent()
        let web = WKWebView(frame: .zero, configuration: settings)
        web.navigationDelegate = self
        self.web = web
        var page = URLComponents(string: "https://accounts.google.com/ServiceLogin")!
        page.queryItems = [URLQueryItem(name: "service", value: "youtube"), URLQueryItem(name: "continue", value: Self.home)]
        web.load(URLRequest(url: page.url!))
        open = true
    }

    func finish(_ cookie: String?) {
        open = false
        web = nil
        answer?(cookie)
        answer = nil
    }

    func webView(_ web: WKWebView, didFinish _: WKNavigation!) {
        guard web.url?.absoluteString.hasPrefix(Self.home) == true else {
            // Where it stands, without what the address says of the person.
            Engine.shared.note("sign-in page: \(web.url?.host ?? "?")\(web.url?.path ?? "")")
            return
        }
        web.configuration.websiteDataStore.httpCookieStore.getAllCookies { all in
            let ours = all.filter { "music.youtube.com".hasSuffix($0.domain.trimmingCharacters(in: ["."])) }
            guard ours.contains(where: { $0.name == "SAPISID" }) else { return }
            MainActor.assumeIsolated { self.finish(ours.map { "\($0.name)=\($0.value)" }.joined(separator: "; ")) }
        }
    }
}

struct SignInPage: UIViewRepresentable {
    let web: WKWebView
    func makeUIView(context _: Context) -> WKWebView { web }
    func updateUIView(_: WKWebView, context _: Context) {}
}
