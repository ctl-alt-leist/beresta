// The workspace, drawn by the engine: each frame comes back as pixels and is
// shown as the view's image; a tap and a drag are handed back as the Mac's
// press and scroll.

import SwiftUI
import UIKit

struct WorkspaceView: UIViewRepresentable {
    let vault: URL
    let syncFolder: URL?

    func makeUIView(context: Context) -> ShellView {
        ShellView(vault: vault, syncFolder: syncFolder)
    }

    func updateUIView(_ view: ShellView, context: Context) {}
}

final class ShellView: UIView {
    private let vault: URL
    private let syncFolder: URL?
    private var shell: Shell?
    private var syncing: Syncing?
    /// Draws again when the sync light next changes.
    private var lightTimer: Timer?
    /// Where the drag was at its last step, to scroll by the difference.
    private var dragged: CGPoint = .zero

    init(vault: URL, syncFolder: URL?) {
        self.vault = vault
        self.syncFolder = syncFolder
        super.init(frame: .zero)
        backgroundColor = .systemBackground
        layer.contentsGravity = .topLeft
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
        addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(panned)))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("ShellView is made in code")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let size = bounds.size
        let scale = Double(window?.screen.scale ?? 2)
        if size.width > 0, size.height > 0 {
            if let shell {
                shell.resize(width: Float(size.width), height: Float(size.height), scale: scale)
            } else {
                let made = Shell(
                    vault: vault.path,
                    width: Float(size.width),
                    height: Float(size.height),
                    scale: scale
                )
                shell = made
                if let syncFolder {
                    syncing = Syncing(shell: made, folder: syncFolder) { [weak self] in
                        self?.redraw()
                    }
                }
            }
            redraw()
        }
    }

    @objc private func tapped(_ gesture: UITapGestureRecognizer) {
        let point = gesture.location(in: self)
        shell?.tap(x: Float(point.x), y: Float(point.y))
        redraw()
    }

    @objc private func panned(_ gesture: UIPanGestureRecognizer) {
        let point = gesture.location(in: self)
        let moved = gesture.translation(in: self)
        if gesture.state == .began {
            dragged = .zero
        }
        // The page follows the finger: a drag upward scrolls down.
        let amount = Float(dragged.y - moved.y)
        dragged = moved
        shell?.scroll(x: Float(point.x), y: Float(point.y), amount: amount)
        redraw()
    }

    private func redraw() {
        if let shell {
            do {
                let frame = try shell.frame()
                layer.contents = image(of: frame)
                layer.contentsScale = window?.screen.scale ?? 2
                lightTimer?.invalidate()
                if let wait = shell.nextRedrawIn() {
                    lightTimer = Timer.scheduledTimer(withTimeInterval: wait + 0.01, repeats: false) {
                        [weak self] _ in self?.redraw()
                    }
                }
            } catch {
                print("pinax: \(error)")
                layer.contents = nil
            }
        }
    }

    /// The frame's RGBA pixels as an image the layer can show.
    private func image(of frame: Frame) -> CGImage? {
        let width = Int(frame.width)
        let height = Int(frame.height)
        let provider = CGDataProvider(data: Data(frame.pixels) as CFData)
        return provider.flatMap {
            CGImage(
                width: width,
                height: height,
                bitsPerComponent: 8,
                bitsPerPixel: 32,
                bytesPerRow: 4 * width,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
                provider: $0,
                decode: nil,
                shouldInterpolate: false,
                intent: .defaultIntent
            )
        }
    }
}
