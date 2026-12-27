// beresta on the iPad: a folder the writer picks, its notes shown and edited
// by the same workspace as on the Mac, through the engine's Swift bindings,
// with the Mac's menus in the iPad's menu bar.

import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        configurationForConnecting session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = SceneDelegate.self
        return configuration
    }

    /// The menu bar: the system's own menus that beresta's replace are taken
    /// away, and beresta's put in their place.
    override func buildMenu(with builder: UIMenuBuilder) {
        super.buildMenu(with: builder)
        if builder.system == .main {
            Menus.build(into: builder)
        }
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        if let scene = scene as? UIWindowScene {
            let root = RootController()
            let window = UIWindow(windowScene: scene)
            window.rootViewController = root
            window.makeKeyAndVisible()
            self.window = window
            // Launched by a quick action on the app's icon.
            if let item = connectionOptions.shortcutItem {
                root.loadViewIfNeeded()
                root.perform(item)
            }
        }
    }

    /// A quick action on the app's icon while the app was already running.
    func windowScene(
        _ windowScene: UIWindowScene,
        performActionFor shortcutItem: UIApplicationShortcutItem,
        completionHandler: @escaping (Bool) -> Void
    ) {
        (window?.rootViewController as? RootController)?.perform(shortcutItem)
        completionHandler(true)
    }

    /// The icon's quick actions are brought up to date as the writer leaves,
    /// with the projects worked in last.
    func sceneWillResignActive(_ scene: UIScene) {
        UIApplication.shared.shortcutItems = QuickAction.items()
    }
}
