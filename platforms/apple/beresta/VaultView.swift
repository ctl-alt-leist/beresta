// Where Beresta opens on the iPad: the projects in its own folder, which
// Files shows as On My iPad › Beresta, filled and kept current through the
// folder in iCloud Drive the writer grants once when turning sync on; and
// whatever folder the writer opens from there, anywhere Files reaches.

import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// The window's one view: the welcome until there is a folder to show,
/// then the workspace over it.
final class RootController: UIViewController, UIDocumentPickerDelegate {
    private var syncFolder: URL? = Places.syncFolder()
    /// What the folder picker is choosing.
    private var picking: Picking = .vault
    /// Whether the projects are shown, though a folder was open.
    private var isHome = false
    /// The projects on the home screen, and the sync that fills them there.
    private let home = HomeModel()
    private var homeSyncing: Syncing?

    private enum Picking {
        case vault
        case syncFolder
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        show()
    }

    /// Shows the workspace over the folder open, or the projects when none
    /// is or the writer went back to them.
    private func show(opening note: URL? = nil, starting: Start? = nil) {
        children.forEach {
            $0.view.removeFromSuperview()
            $0.removeFromParent()
        }
        view.subviews.forEach { $0.removeFromSuperview() }
        homeSyncing = nil
        if !isHome, let vault = Places.vault() {
            let shell = ShellView(
                projects: Places.projects(),
                vault: vault,
                syncFolder: syncFolder,
                opening: note,
                starting: starting,
                // The sidebar's ⋯ and File ▸ Open Vault… go back to the
                // projects, where another folder opens too.
                pickVault: { [weak self] _ in self?.goHome() }
            )
            // Below the status bar, and down to the bottom edge.
            shell.translatesAutoresizingMaskIntoConstraints = false
            view.keyboardLayoutGuide.usesBottomSafeArea = false
            view.addSubview(shell)
            NSLayoutConstraint.activate([
                shell.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
                // Above the keyboard while it shows, so the cursor stays in view.
                shell.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
                shell.leadingAnchor.constraint(equalTo: view.leadingAnchor),
                shell.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            ])
            _ = shell.becomeFirstResponder()
        } else {
            showHome()
        }
    }

    /// The projects, synced while they are shown, so that they arrive here.
    private func showHome() {
        home.syncFolder = syncFolder
        home.reload()
        if let syncFolder {
            let projects = Places.projects()
            let shell = Shell(
                projects: projects.path,
                vault: projects.path,
                width: 100,
                height: 100,
                scale: 1,
                pasteboard: SystemPasteboard()
            )
            homeSyncing = Syncing(shell: shell, folder: syncFolder) { [weak self] in
                self?.home.reload()
            }
        }
        let screen = UIHostingController(rootView: Home(
            model: home,
            open: { [weak self] folder in self?.open(folder) },
            makeProject: { [weak self] name in self?.makeProject(name) },
            openFolder: { [weak self] in self?.pick(.vault) },
            turnOnSync: { [weak self] in self?.pick(.syncFolder) }
        ))
        addChild(screen)
        screen.view.frame = view.bounds
        screen.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(screen.view)
        screen.didMove(toParent: self)
    }

    /// Back to the projects, the open note saved; from the app's menu too.
    @objc func goHome() {
        view.subviews.compactMap { $0 as? ShellView }.forEach { $0.save() }
        isHome = true
        show()
    }

    /// Does what a quick action on the app's icon asks: a new note or the
    /// quick open in the vault last open, a recent project where it was, or
    /// the projects, where a vault is made or opened.
    func perform(_ item: UIApplicationShortcutItem) {
        view.subviews.compactMap { $0 as? ShellView }.forEach { $0.save() }
        switch QuickAction(rawValue: item.type) {
        case .newNote where Places.vault() != nil:
            isHome = false
            show(starting: .newNote)
        case .openNote where Places.vault() != nil:
            isHome = false
            show(starting: .openNote)
        case .recent:
            let vault = (item.userInfo?["vault"] as? String).flatMap(QuickAction.reachable)
            let note = (item.userInfo?["note"] as? String).map { URL(fileURLWithPath: $0) }
            if let vault {
                open(vault, note: note)
            } else {
                goHome()
            }
        default:
            goHome()
        }
    }

