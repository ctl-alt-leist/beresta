// The menu bar, built from the menus the engine lays out, the same as the
// Mac's: each item a command whose choice the workspace makes, marked as
// the workspace says, with the key the Mac shows for it.

import UIKit

enum Menus {
    /// The system's menus that beresta's own take the place of.
    private static let replaced: [UIMenu.Identifier] = [.file, .edit, .format, .view]

    /// Puts beresta's menus into the menu bar, after the app's own.
    static func build(into builder: UIMenuBuilder) {
        for identifier in replaced {
            builder.remove(menu: identifier)
        }
        let home = UICommand(title: "Projects", action: #selector(RootController.goHome))
        builder.insertChild(UIMenu(options: .displayInline, children: [home]), atEndOfMenu: .application)
        var after = UIMenu.Identifier.application
        for menu in tree(menus(), depth: 0) {
            builder.insertSibling(menu, afterMenu: after)
            after = menu.identifier
        }
    }

    /// The menus as touch reaches them, from the sidebar's ⋯: `home`, back
    /// to the projects, then the menu bar's own menus.
    static func touch(home: UIAction) -> UIMenu {
        let first = UIMenu(options: .displayInline, children: [home])
        return UIMenu(children: [first] + tree(menus(), depth: 0))
    }

    /// The menus `lines` lay out, from their titles at `depth` of their
    /// paths: a run of lines between separators is set inline, so iPadOS
    /// draws a line between runs.
    private static func tree(_ lines: [MenuLine], depth: Int) -> [UIMenu] {
        var menus: [UIMenu] = []
        var k = 0
        while k < lines.count {
            let title = lines[k].path[depth]
            var within: [MenuLine] = []
            while k < lines.count, lines[k].path[depth] == title {
                within.append(lines[k])
                k += 1
            }
            let identifier = UIMenu.Identifier("org.beresta.menu." + within[0].path[...depth].joined(separator: "."))
            menus.append(UIMenu(title: title, identifier: identifier, children: children(within, depth: depth + 1)))
        }
        return menus
    }

    /// What a menu holds: its own lines, and its menus within, in order,
    /// in runs between its separators.
    private static func children(_ lines: [MenuLine], depth: Int) -> [UIMenuElement] {
        var runs: [[UIMenuElement]] = [[]]
        var k = 0
        while k < lines.count {
            let line = lines[k]
            if line.path.count > depth {
                // A menu within: every line that follows in it.
                var within: [MenuLine] = []
                while k < lines.count, lines[k].path.count > depth, lines[k].path[depth] == line.path[depth] {
                    within.append(lines[k])
                    k += 1
                }
                runs[runs.count - 1].append(contentsOf: tree(within, depth: depth) as [UIMenuElement])
            } else {
                switch line.kind {
                case .separator:
                    runs.append([])
                case .profiles:
                    runs[runs.count - 1].append(profiles)
                case .stops:
                    runs[runs.count - 1].append(stops)
                case .themes:
                    runs[runs.count - 1].append(themes)
                case .item, .mark:
                    runs[runs.count - 1].append(command(line))
                }
                k += 1
            }
        }
        let filled = runs.filter { !$0.isEmpty }
        return filled.count == 1
            ? filled[0]
            : filled.map { UIMenu(title: "", options: .displayInline, children: $0) }
    }

    /// The command of an item: a key command when it shows a key.
    private static func command(_ line: MenuLine) -> UIMenuElement {
        let action = #selector(ShellView.choose(_:))
        let choice = NSNumber(value: line.choice)
        if let shortcut = line.shortcut {
            return UIKeyCommand(
                title: line.title,
                action: action,
                input: Keys.input(of: shortcut),
                modifierFlags: Keys.flags(of: shortcut),
                propertyList: choice
            )
        }
        return UICommand(title: line.title, action: action, propertyList: choice)
    }

    /// The theme's stops, read each time the menu opens, the one the slider
    /// rests on marked.
    private static var stops: UIMenuElement {
        UIDeferredMenuElement.uncached { completion in
            let listed = ShellView.current?.stops() ?? []
            completion(listed.enumerated().map { n, stop in
                UIAction(title: stop.title, state: stop.isMarked ? .on : .off) { _ in
                    ShellView.current?.chooseStop(n)
                }
            })
        }
    }

    /// The themes offered, read each time the menu opens, the one in force
    /// marked, each group after beresta's own under its heading.
    private static var themes: UIMenuElement {
        UIDeferredMenuElement.uncached { completion in
            let listed = ShellView.current?.themes() ?? []
            var groups: [(String, [UIMenuElement])] = []
            for (n, theme) in listed.enumerated() {
                let item = UIAction(title: theme.title, state: theme.isMarked ? .on : .off) { _ in
                    ShellView.current?.chooseTheme(n)
                }
                if groups.last?.0 == theme.heading {
                    groups[groups.count - 1].1.append(item)
                } else {
                    groups.append((theme.heading, [item]))
                }
            }
            completion(groups.map { UIMenu(title: $0.0, options: .displayInline, children: $0.1) })
        }
    }

    /// The open note's project's profiles, read each time the menu opens,
    /// under headings of where each is kept.
    private static var profiles: UIMenuElement {
        UIDeferredMenuElement.uncached { completion in
            let listed = ShellView.current?.profiles() ?? []
            var groups: [(String, [UIMenuElement])] = []
            for (n, profile) in listed.enumerated() {
                let item = UIAction(title: profile.title, state: profile.isMarked ? .on : .off) { _ in
                    ShellView.current?.chooseProfile(n)
                }
                if groups.last?.0 == profile.heading {
                    groups[groups.count - 1].1.append(item)
                } else {
                    groups.append((profile.heading, [item]))
                }
            }
            let elements: [UIMenuElement] = listed.isEmpty
                ? [UIAction(title: "No profiles in this project", attributes: .disabled) { _ in }]
                : groups.map { UIMenu(title: $0.0, options: .displayInline, children: $0.1) }
            completion(elements)
        }
    }
}

/// The iPad's keys as the engine reads them.
enum Keys {
    /// The engine's names for the keys it names, by the keyboard's codes.
    private static let named: [UIKeyboardHIDUsage: String] = [
        .keyboardReturnOrEnter: "Enter",
        .keypadEnter: "Enter",
        .keyboardEscape: "Escape",
        .keyboardDeleteOrBackspace: "Backspace",
        .keyboardDeleteForward: "Delete",
        .keyboardTab: "Tab",
        .keyboardSpacebar: "Space",
        .keyboardLeftArrow: "ArrowLeft",
        .keyboardRightArrow: "ArrowRight",
        .keyboardUpArrow: "ArrowUp",
        .keyboardDownArrow: "ArrowDown",
        .keyboardHome: "Home",
        .keyboardEnd: "End",
        .keyboardPageUp: "PageUp",
        .keyboardPageDown: "PageDown",
    ]

