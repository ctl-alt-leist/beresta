// The vault: whatever folder the writer opens, anywhere Files reaches, or
// else the projects folder in Beresta's own folder on the iPad, which Files
// shows as On My iPad › Beresta › Projects, filled and kept current through
// the sync folder the writer picks once in iCloud Drive.

import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// The window's one view: the welcome until there is a folder to show,
/// then the workspace over it.
final class RootController: UIViewController, UIDocumentPickerDelegate {
    private var syncFolder: URL? = Places.syncFolder()
    /// What the folder picker is choosing.
    private var picking: Picking = .vault

    private enum Picking {
        case vault
        case syncFolder
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        show()
    }

    /// Shows the workspace over the vault, or the welcome when there is
    /// none yet.
    private func show() {
        children.forEach {
            $0.view.removeFromSuperview()
            $0.removeFromParent()
        }
        view.subviews.forEach { $0.removeFromSuperview() }
        if let vault = Places.vault(syncFolder: syncFolder) {
            let shell = ShellView(
                projects: Places.projects(),
                vault: vault,
                syncFolder: syncFolder,
                pickVault: { [weak self] start in self?.pick(.vault, from: start) }
            )
            // Below the status bar, and down to the bottom edge.
            shell.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(shell)
            NSLayoutConstraint.activate([
                shell.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
                shell.bottomAnchor.constraint(equalTo: view.bottomAnchor),
                shell.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                shell.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            ])
            _ = shell.becomeFirstResponder()
        } else {
            let welcome = UIHostingController(rootView: Welcome(
                chooseSyncFolder: { [weak self] in self?.pick(.syncFolder, from: nil) },
                openFolder: { [weak self] in self?.pick(.vault, from: nil) }
            ))
            addChild(welcome)
            welcome.view.frame = view.bounds
            welcome.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            view.addSubview(welcome.view)
            welcome.didMove(toParent: self)
        }
    }

    /// Asks the writer for a folder, beginning at `start`.
    private func pick(_ kind: Picking, from start: URL?) {
        picking = kind
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        picker.directoryURL = start
        picker.delegate = self
        present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        if let url = urls.first {
            switch picking {
            case .vault:
                let opened = try? Places.rememberVault(url)
                if let opened, let shell = view.subviews.first as? ShellView {
                    shell.openVault(opened)
                } else {
                    show()
                }
            case .syncFolder:
                syncFolder = try? Places.remember(url)
                show()
            }
        }
    }
}

/// What the iPad shows before there is a folder to show.
struct Welcome: View {
    let chooseSyncFolder: () -> Void
    let openFolder: () -> Void

    var body: some View {
        VStack(spacing: 18) {
            Text("Beresta")
                .font(.system(size: 34, weight: .semibold, design: .serif))
            Text("Choose the folder your Mac syncs through, iCloud Drive › Beresta, and your projects come to this iPad and stay in step with the Mac. Or open any folder of notes where it is.")
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 440)
            HStack(spacing: 12) {
                Button("Choose the Sync Folder", action: chooseSyncFolder)
                    .buttonStyle(.borderedProminent)
                Button("Open a Folder", action: openFolder)
                    .buttonStyle(.bordered)
            }
        }
        .padding(40)
    }
}

/// Where Beresta keeps things on the iPad.
enum Places {
    private static let syncKey = "syncFolder"
    private static let vaultKey = "vault"

    /// The projects folder a sync fills: `Projects` in the app's own
    /// folder, made when it is not there.
    static func projects() -> URL {
        let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let projects = documents.appendingPathComponent("Projects", isDirectory: true)
        try? FileManager.default.createDirectory(at: projects, withIntermediateDirectories: true)
        return projects
    }

    /// The folder open as the vault: in development, the folder
    /// `BERESTA_VAULT` names; else the folder the writer last opened, if it
    /// can still be had; else the projects folder, once there is a sync
    /// folder to fill it from.
    static func vault(syncFolder: URL?) -> URL? {
        var vault: URL?
        if let path = ProcessInfo.processInfo.environment["BERESTA_VAULT"] {
            vault = URL(fileURLWithPath: path, isDirectory: true)
        } else if let opened = resolve(vaultKey) {
            vault = opened
        } else if syncFolder != nil {
            vault = projects()
        }
        return vault
    }

    /// The sync folder chosen before, its access begun, if it can still be
    /// had.
    static func syncFolder() -> URL? {
        resolve(syncKey)
    }

    /// Keeps `url` as the sync folder for the next launch, and begins
    /// access to it.
    static func remember(_ url: URL) throws -> URL {
        try keep(url, as: syncKey)
    }

    /// Keeps `url` as the vault for the next launch, and begins access to
    /// it.
    static func rememberVault(_ url: URL) throws -> URL {
        try keep(url, as: vaultKey)
    }

    private static func keep(_ url: URL, as key: String) throws -> URL {
        _ = url.startAccessingSecurityScopedResource()
        let bookmark = try url.bookmarkData()
        UserDefaults.standard.set(bookmark, forKey: key)
        return url
    }

    /// The folder kept under `key`, its access begun, if it can still be
    /// had.
    private static func resolve(_ key: String) -> URL? {
        var url: URL?
        if let bookmark = UserDefaults.standard.data(forKey: key) {
            var isStale = false
            url = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &isStale)
            if let found = url, found.startAccessingSecurityScopedResource() || isInside(found) {
                if isStale {
                    url = try? keep(found, as: key)
                }
            } else {
                url = nil
            }
        }
        return url
    }

    /// Whether `url` is in the app's own folder, which needs no access
    /// begun.
    private static func isInside(_ url: URL) -> Bool {
        let home = URL(fileURLWithPath: NSHomeDirectory()).resolvingSymlinksInPath().path
        return url.resolvingSymlinksInPath().path.hasPrefix(home)
    }
}
