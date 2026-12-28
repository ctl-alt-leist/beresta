// The workspace, drawn by the engine straight into the view's Metal layer,
// or, where that cannot be had, given back as pixels and shown as the view's
// image; a tap and a drag are handed back as the Mac's press and scroll, a
// pinch as its zoom, a key and a menu item as its own.

import QuartzCore
import UIKit

final class ShellView: UIView, UIKeyInput {
    /// The workspace in the window, which the menus act on.
    private(set) weak static var current: ShellView?

    private let projects: URL
    private var vault: URL
    private let syncFolder: URL?
    /// Asks the writer for a folder to open as the vault, beginning at the
    /// one given.
    private let pickVault: (URL?) -> Void
    /// The note to open once the workspace is made.
    private let opening: URL?
    /// What a quick action on the app's icon starts with, once the
    /// workspace is made.
    private let starting: Start?
    /// The menus, laid over the sidebar's ⋯ so that a tap there opens
    /// them: the menu bar needs a keyboard or a pointer.
    private let menuButton = UIButton(type: .custom)
    private var shell: Shell?
    /// The zoom step a pinch began at.
    private var pinchStart: UInt32 = 0
    private var syncing: Syncing?
    /// Draws again when the sync light next changes.
    private var lightTimer: Timer?
    /// The frames are drawn here, one at a time.
    private let drawing = DispatchQueue(label: "org.beresta.draw", qos: .userInteractive)
    /// Whether a frame is being drawn, and whether another was asked for
    /// meanwhile; both kept on the main thread.
    private var isDrawing = false
    private var isAskedAgain = false
    /// Whether the engine draws into the layer itself, rather than giving
    /// back pixels.
    private var isLayered = false
    /// Whether a frame has yet been drawn into the layer, told once in the
    /// log.
    private var hasShownLayered = false
    /// Where the drag was at its last step, to scroll by the difference.
    private var dragged: CGPoint = .zero
    /// Whether the pan under way moves the appearance slider.
    private var isSliding = false
    /// When the drag last moved the page.
    private var lastMoved: CFTimeInterval = 0
    /// The glide after a flick.
    private lazy var momentum = Momentum { [weak self] point, amount in
        self?.shell?.scroll(x: Float(point.x), y: Float(point.y), amount: Float(amount))
        self?.redraw()
    }