    /// A key pressed, as the engine reads it.
    static func press(of key: UIKey) -> KeyPress {
        let flags = key.modifierFlags
        let name = named[key.keyCode]
        let isCommand = flags.contains(.command) || flags.contains(.control)
        let typed = name == "Space" ? " " : (name == nil && !isCommand ? key.characters : "")
        return KeyPress(
            key: name ?? key.charactersIgnoringModifiers.lowercased(),
            text: typed.isEmpty ? nil : typed,
            shift: flags.contains(.shift),
            control: flags.contains(.control),
            alt: flags.contains(.alternate),
            command: flags.contains(.command)
        )
    }

    /// What a key command listens for, for the key a menu item shows.
    static func input(of shortcut: KeyPress) -> String {
        let inputs: [String: String] = [
            "Enter": "\r",
            "Escape": UIKeyCommand.inputEscape,
            "Tab": "\t",
            "Space": " ",
            "ArrowLeft": UIKeyCommand.inputLeftArrow,
            "ArrowRight": UIKeyCommand.inputRightArrow,
            "ArrowUp": UIKeyCommand.inputUpArrow,
            "ArrowDown": UIKeyCommand.inputDownArrow,
            "Home": UIKeyCommand.inputHome,
            "End": UIKeyCommand.inputEnd,
            "PageUp": UIKeyCommand.inputPageUp,
            "PageDown": UIKeyCommand.inputPageDown,
        ]
        return inputs[shortcut.key] ?? shortcut.key
    }

    /// The modifiers a menu item's key is shown with.
    static func flags(of shortcut: KeyPress) -> UIKeyModifierFlags {
        var flags: UIKeyModifierFlags = []
        if shortcut.shift { flags.insert(.shift) }
        if shortcut.control { flags.insert(.control) }
        if shortcut.alt { flags.insert(.alternate) }
        if shortcut.command { flags.insert(.command) }
        return flags
    }
}
