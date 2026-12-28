//! The macOS menu bar, built from the menus the workspace library lays out.
//! Every other shell draws the same menus in its own way.

#[cfg(target_os = "macos")]
pub use bar::Menus;

#[cfg(target_os = "macos")]
mod bar {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{
        AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem,
        Submenu,
    };
    use std::sync::{Arc, Mutex};

    use beresta::project::profile::{Collection, Listed};
    use beresta::theme::Source;
    use beresta_app::keys::Key;
    use beresta_app::menus::{Choice, Deed, Entry, layout};
    use beresta_app::workspace::Shown;

    /// The menu bar, kept alive while the app runs, with its marked items
    /// and the menu of profiles, refilled as the open note's project
    /// changes.
    pub struct Menus {
        _menu: Menu,
        marks: Vec<(CheckMenuItem, Choice)>,
        choices: Arc<Mutex<Vec<(MenuId, Choice)>>>,
        profiles: Option<Submenu>,
        profile_items: Vec<(CheckMenuItem, usize)>,
        profile_headings: Vec<MenuItem>,
        profile_rules: Vec<PredefinedMenuItem>,
        profile_names: Option<Vec<Listed>>,
        stops: Option<(Submenu, usize)>,
        stop_items: Vec<CheckMenuItem>,
        stop_names: Option<Vec<String>>,
        themes: Option<Submenu>,
        theme_items: Vec<(CheckMenuItem, usize)>,
        theme_headings: Vec<MenuItem>,
        theme_rules: Vec<PredefinedMenuItem>,
        theme_names: Option<Vec<(String, Source)>>,
        marked: Option<Shown>,
    }

    /// What building the menus gathers: each item's choice, by its id, the
    /// marked items, and the menu of profiles.
    #[derive(Default)]
    struct Built {
        choices: Vec<(MenuId, Choice)>,
        marks: Vec<(CheckMenuItem, Choice)>,
        profiles: Option<Submenu>,
        stops: Option<(Submenu, usize)>,
        themes: Option<Submenu>,
    }