    /// Opens `folder` to write in.
    private func open(_ folder: URL, note: URL? = nil) {
        _ = try? Places.rememberVault(folder)
        isHome = false
        show(opening: note)
    }

    /// Makes a project named `name` among the projects and opens its note.
    private func makeProject(_ name: String) {
        let projects = Places.projects()
        do {
            let note = try makeProjectIn(projects: projects.path, name: name, syncFolder: syncFolder?.path)
            let made = URL(fileURLWithPath: note)
            open(made.deletingLastPathComponent(), note: made)
        } catch {
            writeLog(line: "new project: \(error)")
            home.problem = error.localizedDescription
        }
    }

    /// Asks the writer for a folder.
    private func pick(_ kind: Picking) {
        picking = kind
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        picker.delegate = self
        present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        if let url = urls.first {
            switch picking {
            case .vault:
                open(url)
            case .syncFolder:
                // Kept for the next launch when it can be; used now either way.
                do {
                    syncFolder = try Places.remember(url)
                } catch {
                    writeLog(line: "sync folder \(url.path) not kept: \(error)")
                    syncFolder = url
                }
                show()
            }
        }
    }
}

/// The projects on the home screen, read again as a sync brings more.
final class HomeModel: ObservableObject {
    @Published var projects: [URL] = []
    @Published var syncFolder: URL?
    /// Why the last thing asked could not be done.
    @Published var problem: String?

    /// Reads the projects folder's folders, in Files' order.
    func reload() {
        let found = (try? FileManager.default.contentsOfDirectory(
            at: Places.projects(),
            includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles]
        )) ?? []
        projects = found
            .filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
            .sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
    }
}

