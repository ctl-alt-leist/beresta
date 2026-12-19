// The vault: the projects folder in Pinax's own folder on the iPad, which
// Files shows as On My iPad › Pinax › Projects, filled and kept current
// through the sync folder the writer picks once in iCloud Drive.

import SwiftUI
import UniformTypeIdentifiers

struct VaultView: View {
    @State private var syncFolder: URL? = Places.syncFolder()
    @State private var isPicking = false
    @State private var failure: String?

    var body: some View {
        Group {
            if let vault = Places.vault(syncFolder: syncFolder) {
                WorkspaceView(vault: vault, syncFolder: syncFolder)
                    .ignoresSafeArea(.container, edges: .bottom)
            } else {
                welcome
            }
        }
        .fileImporter(isPresented: $isPicking, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url):
                do {
                    syncFolder = try Places.remember(url)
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
            Text("Pinax")
                .font(.system(size: 34, weight: .semibold, design: .serif))
            Text("Choose the folder your Mac syncs through, iCloud Drive › Pinax. Your projects come to this iPad from there, and stay in step with the Mac.")
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 440)
            Button("Choose the Sync Folder") { isPicking = true }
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

/// Where Pinax keeps things on the iPad.
enum Places {
    private static let key = "syncFolder"

    /// The projects folder: `Projects` in the app's own folder, made when
    /// it is not there; or, in development, the folder `PINAX_VAULT` names.
    /// None until there is a sync folder to fill it from.
    static func vault(syncFolder: URL?) -> URL? {
        var vault: URL?
        if let path = ProcessInfo.processInfo.environment["PINAX_VAULT"] {
            vault = URL(fileURLWithPath: path, isDirectory: true)
        } else if syncFolder != nil {
            let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
            let projects = documents.appendingPathComponent("Projects", isDirectory: true)
            try? FileManager.default.createDirectory(at: projects, withIntermediateDirectories: true)
            vault = projects
        }
        return vault
    }

    /// The sync folder chosen before, its access begun, if it can still be
    /// had.
    static func syncFolder() -> URL? {
        var url: URL?
        if let bookmark = UserDefaults.standard.data(forKey: key) {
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

    /// Keeps `url` as the sync folder for the next launch, and begins
    /// access to it.
    static func remember(_ url: URL) throws -> URL {
        _ = url.startAccessingSecurityScopedResource()
        let bookmark = try url.bookmarkData()
        UserDefaults.standard.set(bookmark, forKey: key)
        return url
    }
}