    impl Menus {
        /// Builds the menu bar and makes it the app's, sending each choice
        /// to `send` as it is made.
        pub fn install(send: impl Fn(Choice) + Send + Sync + 'static) -> Self {
            let menu = Menu::new();
            let mut built = Built::default();

            let app = Submenu::new(beresta_app::TITLE, true);
            let quit = MenuItem::new(
                format!("Quit {}", beresta_app::TITLE),
                true,
                Some(Accelerator::new(Some(Modifiers::SUPER), Code::KeyQ)),
            );
            built.choices.push((quit.id().clone(), Choice::Quit));
            let about = AboutMetadata {
                name: Some(beresta_app::TITLE.to_owned()),
                version: Some(env!("CARGO_PKG_VERSION").to_owned()),
                ..AboutMetadata::default()
            };
            append(
                &app,
                &PredefinedMenuItem::about(
                    Some(&format!("About {}", beresta_app::TITLE)),
                    Some(about),
                ),
            );
            append(&app, &PredefinedMenuItem::separator());
            add(
                &app,
                &Entry::Item("Settings…", Choice::Settings),
                &mut built,
            );
            append(&app, &PredefinedMenuItem::separator());
            append(&app, &PredefinedMenuItem::services(None));
            append(&app, &PredefinedMenuItem::separator());
            append(
                &app,
                &PredefinedMenuItem::hide(Some(&format!("Hide {}", beresta_app::TITLE))),
            );
            append(&app, &PredefinedMenuItem::hide_others(None));
            append(&app, &PredefinedMenuItem::show_all(None));
            append(&app, &PredefinedMenuItem::separator());
            append(&app, &quit);
            append_menu(&menu, &app);

            for (title, entries) in layout() {
                let submenu = Submenu::new(title, true);
                // Minimize is left out: its ⌘M is math's.
                if title == "Window" {
                    append(&submenu, &PredefinedMenuItem::maximize(None));
                    append(&submenu, &PredefinedMenuItem::separator());
                }
                for entry in &entries {
                    add(&submenu, entry, &mut built);
                }
                if title == "View" {
                    append(&submenu, &PredefinedMenuItem::separator());
                    append(&submenu, &PredefinedMenuItem::fullscreen(None));
                }
                if title == "Window" {
                    append(&submenu, &PredefinedMenuItem::separator());
                    append(&submenu, &PredefinedMenuItem::bring_all_to_front(None));
                    submenu.set_as_windows_menu_for_nsapp();
                }
                append_menu(&menu, &submenu);
            }

            let choices = Arc::new(Mutex::new(built.choices));
            let known = Arc::clone(&choices);
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let chosen = known.lock().ok().and_then(|known| {
                    known
                        .iter()
                        .find(|(item, _)| *item == event.id)
                        .map(|(_, choice)| *choice)
                });
                if let Some(choice) = chosen {
                    send(choice);
                }
            }));
            menu.init_for_nsapp();

            Self {
                _menu: menu,
                marks: built.marks,
                choices,
                profiles: built.profiles,
                profile_items: Vec::new(),
                profile_headings: Vec::new(),
                profile_rules: Vec::new(),
                profile_names: None,
                stops: built.stops,
                stop_items: Vec::new(),
                stop_names: None,
                themes: built.themes,
                theme_items: Vec::new(),
                theme_headings: Vec::new(),
                theme_rules: Vec::new(),
                theme_names: None,
                marked: None,
            }
        }

        /// Fills the menu of profiles with `profiles`, the open note's
        /// project's, each under a heading of where it is kept, when they
        /// differ from those it holds.
        pub fn show_profiles(&mut self, profiles: &[Listed]) {
            let is_new = self.profile_names.as_deref() != Some(profiles);
            if let (true, Some(submenu)) = (is_new, &self.profiles) {
                for (item, _) in self.profile_items.drain(..) {
                    drop(submenu.remove(&item));
                }
                for heading in self.profile_headings.drain(..) {
                    drop(submenu.remove(&heading));
                }
                for rule in self.profile_rules.drain(..) {
                    drop(submenu.remove(&rule));
                }
                let mut choices = self.choices.lock().ok();
                if let Some(choices) = choices.as_mut() {
                    choices.retain(|(_, choice)| !matches!(choice, Choice::Profile(_)));
                }
                for collection in [Collection::Beresta, Collection::User, Collection::External] {
                    let held = profiles
                        .iter()
                        .enumerate()
                        .filter(|(_, listed)| listed.collection == collection);
                    for (k, (n, listed)) in held.enumerate() {
                        if k == 0 {
                            if !self.profile_headings.is_empty() {
                                let rule = PredefinedMenuItem::separator();
                                append(submenu, &rule);
                                self.profile_rules.push(rule);
                            }
                            let heading = MenuItem::new(collection.title(), false, None);
                            append(submenu, &heading);
                            self.profile_headings.push(heading);
                        }
                        let item = CheckMenuItem::new(&listed.title, true, false, None);
                        if let Some(choices) = choices.as_mut() {
                            choices.push((item.id().clone(), Choice::Profile(n)));
                        }
                        append(submenu, &item);
                        self.profile_items.push((item, n));
                    }
                }
                if profiles.is_empty() {
                    let empty = MenuItem::new("No profiles in this project", false, None);
                    append(submenu, &empty);
                    self.profile_headings.push(empty);
                }
                self.profile_names = Some(profiles.to_vec());
                // The new items are marked afresh.
                self.marked = None;
            }
        }

        /// Fills the theme's place in the Appearance menu with its stops,
        /// `names` from dark to light, when they differ from those it holds.
        pub fn show_stops(&mut self, names: &[String]) {
            let is_new = self.stop_names.as_deref() != Some(names);
            if let (true, Some((submenu, at))) = (is_new, &self.stops) {
                for item in self.stop_items.drain(..) {
                    drop(submenu.remove(&item));
                }
                let mut choices = self.choices.lock().ok();
                if let Some(choices) = choices.as_mut() {
                    choices.retain(|(_, choice)| !matches!(choice, Choice::Appearance(_)));
                }
                for (n, name) in names.iter().enumerate() {
                    let item = CheckMenuItem::new(name, true, false, None);
                    if let Some(choices) = choices.as_mut() {
                        choices.push((item.id().clone(), Choice::Appearance(n)));
                    }
                    drop(submenu.insert(&item, at + n));
                    self.stop_items.push(item);
                }
                self.stop_names = Some(names.to_vec());
                // The new items are marked afresh.
                self.marked = None;
            }
        }

        /// Fills the menu of themes with `themes`, by name and where each is
        /// kept, in the order they are offered, each group after the first
        /// under its heading, when they differ from those it holds.
        pub fn show_themes(&mut self, themes: &[(String, Source)]) {
            let is_new = self.theme_names.as_deref() != Some(themes);
            if let (true, Some(submenu)) = (is_new, &self.themes) {
                for (item, _) in self.theme_items.drain(..) {
                    drop(submenu.remove(&item));
                }
                for heading in self.theme_headings.drain(..) {
                    drop(submenu.remove(&heading));
                }
                for rule in self.theme_rules.drain(..) {
                    drop(submenu.remove(&rule));
                }
                let mut choices = self.choices.lock().ok();
                if let Some(choices) = choices.as_mut() {
                    choices.retain(|(_, choice)| !matches!(choice, Choice::Theme(_)));
                }
                for (n, (name, source)) in themes.iter().enumerate() {
                    let is_first_of_group = n > 0 && themes[n - 1].1 != *source;
                    if is_first_of_group {
                        let rule = PredefinedMenuItem::separator();
                        append(submenu, &rule);
                        self.theme_rules.push(rule);
                        let heading = MenuItem::new(source.heading(), false, None);
                        append(submenu, &heading);
                        self.theme_headings.push(heading);
                    }
                    let item = CheckMenuItem::new(name, true, false, None);
                    if let Some(choices) = choices.as_mut() {
                        choices.push((item.id().clone(), Choice::Theme(n)));
                    }
                    append(submenu, &item);
                    self.theme_items.push((item, n));
                }
                self.theme_names = Some(themes.to_vec());
                // The new items are marked afresh.
                self.marked = None;
            }
        }

        /// Marks the items that choose what `shown` shows, and only those.
        pub fn show(&mut self, shown: Shown) {
            if self.marked != Some(shown) {
                for (item, choice) in &self.marks {
                    item.set_checked(choice.is_marked(shown).unwrap_or(false));
                }
                for (item, n) in &self.profile_items {
                    item.set_checked(Choice::Profile(*n).is_marked(shown).unwrap_or(false));
                }
                for (n, item) in self.stop_items.iter().enumerate() {
                    item.set_checked(Choice::Appearance(n).is_marked(shown).unwrap_or(false));
                }
                for (item, n) in &self.theme_items {
                    item.set_checked(Choice::Theme(*n).is_marked(shown).unwrap_or(false));
                }
                self.marked = Some(shown);
            }
        }
    }

    /// Adds `entry` to `submenu`, gathering what it holds into `built`.
    fn add(submenu: &Submenu, entry: &Entry, built: &mut Built) {
        match entry {
            Entry::Item(text, choice) => {
                let item = MenuItem::new(text, true, accelerator(&choice.deed()));
                built.choices.push((item.id().clone(), *choice));
                append(submenu, &item);
            }
            Entry::Mark(text, choice) => {
                let item = CheckMenuItem::new(text, true, false, accelerator(&choice.deed()));
                built.choices.push((item.id().clone(), *choice));
                append(submenu, &item);
                built.marks.push((item, *choice));
            }
            Entry::Menu(title, entries) => {
                let inner = Submenu::new(title, true);
                for entry in entries {
                    add(&inner, entry, built);
                }
                append(submenu, &inner);
            }
            Entry::Separator => append(submenu, &PredefinedMenuItem::separator()),
            Entry::Profiles => built.profiles = Some(submenu.clone()),
            Entry::Stops => built.stops = Some((submenu.clone(), submenu.items().len())),
            Entry::Themes => built.themes = Some(submenu.clone()),
        }
    }

    fn append(submenu: &Submenu, item: &dyn muda::IsMenuItem) {
        // Appending fails only for an item already in another menu, which
        // a fresh item never is.
        drop(submenu.append(item));
    }

    fn append_menu(menu: &Menu, submenu: &Submenu) {
        drop(menu.append(submenu));
    }

    /// The key an item shows: the one whose press it replays.
    fn accelerator(deed: &Deed) -> Option<Accelerator> {
        deed.shown_key().and_then(|press| match &press.key {
            Key::Character(key) => super::code(key)
                .map(|code| Accelerator::new(Some(modifiers(press.modifiers)), code)),
            _ => None,
        })
    }

    fn modifiers(held: beresta_app::keys::Modifiers) -> Modifiers {
        let pairs = [
            (held.command, Modifiers::SUPER),
            (held.control, Modifiers::CONTROL),
            (held.shift, Modifiers::SHIFT),
            (held.alt, Modifiers::ALT),
        ];
        pairs
            .iter()
            .filter(|(is_held, _)| *is_held)
            .fold(Modifiers::empty(), |all, (_, modifier)| all | *modifier)
    }
}

