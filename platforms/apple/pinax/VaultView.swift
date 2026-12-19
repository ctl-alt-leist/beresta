// The vault: the folder the writer picks once, kept across launches, and the
// workspace over it.

import SwiftUI
import UniformTypeIdentifiers

struct VaultView: View {
    @State private var vault: URL? = Vault.remembered()
    @State private var isPicking = false
    @State private var failure: String?

    var body: some View {
        Group {
            if let vault {
                WorkspaceView(vault: vault)
                    .ignoresSafeArea(.container, edges: .bottom)
            } else {
                welcome
            }
        }
        .fileImporter(isPresented: $isPicking, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url):
                do {
                    vault = try Vault.remember(url)
                } catch {
                    failure = "Cannot keep that folder: \(error.localizedDescription)"
                }
            case .failure(let error):
                failure = error.localizedDescription
            }
        }
    }

    private var welcome: some View {
        VStack(spacing: 18) {
            Text("pinax")
                .font(.system(size: 34, weight: .semibold, design: .serif))
            Text("Choose the folder that holds your projects, such as iCloud Drive › pinax.")
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 420)
            Button("Choose a Folder") { isPicking = true }
                .buttonStyle(.borderedProminent)
            if let failure {
                Text(failure)
                    .font(.footnote)
                    .foregroundStyle(.red)
            }
        }
        .padding(40)
    }
}

/// The folder the writer chose, kept as a bookmark so the iPad lets pinax
/// back in at the next launch.
enum Vault {
    private static let key = "vault"

    /// The folder chosen before, its access begun, if it can still be had;
    /// in development, the folder `PINAX_VAULT` names.
    static func remembered() -> URL? {
        var url: URL?
        if let path = ProcessInfo.processInfo.environment["PINAX_VAULT"] {
            url = URL(fileURLWithPath: path, isDirectory: true)
        } else if let bookmark = UserDefaults.standard.data(forKey: key) {
            var isStale = false
            url = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &isStale)
            if let found = url, found.startAccessingSecurityScopedResource() {
                if isStale {
                    url = try? remember(found)
                }
            } else {
                url = nil
            }
        }
        return url
    }

    /// Keeps `url` for the next launch, and begins access to it.
    static func remember(_ url: URL) throws -> URL {
        _ = url.startAccessingSecurityScopedResource()
        let bookmark = try url.bookmarkData()
        UserDefaults.standard.set(bookmark, forKey: key)
        return url
    }
}
