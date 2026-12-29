import Shared
import SwiftUI

@main
struct MainApp: App {
    var body: some Scene {
        WindowGroup {
            SharedApp().ignoresSafeArea()
        }
    }
}

/// The app itself is written in Kotlin, in `shared/app`.
struct SharedApp: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController {
        let server = Bundle.main.object(forInfoDictionaryKey: "ServerUrl") as! String
        return MainViewControllerKt.MainViewController(serverUrl: server)
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}
}
