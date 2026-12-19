// pinax on the iPad: a folder the writer picks, its notes shown and edited
// by the same workspace as on the Mac, through the engine's Swift bindings.

import SwiftUI

@main
struct PinaxApp: App {
    var body: some Scene {
        WindowGroup {
            VaultView()
        }
    }
}
