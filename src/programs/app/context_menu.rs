//! The small menu a right click opens beside the pointer: a row's file
//! actions, or a misspelled word's corrections.

use std::ops::Range;
use std::path::PathBuf;

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;
use beresta::project::profile::{Collection, Listed};

use crate::files::FileAction;
use crate::spelling::Place;
use crate::ui::{self, BORDER, HOVER, LabelLook, MUTED, Ui};

/// What choosing an item of the menu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Does something to a file or folder.
    File(FileAction, PathBuf),
    /// Puts `to` in place of the misspelled word at `word`.
    Respell {
        /// Where the word is in the note.
        word: Range<usize>,
        /// The word to put there.
        to: String,
    },
    /// Takes the word as spelled rightly from now on, kept where the place
    /// says.
    Learn(String, Place),
    /// Leaves the word unmarked while the app is open.
    Ignore(String),
    /// Sets the notes through the profile of this name.
    Profile(String),
    /// Does something with a work of the library, or a group.
    Library(crate::library::LibraryOffer),
}

/// A menu beside the pointer: each item's text, and what it does, or
/// nothing for a line of the menu that only says something.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenu {
    /// The items, in order.
    pub entries: Vec<(String, Option<Offer>)>,
    /// The places of the lines that head the items below them, drawn small
    /// with a hairline after them.
    pub headings: Vec<usize>,
    /// Its top left corner in the window.
    pub origin: (f32, f32),
    /// The item under the pointer, by its place.
    pub hovered: Option<usize>,
}

/// The menu's width.
const MENU_WIDTH: f32 = 170.0;
/// The height of an item of the menu.
const MENU_ROW: f32 = 24.0;
/// The space above and below the items.
const MENU_PAD: f32 = 5.0;
/// The size of a heading's text, smaller than an item's.
const HEADING_SIZE: f32 = 11.0;

impl ContextMenu {
    /// The menu of `entries`, its corner at `point` and kept inside a
    /// window `size` big.
    #[must_use]
    pub fn new(entries: Vec<(String, Option<Offer>)>, point: (f32, f32), size: (f32, f32)) -> Self {
        let mut menu = Self {
            entries,
            headings: Vec::new(),
            origin: (0.0, 0.0),
            hovered: None,
        };
        let (width, height) = menu.size();
        menu.origin = (
            point.0.min(size.0 - width).max(0.0),
            point.1.min(size.1 - height).max(0.0),
        );

        menu
    }

    /// The menu of a row of the file tree, acting on `path`.
    #[must_use]
    pub fn of_file(path: &std::path::Path, point: (f32, f32), size: (f32, f32)) -> Self {
        // Only a note is exported; a folder's document is, from a note in it.
        let is_note = path.extension().is_some_and(|extension| extension == "md");
        let entries = FileAction::OFFERED
            .iter()
            .filter(|action| is_note || **action != FileAction::Export)
            .map(|action| {
                (
                    action.label().to_owned(),
                    Some(Offer::File(*action, path.to_owned())),
                )
            })
            .collect();

        Self::new(entries, point, size)
    }

    /// The menu of the misspelled word at `word`, which reads `spelled`:
    /// the words it may have been meant to be, then learning it and
    /// ignoring it.
    #[must_use]
    pub fn of_misspelling(
        word: Range<usize>,
        spelled: &str,
        suggestions: Vec<String>,
        places: &[Place],
        point: (f32, f32),
        size: (f32, f32),
    ) -> Self {
        let mut entries: Vec<(String, Option<Offer>)> = suggestions
            .into_iter()
            .map(|to| {
                let offer = Offer::Respell {
                    word: word.clone(),
                    to: to.clone(),
                };
                (to, Some(offer))
            })
            .collect();
        if entries.is_empty() {
            entries.push(("No Guesses".to_owned(), None));
        }
        entries.extend(places.iter().map(|place| {
            let text = match place {
                Place::Project => "Learn for This Project",
                Place::Everywhere => "Learn for Every Project",
            };
            (
                text.to_owned(),
                Some(Offer::Learn(spelled.to_owned(), *place)),
            )
        }));
        entries.push((
            "Ignore Spelling".to_owned(),
            Some(Offer::Ignore(spelled.to_owned())),
        ));

        Self::new(entries, point, size)
    }

