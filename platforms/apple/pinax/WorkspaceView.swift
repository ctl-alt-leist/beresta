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
    /// The frames are drawn here, one at a time.
    private let drawing = DispatchQueue(label: "org.pinax.draw", qos: .userInteractive)
    /// Whether a frame is being drawn, and whether another was asked for
    /// meanwhile; both kept on the main thread.
    private var isDrawing = false
    private var isAskedAgain = false
    /// Where the drag was at its last step, to scroll by the difference.
    private var dragged: CGPoint = .zero
    /// When the drag last moved the page.
    private var lastMoved: CFTimeInterval = 0
    /// The glide after a flick.
    private lazy var momentum = Momentum { [weak self] point, amount in
        self?.shell?.scroll(x: Float(point.x), y: Float(point.y), amount: Float(amount))
        self?.redraw()
    }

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
            momentum.stop()
        }
        // The page follows the finger: a drag upward scrolls down.
        let amount = Float(dragged.y - moved.y)
        dragged = moved
        if amount != 0 {
            lastMoved = CACurrentMediaTime()
        }
        shell?.scroll(x: Float(point.x), y: Float(point.y), amount: amount)
        redraw()
        // The page keeps going as the finger left it, and slows; a finger
        // that came to rest before it lifted leaves the page where it is,
        // whatever speed the gesture still reports from before the rest.
        let hasRested = CACurrentMediaTime() - lastMoved > Momentum.rest
        if gesture.state == .ended, !hasRested {
            momentum.start(at: point, speed: -gesture.velocity(in: self).y)
        }
    }

    /// A touch catches a page still gliding.
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        momentum.stop()
        super.touchesBegan(touches, with: event)
    }

    /// Draws the view again, away from the main thread, so touches are
    /// taken as they come rather than behind a frame. One frame is drawn at
    /// a time; asked for meanwhile, another follows it, showing the latest.
    private func redraw() {
        if isDrawing {
            isAskedAgain = true
        } else if let shell {
            isDrawing = true
            isAskedAgain = false
            drawing.async { [weak self] in
                let result = Result { try shell.frame() }
                let image = (try? result.get()).flatMap(Self.image)
                DispatchQueue.main.async {
                    self?.show(image, failure: result)
                }
            }
        }
    }

    /// Shows a frame drawn, and draws the next if one was asked for.
    private func show(_ image: CGImage?, failure result: Result<Frame, Error>) {
        if case .failure(let error) = result {
            print("pinax: \(error)")
        }
        layer.contents = image
        layer.contentsScale = window?.screen.scale ?? 2
        isDrawing = false
        lightTimer?.invalidate()
        if let wait = shell?.nextRedrawIn() {
            lightTimer = Timer.scheduledTimer(withTimeInterval: wait + 0.01, repeats: false) {
                [weak self] _ in self?.redraw()
            }
        }
        if isAskedAgain {
            redraw()
        }
    }

    /// The frame's RGBA pixels as an image the layer can show.
    private static func image(of frame: Frame) -> CGImage? {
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

/// The glide of a page after the finger lifts: it goes on at the speed the
/// finger left it, losing speed as a scroll view on iPadOS does, until it
/// is barely moving, a touch catching it sooner.
final class Momentum {
    /// The share of its speed the glide keeps each millisecond, as
    /// `UIScrollView.DecelerationRate.normal`.
    static let keptPerMillisecond = 0.998
    /// Below this speed, in points a second, the glide stops.
    static let least: CGFloat = 20
    /// A flick slower than this does not glide.
    static let leastToStart: CGFloat = 60
    /// A finger still this long, in seconds, before it lifts has stopped
    /// the page, and it does not glide.
    static let rest: CFTimeInterval = 0.1

    private let scroll: (CGPoint, CGFloat) -> Void
    private var link: CADisplayLink?
    private var speed: CGFloat = 0
    private var point: CGPoint = .zero
    private var last: CFTimeInterval = 0

    /// Glides by calling `scroll` with the point and the points to scroll
    /// by, downward when positive.
    init(scroll: @escaping (CGPoint, CGFloat) -> Void) {
        self.scroll = scroll
    }

    /// Glides from `point` at `speed` points a second, downward when
    /// positive.
    func start(at point: CGPoint, speed: CGFloat) {
        stop()
        if abs(speed) >= Self.leastToStart {
            self.point = point
            self.speed = speed
            last = CACurrentMediaTime()
            let link = CADisplayLink(target: self, selector: #selector(step))
            link.add(to: .main, forMode: .common)
            self.link = link
        }
    }

    /// Stops the glide.
    func stop() {
        link?.invalidate()
        link = nil
        speed = 0
    }

    /// One step: as far as the speed goes in the time since the last,
    /// however long a frame took to draw, the speed falling meanwhile.
    @objc private func step(_ link: CADisplayLink) {
        let now = CACurrentMediaTime()
        let elapsed = now - last
        last = now
        let kept = CGFloat(pow(Self.keptPerMillisecond, 1000 * elapsed))
        // The distance covered while the speed fell from `speed` to
        // `speed * kept`: the integral of the decay over the step.
        let distance = speed * (kept - 1) / CGFloat(log(Self.keptPerMillisecond) * 1000)
        speed *= kept
        if abs(speed) < Self.least {
            stop()
        } else {
            scroll(point, distance)
        }
    }
}
