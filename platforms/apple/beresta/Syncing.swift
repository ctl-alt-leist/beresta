// Syncing on the iPad: when the app opens, when it comes back to the front,
// and each minute while it is in front, one sync at a time, away from the
// main thread.

import Foundation
import UIKit

final class Syncing {
    /// How often a sync runs while the app is in front.
    static let interval: TimeInterval = 60

    private let shell: Shell
    private let folder: URL
    private let synced: () -> Void
    private let queue = DispatchQueue(label: "org.beresta.sync", qos: .utility)
    private var isSyncing = false
    private var timer: Timer?
    private var observers: [NSObjectProtocol] = []

    /// Syncs `shell`'s vault through `folder`, calling `synced` on the main
    /// thread after each sync.
    init(shell: Shell, folder: URL, synced: @escaping () -> Void) {
        self.shell = shell
        self.folder = folder
        self.synced = synced
        let center = NotificationCenter.default
        observers.append(center.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            self?.start()
        })
        observers.append(center.addObserver(
            forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            self?.timer?.invalidate()
            self?.shell.save()
        })
        start()
    }

    deinit {
        timer?.invalidate()
        observers.forEach(NotificationCenter.default.removeObserver)
    }

    /// Syncs now, as the writer opening or returning to Beresta asks, and
    /// each minute after, quietly.
    private func start() {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: Self.interval, repeats: true) { [weak self] _ in
            self?.syncNow(isAsked: false)
        }
        syncNow(isAsked: true)
    }

    /// Syncs, unless a sync is under way; `isAsked` lights the light even
    /// when nothing changes.
    func syncNow(isAsked: Bool) {
        if !isSyncing {
            isSyncing = true
            let shell = shell
            let folder = folder
            // The light turns amber if the sync is still running then.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.55) { [weak self] in
                self?.synced()
            }
            queue.async { [weak self] in
                Cloud.bringDown(folder)
                let result = Result { try shell.sync(folder: folder.path, isAsked: isAsked) }
                if case .failure(let error) = result {
                    writeLog(line: "sync: \(error)")
                }
                DispatchQueue.main.async {
                    self?.isSyncing = false
                    self?.synced()
                }
            }
        }
    }
}

/// iCloud Drive on the iPad keeps a file it has not brought down as a hidden
/// placeholder, `.name.icloud`, which cannot be read in its place.
enum Cloud {
    /// The longest a sync waits for iCloud to bring files down.
    static let patience: TimeInterval = 30

    /// Asks iCloud to bring down every file under `folder` that it holds
    /// only as a placeholder, and waits until they are here, or a while.
    static func bringDown(_ folder: URL) {
        let deadline = Date().addingTimeInterval(patience)
        var waiting = placeholders(in: folder)
        for file in waiting {
            try? FileManager.default.startDownloadingUbiquitousItem(at: file)
        }
        while !waiting.isEmpty && Date() < deadline {
            Thread.sleep(forTimeInterval: 0.25)
            waiting = waiting.filter { !FileManager.default.fileExists(atPath: $0.path) }
        }
    }

    /// The files under `folder` that iCloud holds only as placeholders, by
    /// the names they will have once brought down.
    private static func placeholders(in folder: URL) -> [URL] {
        let items = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)
        var found: [URL] = []
        while let item = items?.nextObject() as? URL {
            let name = item.lastPathComponent
            if name.hasPrefix("."), name.hasSuffix(".icloud") {
                let real = String(name.dropFirst().dropLast(".icloud".count))
                found.append(item.deletingLastPathComponent().appendingPathComponent(real))
            }
        }
        return found
    }
}