    init(
        projects: URL,
        vault: URL,
        syncFolder: URL?,
        opening: URL? = nil,
        starting: Start? = nil,
        pickVault: @escaping (URL?) -> Void
    ) {
        self.opening = opening
        self.starting = starting
        self.projects = projects
        self.vault = vault
        self.syncFolder = syncFolder
        self.pickVault = pickVault
        super.init(frame: .zero)
        backgroundColor = .systemBackground
        layer.contentsGravity = .topLeft
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
        addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(panned)))
        addGestureRecognizer(UIPinchGestureRecognizer(target: self, action: #selector(pinched)))
        let home = UIAction(title: "Projects", image: UIImage(systemName: "folder")) { [weak self] _ in
            self?.pickVault(nil)
        }
        menuButton.menu = Menus.touch(home: home)
        menuButton.showsMenuAsPrimaryAction = true
        menuButton.isHidden = true
        addSubview(menuButton)
        Self.current = self
    }

    override var canBecomeFirstResponder: Bool { true }

    /// The engine draws into the view's layer on the GPU, so a frame is
    /// never copied back to memory and up again.
    override class var layerClass: AnyClass { CAMetalLayer.self }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("ShellView is made in code")
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let size = bounds.size
        let scale = Double(window?.screen.scale ?? 2)
        layer.contentsScale = CGFloat(scale)
        if size.width > 0, size.height > 0 {
            if let shell {
                shell.resize(width: Float(size.width), height: Float(size.height), scale: scale)
            } else {
                let made = Shell(
                    projects: projects.path,
                    vault: vault.path,
                    width: Float(size.width),
                    height: Float(size.height),
                    scale: scale,
                    pasteboard: SystemPasteboard()
                )
                shell = made
                attachLayer(to: made)
                made.setWaker(waker: Waking { [weak self] in
                    DispatchQueue.main.async {
                        if self?.shell?.takeInWork() == true {
                            self?.redraw()
                        }
                    }
                })
                if let opening {
                    made.open(path: opening.path)
                }
                if let starting {
                    made.begin(start: starting)
                }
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
        answer()
        // The keyboard comes with the cursor in a note and goes without it,
        // so reading never raises it.
        _ = becomeFirstResponder()
        reloadInputViews()
        redraw()
    }

    // MARK: The on-screen keyboard

    /// No keyboard while reading: an empty view stands in its place, and the
    /// system's keyboard is offered only with the cursor in a note. A
    /// hardware keyboard's keys come through `pressesBegan` either way.
    private let noKeyboard = UIView(frame: .zero)

    override var inputView: UIView? {
        shell?.isEditing() == true ? nil : noKeyboard
    }

    var hasText: Bool { true }

    // Markdown and TeX are typed as written: nothing is corrected, quoted
    // curly, or capitalized behind the writer's back.
    var autocorrectionType: UITextAutocorrectionType = .no
    var autocapitalizationType: UITextAutocapitalizationType = .none
    var smartQuotesType: UITextSmartQuotesType = .no
    var smartDashesType: UITextSmartDashesType = .no
    var spellCheckingType: UITextSpellCheckingType = .no

    func insertText(_ text: String) {
        if text == "\n" {
            _ = shell?.key(press: Self.named("Enter"))
        } else {
            shell?.typeText(text: text)
        }
        redraw()
    }

    func deleteBackward() {
        _ = shell?.key(press: Self.named("Backspace"))
        redraw()
    }

    /// A key the on-screen keyboard means by name, with nothing held.
    private static func named(_ key: String) -> KeyPress {
        KeyPress(key: key, text: nil, shift: false, control: false, alt: false, command: false)
    }

    @objc private func pinched(_ gesture: UIPinchGestureRecognizer) {
        if gesture.state == .began {
            momentum.stop()
            pinchStart = shell?.zoomStep() ?? 0
        }
        shell?.pinch(start: pinchStart, scale: Float(gesture.scale))
        redraw()
    }

    /// A key on a keyboard: the workspace's, or the system's when the
    /// workspace does nothing with it.
    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var unhandled: Set<UIPress> = []
        for press in presses {
            if let key = press.key, shell?.key(press: Keys.press(of: key)) == true {
                answer()
                redraw()
            } else {
                unhandled.insert(press)
            }
        }
        if !unhandled.isEmpty {
            super.pressesBegan(unhandled, with: event)
        }
    }

    /// A menu item chosen.
    @objc func choose(_ sender: UICommand) {
        if let choice = (sender.propertyList as? NSNumber)?.uint32Value, let shell {
            switch shell.choose(choice: choice) {
            case .syncNow:
                syncing?.syncNow(isAsked: true)
            case .nothing:
                break
            }
            answer()
            redraw()
        }
    }

    /// Marks the menu items that choose what is shown.
    override func validate(_ command: UICommand) {
        super.validate(command)
        if command.action == #selector(choose(_:)),
           let choice = (command.propertyList as? NSNumber)?.uint32Value,
           let isMarked = shell?.isMarked(choice: choice) {
            command.state = isMarked ? .on : .off
        }
    }

    /// The open note's project's profiles, for their menu.
    func profiles() -> [ProfileLine] {
        shell?.profiles() ?? []
    }

    /// The theme's stops, for the Appearance menu.
    func stops() -> [StopLine] {
        shell?.stops() ?? []
    }

    /// The themes offered, as the Theme menu lists them.
    func themes() -> [ThemeLine] {
        shell?.themes() ?? []
    }

    /// Puts the theme in place `n` of the Theme menu in force.
    func chooseTheme(_ n: Int) {
        shell?.chooseTheme(n: UInt32(n))
        redraw()
    }

    /// Rests the appearance on the stop in place `n` of the Appearance menu.
    func chooseStop(_ n: Int) {
        shell?.chooseStop(n: UInt32(n))
        redraw()
    }

    /// Sets the notes through the profile in place `n` of their menu.
    func chooseProfile(_ n: Int) {
        shell?.chooseProfile(n: UInt32(n))
        redraw()
    }

    /// Saves the open note, before the view is let go.
    func save() {
        shell?.save()
    }

    /// Opens the folder at `url` as the vault.
    func openVault(_ url: URL) {
        vault = url
        shell?.openVault(vault: url.path)
        redraw()
    }

    /// Does what the workspace asked of the shell: a folder chosen, an
    /// address opened, text copied, a file shown in Files, a PDF exported.
    private func answer() {
        if let wants = shell?.wants() {
            if wants.vault {
                pickVault(shell.map { URL(fileURLWithPath: $0.vault(), isDirectory: true) })
            }
            if let address = wants.address, let url = URL(string: address) {
                UIApplication.shared.open(url)
            }
            if let copy = wants.copy {
                UIPasteboard.general.string = copy
            }
            if let wanted = wants.export {
                export(wanted)
            }
            if let reveal = wants.reveal {
                let folder = URL(fileURLWithPath: reveal).deletingLastPathComponent().path
                let encoded = folder.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? folder
                if let url = URL(string: "shareddocuments://" + encoded) {
                    UIApplication.shared.open(url)
                }
            }
        }
    }

    /// Builds what the export card chose to a PDF away from the main
    /// thread, and offers it to share or save.
    private func export(_ wanted: ExportWanted) {
        if let shell {
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                let result = Result { try shell.export(wanted: wanted) }
                DispatchQueue.main.async {
                    self?.offer(result)
                }
            }
        }
    }

    /// Offers the PDF exported to share or save, or says why there is none.
    private func offer(_ result: Result<String, Error>) {
        let controller: UIViewController
        switch result {
        case .success(let path):
            controller = UIActivityViewController(
                activityItems: [URL(fileURLWithPath: path)],
                applicationActivities: nil
            )
        case .failure(let error):
            writeLog(line: "export: \(error)")
            let alert = UIAlertController(title: "Export", message: "\(error)", preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: "OK", style: .default))
            controller = alert
        }
        controller.popoverPresentationController?.sourceView = self
        controller.popoverPresentationController?.sourceRect = CGRect(x: bounds.midX, y: 0, width: 1, height: 1)
        window?.rootViewController?.present(controller, animated: true)
    }

    @objc private func panned(_ gesture: UIPanGestureRecognizer) {
        let point = gesture.location(in: self)
        let moved = gesture.translation(in: self)
        if gesture.state == .began {
            dragged = .zero
            momentum.stop()
            // A drag that starts on the appearance slider moves it; the
            // finger's first touch, not where the pan was recognized.
            let start = CGPoint(x: point.x - moved.x, y: point.y - moved.y)
            isSliding = shell?.grab(x: Float(start.x), y: Float(start.y)) ?? false
        }
        if isSliding {
            shell?.slide(x: Float(point.x), y: Float(point.y))
            if gesture.state == .ended || gesture.state == .cancelled {
                shell?.letGo()
                isSliding = false
            }
            redraw()
        } else {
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
    }

    /// A touch catches a page still gliding.
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        momentum.stop()
        super.touchesBegan(touches, with: event)
    }

    /// Has the engine draw into the view's layer, its own, held here for the
    /// call; when it cannot, frames come back as pixels instead.
    private func attachLayer(to shell: Shell) {
        if let metal = layer as? CAMetalLayer {
            metal.isOpaque = true
            let address = UInt64(UInt(bitPattern: Unmanaged.passUnretained(metal).toOpaque()))
            do {
                try shell.attachLayer(layer: address)
                isLayered = true
            } catch {
                writeLog(line: "layer: \(error)")
            }
        }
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
            let isLayered = isLayered
            drawing.async { [weak self] in
                if isLayered {
                    let result = Result { try shell.present() }
                    DispatchQueue.main.async {
                        self?.show(nil, failure: result.map { nil })
                    }
                } else {
                    let result = Result { try shell.frame() }
                    let image = (try? result.get()).flatMap(Self.image)
                    DispatchQueue.main.async {
                        self?.show(image, failure: result.map { Optional($0) })
                    }
                }
            }
        }
    }

    /// Shows a frame drawn, as an image when it came back as pixels, and
    /// draws the next if one was asked for.
    private func show(_ image: CGImage?, failure result: Result<Frame?, Error>) {
        let place = shell?.menuPlace()
        menuButton.isHidden = place == nil
        if let place {
            menuButton.frame = CGRect(
                x: CGFloat(place.x), y: CGFloat(place.y),
                width: CGFloat(place.width), height: CGFloat(place.height)
            )
        }
        if case .failure(let error) = result {
            writeLog(line: "frame: \(error)")
            // A layer that cannot be drawn into gives way to pixels.
            if isLayered {
                isLayered = false
                isAskedAgain = true
            }
        }
        if !isLayered {
            layer.contents = image
        } else if !hasShownLayered, case .success = result {
            hasShownLayered = true
            writeLog(line: "layer: frames are drawn straight into the Metal layer")
        }
        // The system's status bar and menus follow the page's polarity.
        let style: UIUserInterfaceStyle = shell?.isDark() == true ? .dark : .light
        if window?.overrideUserInterfaceStyle != style {
            window?.overrideUserInterfaceStyle = style
        }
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

/// What work done beside the main thread calls, from the work's thread.
final class Waking: Waker {
    private let woken: @Sendable () -> Void

    init(_ woken: @escaping @Sendable () -> Void) {
        self.woken = woken
    }

    func wake() {
        woken()
    }
}

/// The iPad's pasteboard, as the engine reaches it.
final class SystemPasteboard: Pasteboard {
    func text() -> String? {
        UIPasteboard.general.string
    }

    func setText(text: String) {
        UIPasteboard.general.string = text
    }
}
