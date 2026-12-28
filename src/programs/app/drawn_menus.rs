//! The menus drawn in the window, where the system gives the app no menu
//! bar of its own: on Linux, and on Windows until its native bar is built.
//! They are the menus the Mac's bar and the iPad's show, from the same
//! [`layout`], opened from the ⋯ in the sidebar's header or with F10, each
//! menu within a menu opening beside the one that holds it.

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;

use crate::keys::{Key, NamedKey};
use crate::menus::{Choice, Entry, IS_APPLE, Press, layout};
use crate::ui::{self, BORDER, HOVER, LabelLook, MUTED, Ui};
use crate::workspace::Shown;

/// A menu's width.
pub const WIDTH: f32 = 250.0;
/// The height of an item.
const ROW: f32 = 24.0;
/// The height of a line between groups.
const SEPARATOR: f32 = 9.0;
/// The space above and below the items.
const PAD: f32 = 5.0;
/// The size of a heading's text, smaller than an item's.
const HEADING_SIZE: f32 = 11.0;
/// How far an item's text stands in from the menu's sides.
const INSET: f32 = 24.0;

/// What the menus list that the layout leaves to the workspace to fill in.
#[derive(Clone, Debug, PartialEq)]
pub struct Lists {
    /// What the workspace shows, for the marks.
    pub shown: Shown,
    /// The open note's project's profiles: where each is kept, and its title.
    pub profiles: Vec<(String, String)>,
    /// The names of the theme's stops.
    pub stops: Vec<String>,
    /// The themes offered: where each is kept, empty for beresta's own, and
    /// its name.
    pub themes: Vec<(String, String)>,
}

/// A line of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// An item that makes a choice: its text, the choice, whether it is
    /// marked (none for one that does something rather than shows it), and
    /// the key that makes the same choice.
    Choose {
        /// What it says.
        title: String,
        /// The choice it makes.
        choice: Choice,
        /// Whether what it shows is shown.
        is_marked: Option<bool>,
        /// The key that makes it, as written beside it.
        key: Option<String>,
    },
    /// A menu within the menu.
    Open {
        /// What it says.
        title: String,
        /// What the menu it opens holds.
        entries: Vec<Entry>,
    },
    /// A line that heads the items below it.
    Heading(String),
    /// A line between groups.
    Separator,
}

impl Row {
    /// Whether the pointer or the arrow keys rest on it.
    fn is_reached(&self) -> bool {
        matches!(self, Self::Choose { .. } | Self::Open { .. })
    }

    /// How tall it is.
    fn height(&self) -> f32 {
        if matches!(self, Self::Separator) {
            SEPARATOR
        } else {
            ROW
        }
    }
}

/// One menu, open.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// Its lines, in order.
    pub rows: Vec<Row>,
    /// Its top-left corner in the window.
    pub origin: (f32, f32),
    /// The line the pointer or the keys rest on.
    pub hovered: Option<usize>,
}

impl Column {
    /// The menu of `rows`, its corner at `point` and kept inside a window
    /// `size` big.
    fn new(rows: Vec<Row>, point: (f32, f32), size: (f32, f32)) -> Self {
        let mut column = Self {
            rows,
            origin: (0.0, 0.0),
            hovered: None,
        };
        let height = column.height();
        column.origin = (
            point.0.min(size.0 - WIDTH).max(0.0),
            point.1.min(size.1 - height).max(0.0),
        );

        column
    }

    /// How tall it is.
    fn height(&self) -> f32 {
        2.0 * PAD + self.rows.iter().map(Row::height).sum::<f32>()
    }

    /// The top of line `n`.
    fn row_top(&self, n: usize) -> f32 {
        self.origin.1 + PAD + self.rows[..n].iter().map(Row::height).sum::<f32>()
    }

    /// Whether `point` is over it.
    fn contains(&self, point: (f32, f32)) -> bool {
        let x = point.0 - self.origin.0;
        let y = point.1 - self.origin.1;

        (0.0..WIDTH).contains(&x) && (0.0..self.height()).contains(&y)
    }

    /// The line at `point` that can be chosen or opened, if one is there.
    fn index_at(&self, point: (f32, f32)) -> Option<usize> {
        let found = (0..self.rows.len()).find(|n| {
            let top = self.row_top(*n);
            (top..top + self.rows[*n].height()).contains(&point.1)
        });

        found.filter(|n| self.contains(point) && self.rows[*n].is_reached())
    }