    /// The menu of `profiles`, each by its title under a heading of where
    /// it is kept, a collection that holds none left out, and the one in
    /// force, `current`, checked.
    #[must_use]
    pub fn of_profiles(
        profiles: &[Listed],
        current: &str,
        point: (f32, f32),
        size: (f32, f32),
    ) -> Self {
        let mut entries = Vec::new();
        let mut headings = Vec::new();
        for collection in [Collection::Beresta, Collection::User, Collection::External] {
            let held: Vec<&Listed> = profiles
                .iter()
                .filter(|listed| listed.collection == collection)
                .collect();
            if !held.is_empty() {
                headings.push(entries.len());
                entries.push((collection.title().to_owned(), None));
            }
            entries.extend(held.into_iter().map(|listed| {
                let mark = if listed.name == current {
                    "✓ "
                } else {
                    "   "
                };
                (
                    format!("{mark}{}", listed.title),
                    Some(Offer::Profile(listed.name.clone())),
                )
            }));
        }
        let mut menu = Self::new(entries, point, size);
        menu.headings = headings;

        menu
    }

    /// How big the menu is.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        #[allow(clippy::cast_precision_loss, reason = "the menu has a few items")]
        let rows = self.entries.len() as f32;

        (MENU_WIDTH, 2.0 * MENU_PAD + rows * MENU_ROW)
    }

    /// The place of the item at `point` that does something, if one is
    /// there.
    #[must_use]
    pub fn index_at(&self, point: (f32, f32)) -> Option<usize> {
        let x = point.0 - self.origin.0;
        let y = point.1 - self.origin.1 - MENU_PAD;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the point is checked to be over the items"
        )]
        let index = ((0.0..MENU_WIDTH).contains(&x) && y >= 0.0).then(|| (y / MENU_ROW) as usize);

        index.filter(|index| {
            self.entries
                .get(*index)
                .is_some_and(|(_, offer)| offer.is_some())
        })
    }

    /// What the item at `point` does, if one is there.
    #[must_use]
    pub fn offer_at(&self, point: (f32, f32)) -> Option<&Offer> {
        self.index_at(point)
            .and_then(|index| self.entries[index].1.as_ref())
    }

    /// The middle of the item that does `offer`, if the menu has it.
    #[must_use]
    pub fn point_of(&self, offer: &Offer) -> Option<(f32, f32)> {
        let index = self
            .entries
            .iter()
            .position(|(_, each)| each.as_ref() == Some(offer));
        #[allow(clippy::cast_precision_loss, reason = "the menu has a few items")]
        index.map(|index| {
            (
                self.origin.0 + 0.5 * MENU_WIDTH,
                self.origin.1 + MENU_PAD + (index as f32 + 0.5) * MENU_ROW,
            )
        })
    }

    /// What is drawn.
    pub fn items(&self, ui: &mut Ui) -> Vec<Item> {
        let (left, top) = self.origin;
        let (width, height) = self.size();
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        for (n, (text, offer)) in self.entries.iter().enumerate() {
            #[allow(clippy::cast_precision_loss, reason = "the menu has a few items")]
            let row_top = top + MENU_PAD + n as f32 * MENU_ROW;
            if self.hovered == Some(n) {
                items.push(ui::fill(
                    (left + 4.0, row_top),
                    (width - 8.0, MENU_ROW),
                    HOVER,
                ));
            }
            let is_heading = self.headings.contains(&n);
            let look = if offer.is_some() {
                LabelLook::PLAIN
            } else if is_heading {
                LabelLook {
                    size: HEADING_SIZE,
                    color: MUTED,
                    ..LabelLook::PLAIN
                }
            } else {
                LabelLook {
                    color: MUTED,
                    ..LabelLook::PLAIN
                }
            };
            let baseline = ui::baseline_in(row_top, MENU_ROW, look);
            items.extend(ui.label(text, look, (left + 14.0, baseline), width - 28.0));
            if is_heading {
                // A hairline runs from the heading to the menu's edge, a
                // light rule that says what lies below it.
                let start = left + 14.0 + ui.width(text, look) + 6.0;
                let line_y = baseline - 0.35 * HEADING_SIZE;
                items.push(ui::fill(
                    (start, line_y),
                    ((left + width - 10.0 - start).max(0.0), 1.0),
                    BORDER,
                ));
            }
        }

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_stays_in_the_window_and_finds_its_items() {
        let path = std::path::Path::new("a.md");
        let menu = ContextMenu::of_file(path, (990.0, 790.0), (1000.0, 800.0));
        let (width, height) = menu.size();
        assert!((menu.origin.0 - (1000.0 - width)).abs() < 0.01);
        assert!((menu.origin.1 - (800.0 - height)).abs() < 0.01);
        let at = |n: f32| {
            menu.offer_at((
                menu.origin.0 + 10.0,
                menu.origin.1 + MENU_PAD + (n + 0.5) * MENU_ROW,
            ))
            .cloned()
        };
        assert_eq!(
            at(0.0),
            Some(Offer::File(FileAction::NewNote, path.to_owned()))
        );
        assert_eq!(
            at(3.0),
            Some(Offer::File(FileAction::Export, path.to_owned()))
        );
        assert_eq!(
            at(4.0),
            Some(Offer::File(FileAction::Trash, path.to_owned()))
        );
        assert_eq!(at(6.0), None);
        // A folder is exported from a note in it, so its menu offers no export.
        let folder = std::path::Path::new("Part");
        let menu = ContextMenu::of_file(folder, (10.0, 10.0), (1000.0, 800.0));
        assert!(
            menu.entries.iter().all(
                |(_, offer)| *offer != Some(Offer::File(FileAction::Export, folder.to_owned()))
            )
        );
        assert_eq!(
            menu.offer_at((menu.origin.0 - 1.0, menu.origin.1 + 10.0)),
            None
        );
    }

    #[test]
    fn a_word_with_no_guesses_says_so_and_offers_learning_where_it_can_be_kept_and_ignoring() {
        let texts_of = |places: &[Place]| -> Vec<String> {
            let menu = ContextMenu::of_misspelling(
                4..9,
                "xqzzt",
                Vec::new(),
                places,
                (10.0, 10.0),
                (800.0, 600.0),
            );
            menu.entries.into_iter().map(|(text, _)| text).collect()
        };
        assert_eq!(
            texts_of(&[Place::Project, Place::Everywhere]),
            [
                "No Guesses",
                "Learn for This Project",
                "Learn for Every Project",
                "Ignore Spelling"
            ]
        );
        assert_eq!(
            texts_of(&[Place::Everywhere]),
            ["No Guesses", "Learn for Every Project", "Ignore Spelling"],
            "a note in no project has no project to learn for"
        );
        let menu = ContextMenu::of_misspelling(
            4..9,
            "xqzzt",
            Vec::new(),
            &[Place::Everywhere],
            (10.0, 10.0),
            (800.0, 600.0),
        );
        let first = (
            menu.origin.0 + 10.0,
            menu.origin.1 + MENU_PAD + 0.5 * MENU_ROW,
        );
        assert_eq!(
            menu.offer_at(first),
            None,
            "the line that only says something is not chosen"
        );
    }

    #[test]
    fn the_profiles_are_listed_by_title_under_where_they_are_kept() {
        let listed = |name: &str, title: &str, collection| Listed {
            name: name.to_owned(),
            title: title.to_owned(),
            collection,
        };
        let profiles = [
            listed("beresta:article", "Article", Collection::Beresta),
            listed("beresta:book", "Book", Collection::Beresta),
            listed("external:jhep", "JHEP", Collection::External),
        ];
        let menu =
            ContextMenu::of_profiles(&profiles, "beresta:book", (10.0, 10.0), (800.0, 600.0));
        let texts: Vec<&str> = menu.entries.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(
            texts,
            ["Beresta", "   Article", "✓ Book", "External", "   JHEP"],
            "no heading over a collection that holds none"
        );
        assert_eq!(menu.headings, [0, 3]);
        assert_eq!(menu.entries[0].1, None, "a heading is not chosen");
        assert_eq!(
            menu.entries[4].1,
            Some(Offer::Profile("external:jhep".to_owned()))
        );
        let mut with_own = profiles.to_vec();
        with_own.insert(2, listed("user:thesis", "thesis", Collection::User));
        let menu = ContextMenu::of_profiles(&with_own, "user:thesis", (10.0, 10.0), (800.0, 600.0));
        assert_eq!(menu.entries[3].0, "User");
        assert_eq!(menu.entries[4].0, "✓ thesis");
        assert_eq!(menu.headings, [0, 3, 5]);
    }
}