/// The physical key a menu shows for the key named `key`.
#[cfg(target_os = "macos")]
fn code(key: &str) -> Option<muda::accelerator::Code> {
    use muda::accelerator::Code;
    let letters = [
        Code::KeyA,
        Code::KeyB,
        Code::KeyC,
        Code::KeyD,
        Code::KeyE,
        Code::KeyF,
        Code::KeyG,
        Code::KeyH,
        Code::KeyI,
        Code::KeyJ,
        Code::KeyK,
        Code::KeyL,
        Code::KeyM,
        Code::KeyN,
        Code::KeyO,
        Code::KeyP,
        Code::KeyQ,
        Code::KeyR,
        Code::KeyS,
        Code::KeyT,
        Code::KeyU,
        Code::KeyV,
        Code::KeyW,
        Code::KeyX,
        Code::KeyY,
        Code::KeyZ,
    ];
    let digits = [
        Code::Digit0,
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ];
    let mut characters = key.chars();
    let only = characters.next().filter(|_| characters.next().is_none());

    match only {
        Some(letter @ 'a'..='z') => letters.get(usize::from(letter as u8 - b'a')).copied(),
        Some(digit @ '0'..='9') => digits.get(usize::from(digit as u8 - b'0')).copied(),
        Some('=') => Some(Code::Equal),
        Some('-') => Some(Code::Minus),
        Some('.') => Some(Code::Period),
        Some('\\') => Some(Code::Backslash),
        Some('[') => Some(Code::BracketLeft),
        Some(']') => Some(Code::BracketRight),
        _ => None,
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use beresta_app::keys::Key;
    use beresta_app::menus::{Choice, Entry, layout};

    /// Every item in `entries` and the menus within them, with its text.
    fn items(entries: &[Entry]) -> Vec<(&'static str, Choice)> {
        entries
            .iter()
            .flat_map(|entry| match entry {
                Entry::Item(text, choice) | Entry::Mark(text, choice) => vec![(*text, *choice)],
                Entry::Menu(_, entries) => items(entries),
                Entry::Separator | Entry::Profiles | Entry::Stops | Entry::Themes => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn every_item_with_a_key_shows_one_and_no_two_share_it() {
        let mut shown = Vec::new();
        for (_, entries) in layout() {
            for (text, choice) in items(&entries) {
                if let Some(press) = choice.deed().shown_key() {
                    let Key::Character(key) = &press.key else {
                        panic!("{text} presses a character");
                    };
                    assert!(code(key).is_some(), "{text} shows its key {key}");
                    shown.push((key.clone(), press.modifiers, choice));
                }
            }
        }
        for (n, (key, modifiers, choice)) in shown.iter().enumerate() {
            let clash = shown[n + 1..]
                .iter()
                .find(|(other, held, again)| other == key && held == modifiers && again != choice);
            assert!(clash.is_none(), "{choice:?} and {clash:?} share a key");
        }
    }
}