    /// The next line after `from` that can be chosen or opened, going down
    /// or up and coming round.
    fn step(&self, from: Option<usize>, is_down: bool) -> Option<usize> {
        let count = self.rows.len();
        let start = from.unwrap_or(if is_down { count - 1 } else { 0 });
        let order = (1..=count).map(|k| {
            if is_down {
                (start + k) % count
            } else {
                (start + count - k % count) % count
            }
        });
        let mut reached = order.filter(|n| self.rows[*n].is_reached());

        reached.next()
    }
}

/// What a press or a key on the menus came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// An item was chosen; the menus close.
    Chose(Choice),
    /// The menus stay open, a menu within them perhaps opened or closed.
    Kept,
    /// The menus close with nothing chosen.
    Closed,
}

/// The menus, open: the first lists the menus by title, and each after it
/// is the menu the one before it opened.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnMenus {
    /// The menus open, the first leftmost.
    pub columns: Vec<Column>,
    /// What fills them in.
    lists: Lists,
    /// The window's size, which they stay inside.
    size: (f32, f32),
}

impl DrawnMenus {
    /// The menus, opened with their corner at `point` in a window `size`
    /// big, filled in from `lists`.
    #[must_use]
    pub fn open(lists: Lists, point: (f32, f32), size: (f32, f32)) -> Self {
        let rows = layout()
            .into_iter()
            .map(|(title, entries)| Row::Open {
                title: title.to_owned(),
                entries,
            })
            .collect();

        Self {
            columns: vec![Column::new(rows, point, size)],
            lists,
            size,
        }
    }

    /// Rests on the line at `point`, opening the menu it holds beside it and
    /// closing any deeper; says whether anything changed.
    pub fn hover(&mut self, point: (f32, f32)) -> bool {
        let found = (0..self.columns.len())
            .rev()
            .find_map(|k| self.columns[k].index_at(point).map(|n| (k, n)));
        let before = self.columns.clone();
        if let Some((k, n)) = found {
            self.rest(k, n);
        }

        before != self.columns
    }

    /// Rests on line `n` of menu `k`, closing the menus beyond it and
    /// opening the one the line holds.
    fn rest(&mut self, k: usize, n: usize) {
        let is_open_already = self.columns.get(k + 1).is_some()
            && self.columns[k].hovered == Some(n)
            && matches!(self.columns[k].rows[n], Row::Open { .. });
        if !is_open_already {
            self.columns.truncate(k + 1);
            self.columns[k].hovered = Some(n);
            if let Row::Open { entries, .. } = &self.columns[k].rows[n] {
                let rows = rows_of(entries, &self.lists);
                let point = (
                    self.columns[k].origin.0 + WIDTH - 4.0,
                    self.columns[k].row_top(n) - PAD,
                );
                let column = Column::new(rows, point, self.size);
                self.columns.push(column);
            }
        }
    }

    /// Takes a press at `point`.
    pub fn press(&mut self, point: (f32, f32)) -> Pressed {
        let found = (0..self.columns.len())
            .rev()
            .find_map(|k| self.columns[k].index_at(point).map(|n| (k, n)));
        let is_on_menus = self.columns.iter().any(|column| column.contains(point));

        match found {
            Some((k, n)) => self.take(k, n),
            None if is_on_menus => Pressed::Kept,
            None => Pressed::Closed,
        }
    }

    /// Chooses line `n` of menu `k`, or opens the menu it holds.
    fn take(&mut self, k: usize, n: usize) -> Pressed {
        if let Row::Choose { choice, .. } = &self.columns[k].rows[n] {
            Pressed::Chose(*choice)
        } else {
            self.rest(k, n);
            Pressed::Kept
        }
    }