/// Where Beresta opens on the iPad: the projects in On My iPad › Beresta,
/// a new one, or another folder, and a quiet line saying whether they sync.
struct Home: View {
    @ObservedObject var model: HomeModel
    let open: (URL) -> Void
    let makeProject: (String) -> Void
    let openFolder: () -> Void
    let turnOnSync: () -> Void
    @State private var isNaming = false
    @State private var name = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            HStack(alignment: .firstTextBaseline) {
                Text("Beresta")
                    .font(.system(size: 34, weight: .semibold, design: .serif))
                Spacer()
                Text("On My iPad")
                    .foregroundStyle(.secondary)
            }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(model.projects, id: \.self) { project in
                    Button {
                        open(project)
                    } label: {
                        Label(project.lastPathComponent, systemImage: isLibrary(project) ? "books.vertical" : "folder")
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.vertical, 12)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    Divider()
                }
                if model.projects.isEmpty {
                    Text(model.syncFolder == nil ? "No projects yet." : "No projects yet. The Mac's arrive as they sync.")
                        .foregroundStyle(.secondary)
                }
            }
            HStack {
                Button("New Project") { isNaming = true }
                    .buttonStyle(.borderedProminent)
                Spacer()
                Button("Open Another Folder", action: openFolder)
            }
            Spacer()
            HStack {
                Spacer()
                if let folder = model.syncFolder {
                    Text("Syncing through \(Places.readable(folder))")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                } else {
                    VStack(alignment: .trailing, spacing: 2) {
                        Button("Turn On Sync", action: turnOnSync)
                            .font(.footnote)
                        Text("Then choose iCloud Drive › Beresta, once.")
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
        .frame(maxWidth: 560)
        .padding(40)
        .frame(maxWidth: .infinity)
        .alert("New Project", isPresented: $isNaming) {
            TextField("Name", text: $name)
            Button("Create") {
                makeProject(name)
                name = ""
            }
            Button("Cancel", role: .cancel) { name = "" }
        }
        .alert(
            model.problem ?? "",
            isPresented: Binding(get: { model.problem != nil }, set: { if !$0 { model.problem = nil } })
        ) {
            Button("OK", role: .cancel) {}
        }
    }
}

/// Where Beresta keeps things on the iPad.
enum Places {
    private static let syncKey = "syncFolder"
    private static let vaultKey = "vault"

    /// The projects folder a sync fills: the app's own folder, which Files
    /// shows as On My iPad › Beresta.
    static func projects() -> URL {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    }

    /// The folder open as the vault: in development, the folder
    /// `BERESTA_VAULT` names; else the folder the writer last opened, if it
    /// can still be had.
    static func vault() -> URL? {
        var vault: URL?
        if let path = ProcessInfo.processInfo.environment["BERESTA_VAULT"] {
            vault = URL(fileURLWithPath: path, isDirectory: true)
        } else {
            vault = resolve(vaultKey)
        }
        return vault
    }

    /// A folder named as Files names it: iCloud Drive › Beresta for a
    /// folder in iCloud Drive, else the folder's own name.
    static func readable(_ url: URL) -> String {
        let parts = url.standardizedFileURL.pathComponents
        var name = url.lastPathComponent
        if let drive = parts.firstIndex(of: "com~apple~CloudDocs") {
            name = (["iCloud Drive"] + parts[(drive + 1)...]).joined(separator: " › ")
        }
        return name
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

/// The engine's `makeProject`, by a name the controller's own method does
/// not hide.
private func makeProjectIn(projects: String, name: String, syncFolder: String?) throws -> String {
    try makeProject(projects: projects, name: name, syncFolder: syncFolder)
}

/// Whether `folder` is a library, which opens to its works rather than its
/// notes: it holds `.beresta/library.toml`.
private func isLibrary(_ folder: URL) -> Bool {
    FileManager.default.fileExists(
        atPath: folder.appendingPathComponent(".beresta/library.toml").path)
}

/// The quick actions on the app's icon, which a long press on the home
/// screen shows: a new note, the quick open, and the projects worked in
/// last, as many as the home screen holds.
enum QuickAction: String {
    case newNote = "org.beresta.new-note"
    case openNote = "org.beresta.open-note"
    case recent = "org.beresta.recent"
    case projects = "org.beresta.projects"

    /// How many the home screen shows.
    private static let shown = 4

    /// The actions as they stand: New Note and Open Note with a vault to
    /// write in, else the projects, then the recent projects that can still
    /// be reached.
    static func items() -> [UIApplicationShortcutItem] {
        let leading: [UIApplicationShortcutItem]
        if Places.vault() != nil {
            leading = [
                item(.newNote, "New Note", "square.and.pencil"),
                item(.openNote, "Open Note", "magnifyingglass"),
            ]
        } else {
            leading = [item(.projects, "Projects", "folder")]
        }
        let recent = recentProjects()
            .filter { reachable($0.vault) != nil }
            .prefix(shown - leading.count)
            .map { project in
                var info: [String: NSSecureCoding] = ["vault": project.vault as NSString]
                if let note = project.note {
                    info["note"] = note as NSString
                }
                return UIApplicationShortcutItem(
                    type: QuickAction.recent.rawValue,
                    localizedTitle: project.name,
                    localizedSubtitle: "Recent",
                    icon: UIApplicationShortcutIcon(systemImageName: "clock"),
                    userInfo: info
                )
            }
        return leading + recent
    }

    /// The vault at `path` as a folder the app may open: one among its own
    /// projects, or the vault the writer last chose, whose access it kept.
    static func reachable(_ path: String) -> URL? {
        let real = { (url: URL) in url.resolvingSymlinksInPath().standardizedFileURL.path }
        let wanted = real(URL(fileURLWithPath: path))
        let projects = real(Places.projects())
        var reachable: URL?
        if let vault = Places.vault(), real(vault) == wanted {
            reachable = vault
        } else if wanted == projects || wanted.hasPrefix(projects + "/") {
            reachable = URL(fileURLWithPath: path, isDirectory: true)
        }
        return reachable
    }

    private static func item(_ action: QuickAction, _ title: String, _ symbol: String) -> UIApplicationShortcutItem {
        UIApplicationShortcutItem(
            type: action.rawValue,
            localizedTitle: title,
            localizedSubtitle: nil,
            icon: UIApplicationShortcutIcon(systemImageName: symbol),
            userInfo: nil
        )
    }
}