    /// Takes a key: the arrows move among the lines and into and out of the
    /// menus within, Return or Space chooses, and Escape closes.
    pub fn key(&mut self, press: &Press) -> Pressed {
        let last = self.columns.len() - 1;
        let hovered = self.columns[last].hovered;
        let name = match &press.key {
            Key::Named(name) => Some(*name),
            Key::Character(text) if text == " " => Some(crate::keys::NamedKey::Space),
            Key::Character(_) | Key::Other => None,
        };

        match name {
            Some(crate::keys::NamedKey::Escape) => Pressed::Closed,
            Some(named @ (crate::keys::NamedKey::ArrowDown | crate::keys::NamedKey::ArrowUp)) => {
                let is_down = named == crate::keys::NamedKey::ArrowDown;
                self.columns[last].hovered = self.columns[last].step(hovered, is_down);
                Pressed::Kept
            }
            Some(crate::keys::NamedKey::ArrowLeft) => {
                if last > 0 {
                    self.columns.pop();
                }
                Pressed::Kept
            }
            Some(
                crate::keys::NamedKey::ArrowRight
                | crate::keys::NamedKey::Enter
                | crate::keys::NamedKey::Space,
            ) => {
                let taken = hovered.map(|n| self.take(last, n));
                // A menu opened by a key rests on its first line.
                if self.columns.len() > last + 1 {
                    let opened = &mut self.columns[last + 1];
                    opened.hovered = opened.step(None, true);
                }
                taken.unwrap_or(Pressed::Kept)
            }
            _ => Pressed::Kept,
        }
    }

    /// What is drawn.
    pub fn items(&self, ui: &mut Ui) -> Vec<Item> {
        self.columns
            .iter()
            .flat_map(|column| column_items(column, ui))
            .collect()
    }
}

/// What a menu draws.
fn column_items(column: &Column, ui: &mut Ui) -> Vec<Item> {
    let (left, top) = column.origin;
    let height = column.height();
    let mut items = vec![
        ui::fill((left - 1.0, top - 1.0), (WIDTH + 2.0, height + 2.0), BORDER),
        ui::fill((left, top), (WIDTH, height), PAPER),
    ];
    let muted = LabelLook {
        color: MUTED,
        ..LabelLook::PLAIN
    };
    for (n, row) in column.rows.iter().enumerate() {
        let row_top = column.row_top(n);
        if column.hovered == Some(n) {
            items.push(ui::fill((left + 4.0, row_top), (WIDTH - 8.0, ROW), HOVER));
        }
        let baseline = ui::baseline_in(row_top, ROW, LabelLook::PLAIN);
        let room = WIDTH - 2.0 * INSET;
        match row {
            Row::Choose {
                title,
                is_marked,
                key,
                ..
            } => {
                if *is_marked == Some(true) {
                    items.extend(ui.label("✓", LabelLook::PLAIN, (left + 8.0, baseline), INSET));
                }
                items.extend(ui.label(title, LabelLook::PLAIN, (left + INSET, baseline), room));
                if let Some(key) = key {
                    let width = ui.width(key, muted);
                    let at = (left + WIDTH - 12.0 - width, baseline);
                    items.extend(ui.label(key, muted, at, width));
                }
            }
            Row::Open { title, .. } => {
                items.extend(ui.label(title, LabelLook::PLAIN, (left + INSET, baseline), room));
                let width = ui.width("›", muted);
                let at = (left + WIDTH - 12.0 - width, baseline);
                items.extend(ui.label("›", muted, at, width));
            }
            Row::Heading(text) => {
                let look = LabelLook {
                    size: HEADING_SIZE,
                    ..muted
                };
                let baseline = ui::baseline_in(row_top, ROW, look);
                items.extend(ui.label(text, look, (left + INSET, baseline), room));
            }
            Row::Separator => {
                let y = row_top + 0.5 * SEPARATOR;
                items.push(ui::fill((left + 10.0, y), (WIDTH - 20.0, 1.0), BORDER));
            }
        }
    }

    items
}

/// The lines of a menu of `entries`, its lists filled in from `lists`.
#[must_use]
pub fn rows_of(entries: &[Entry], lists: &Lists) -> Vec<Row> {
    let choose = |title: &str, choice: Choice, is_marked: Option<bool>| Row::Choose {
        title: title.to_owned(),
        choice,
        is_marked,
        key: choice.deed().shown_key().map(key_text),
    };
    // A heading over each run of names kept in one place; none over names
    // kept nowhere in particular.
    let headed = |named: &[(String, String)], choice: &dyn Fn(usize) -> Choice| {
        let mut rows = Vec::new();
        let mut heading: Option<&str> = None;
        for (n, (place, title)) in named.iter().enumerate() {
            if heading != Some(place.as_str()) && !place.is_empty() {
                rows.push(Row::Heading(place.clone()));
            }
            heading = Some(place.as_str());
            let choice = choice(n);
            rows.push(choose(title, choice, choice.is_marked(lists.shown)));
        }
        rows
    };

    entries
        .iter()
        .flat_map(|entry| match entry {
            Entry::Item(title, choice) => vec![choose(title, *choice, None)],
            Entry::Mark(title, choice) => {
                vec![choose(title, *choice, choice.is_marked(lists.shown))]
            }
            Entry::Menu(title, entries) => vec![Row::Open {
                title: (*title).to_owned(),
                entries: entries.clone(),
            }],
            Entry::Profiles => headed(&lists.profiles, &Choice::Profile),
            Entry::Themes => headed(&lists.themes, &Choice::Theme),
            Entry::Stops => lists
                .stops
                .iter()
                .enumerate()
                .map(|(n, name)| {
                    let choice = Choice::Appearance(n);
                    choose(name, choice, choice.is_marked(lists.shown))
                })
                .collect(),
            Entry::Separator => vec![Row::Separator],
        })
        .collect()
}

/// A key as it is written beside an item: ⇧⌘M on Apple's keyboards,
/// Ctrl+Shift+M elsewhere.
#[must_use]
pub fn key_text(press: &Press) -> String {
    let key = match &press.key {
        Key::Character(text) => text.to_uppercase(),
        Key::Named(NamedKey::ArrowLeft) => "←".to_owned(),
        Key::Named(NamedKey::ArrowRight) => "→".to_owned(),
        Key::Named(NamedKey::ArrowUp) => "↑".to_owned(),
        Key::Named(NamedKey::ArrowDown) => "↓".to_owned(),
        Key::Named(name) => format!("{name:?}"),
        Key::Other => String::new(),
    };
    let held = press.modifiers;
    let names: [(bool, &str, &str); 4] = [
        (held.control, "⌃", "Ctrl"),
        (held.alt, "⌥", "Alt"),
        (held.shift, "⇧", "Shift"),
        (held.command, "⌘", "Super"),
    ];

    if IS_APPLE {
        let marks: String = names
            .iter()
            .filter(|(is_held, _, _)| *is_held)
            .map(|(_, mark, _)| *mark)
            .collect();
        format!("{marks}{key}")
    } else {
        let mut parts: Vec<&str> = names
            .iter()
            .filter(|(is_held, _, _)| *is_held)
            .map(|(_, _, name)| *name)
            .collect();
        parts.push(&key);
        parts.join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Modifiers, NamedKey};

    fn lists() -> Lists {
        let folder = tempfile::tempdir().expect("a folder");
        let shown = crate::workspace::Workspace::new(folder.path(), (800.0, 600.0)).shown();
        Lists {
            shown,
            profiles: vec![
                ("Beresta".to_owned(), "Article".to_owned()),
                ("Beresta".to_owned(), "Book".to_owned()),
                ("External".to_owned(), "JHEP".to_owned()),
            ],
            stops: vec!["Day".to_owned(), "Night".to_owned()],
            themes: vec![
                (String::new(), "Paper".to_owned()),
                ("Yours".to_owned(), "Mine".to_owned()),
            ],
        }
    }

    fn titles(column: &Column) -> Vec<String> {
        column
            .rows
            .iter()
            .map(|row| match row {
                Row::Choose { title, .. } | Row::Open { title, .. } | Row::Heading(title) => {
                    title.clone()
                }
                Row::Separator => "—".to_owned(),
            })
            .collect()
    }

    fn middle(column: &Column, n: usize) -> (f32, f32) {
        (column.origin.0 + 0.5 * WIDTH, column.row_top(n) + 0.5 * ROW)
    }

    #[test]
    fn the_first_menu_lists_the_menus_by_title_and_each_opens_beside_it() {
        let mut menus = DrawnMenus::open(lists(), (10.0, 30.0), (1200.0, 800.0));
        let names: Vec<&str> = layout().into_iter().map(|(title, _)| title).collect();
        assert_eq!(titles(&menus.columns[0]), names);

        // Resting on File opens it beside, holding what the layout puts there.
        assert!(menus.hover(middle(&menus.columns[0], 0)));
        assert_eq!(menus.columns.len(), 2);
        let (_, file) = &layout()[0];
        assert_eq!(menus.columns[1].rows, rows_of(file, &lists()));
        assert!(menus.columns[1].origin.0 > menus.columns[0].origin.0);
        // Resting there again changes nothing; resting on the next menu
        // closes File and opens it.
        assert!(!menus.hover(middle(&menus.columns[0], 0)));
        assert!(menus.hover(middle(&menus.columns[0], 1)));
        let (_, second) = &layout()[1];
        assert_eq!(menus.columns[1].rows, rows_of(second, &lists()));
    }

    #[test]
    fn an_item_pressed_is_chosen_and_a_press_beside_the_menus_closes_them() {
        let mut menus = DrawnMenus::open(lists(), (10.0, 30.0), (1200.0, 800.0));
        menus.hover(middle(&menus.columns[0], 0));
        let file = &menus.columns[1];
        let n = file
            .rows
            .iter()
            .position(|row| matches!(row, Row::Choose { .. }))
            .expect("File chooses something");
        let Row::Choose { choice, .. } = file.rows[n].clone() else {
            unreachable!("found as a choice")
        };
        assert_eq!(menus.press(middle(file, n)), Pressed::Chose(choice));
        assert_eq!(menus.press((1100.0, 700.0)), Pressed::Closed);
        let separator = menus.columns[1]
            .rows
            .iter()
            .position(|row| *row == Row::Separator);
        if let Some(n) = separator {
            let column = &menus.columns[1];
            let on_line = (column.origin.0 + 20.0, column.row_top(n) + 2.0);
            assert_eq!(menus.press(on_line), Pressed::Kept, "a line is not chosen");
        }
    }

    #[test]
    fn the_keys_walk_into_a_menu_and_choose() {
        let mut menus = DrawnMenus::open(lists(), (10.0, 30.0), (1200.0, 800.0));
        let named = |name| Press {
            key: Key::Named(name),
            text: None,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(menus.key(&named(NamedKey::ArrowDown)), Pressed::Kept);
        assert_eq!(menus.columns[0].hovered, Some(0));
        assert_eq!(menus.key(&named(NamedKey::ArrowUp)), Pressed::Kept);
        assert_eq!(
            menus.columns[0].hovered,
            Some(menus.columns[0].rows.len() - 1),
            "up from the first comes round to the last"
        );
        menus.key(&named(NamedKey::ArrowDown));
        menus.key(&named(NamedKey::ArrowRight));
        assert_eq!(menus.columns.len(), 2, "File opened");
        let first = menus.columns[1]
            .hovered
            .expect("rests on File's first line");
        let chosen = menus.key(&named(NamedKey::Enter));
        let Row::Choose { choice, .. } = &menus.columns[1].rows[first] else {
            unreachable!("File opens on an item")
        };
        assert_eq!(chosen, Pressed::Chose(*choice));
        menus.key(&named(NamedKey::ArrowLeft));
        assert_eq!(menus.columns.len(), 1);
        assert_eq!(menus.key(&named(NamedKey::Escape)), Pressed::Closed);
    }

    #[test]
    fn the_lists_are_filled_in_under_headings_and_marked() {
        let mut filled = lists();
        filled.shown.profile = Some(1);
        filled.shown.theme = 1;
        let rows = rows_of(&[Entry::Profiles, Entry::Separator, Entry::Themes], &filled);
        let marked: Vec<(String, Option<bool>)> = rows
            .iter()
            .map(|row| match row {
                Row::Choose {
                    title, is_marked, ..
                } => (title.clone(), *is_marked),
                Row::Heading(text) => (format!("# {text}"), None),
                Row::Separator => ("—".to_owned(), None),
                Row::Open { title, .. } => (title.clone(), None),
            })
            .collect();
        assert_eq!(
            marked,
            [
                ("# Beresta".to_owned(), None),
                ("Article".to_owned(), Some(false)),
                ("Book".to_owned(), Some(true)),
                ("# External".to_owned(), None),
                ("JHEP".to_owned(), Some(false)),
                ("—".to_owned(), None),
                ("Paper".to_owned(), Some(false)),
                ("# Yours".to_owned(), None),
                ("Mine".to_owned(), Some(true)),
            ],
            "beresta's own themes stand under no heading"
        );
    }

    #[test]
    fn a_key_is_written_as_the_system_writes_it() {
        let press = Press::of(
            "m",
            Modifiers {
                shift: true,
                ..crate::menus::COMMAND
            },
        );
        let written = key_text(&press);
        let expected = if IS_APPLE { "⇧⌘M" } else { "Ctrl+Shift+M" };
        assert_eq!(written, expected);
    }
}
