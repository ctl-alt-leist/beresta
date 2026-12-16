//! A note open for editing: the editor's state, its layout, and where the
//! window looks at it. Keys and clicks go to the editor; every change lays
//! the note out again and saves it shortly after.

use std::path::PathBuf;

use pinax::document::layout::fonts::FontBook;
use pinax::document::layout::pages::Item;
use pinax::document::layout::style::Style;
use pinax::document::layout::units::Color;
use pinax::editor::view::NoteView;
use pinax::editor::{Command, Editor};
use pinax::project::Project;
use winit::keyboard::{Key, ModifiersState, NamedKey};

/// The space above and below the text and beside it, in points: the
/// page's margins, so the column reads as the printed page does.
pub const MARGIN: f64 = 48.0;

/// The color of the cursor and of a selection.
pub const CARET: Color = Color {
    red: 0x2f,
    green: 0x6f,
    blue: 0xd8,
};

/// The color behind selected text.
pub const SELECTED: Color = Color {
    red: 0xcf,
    green: 0xe0,
    blue: 0xfb,
};

/// What a key does in a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A command.
    Run(Command),
    /// Typed text.
    Type(String),
    /// Save now.
    Save,
    /// Nothing.
    Nothing,
}

/// The action of a key: its logical key, the text it types, and the
/// modifiers held.
#[must_use]
pub fn action(key: &Key, typed: Option<&str>, modifiers: ModifiersState) -> Action {
    let command = modifiers.super_key() || modifiers.control_key();
    let shift = modifiers.shift_key();
    let alt = modifiers.alt_key();
    let name = match key {
        Key::Named(named) => named_key(*named),
        Key::Character(text) => Some(text.as_str()),
        _ => None,
    };
    let as_command = name.and_then(|name| Command::for_key(name, command, shift, alt));
    let printable = typed.filter(|text| !text.is_empty() && !text.chars().any(char::is_control));

    match (name, as_command, printable) {
        (Some("s"), _, _) if command => Action::Save,
        (_, Some(found), _) => Action::Run(found),
        (_, None, Some(text)) if !command => Action::Type(text.to_owned()),
        _ => Action::Nothing,
    }
}

/// The name the editor's key table uses for a named key.
fn named_key(key: NamedKey) -> Option<&'static str> {
    match key {
        NamedKey::ArrowLeft => Some("ArrowLeft"),
        NamedKey::ArrowRight => Some("ArrowRight"),
        NamedKey::ArrowUp => Some("ArrowUp"),
        NamedKey::ArrowDown => Some("ArrowDown"),
        NamedKey::Home => Some("Home"),
        NamedKey::End => Some("End"),
        NamedKey::Backspace => Some("Backspace"),
        NamedKey::Delete => Some("Delete"),
        NamedKey::Enter => Some("Enter"),
        NamedKey::Tab => Some("Tab"),
        NamedKey::Escape => Some("Escape"),
        _ => None,
    }
}

/// A note being edited.
pub struct NotePane {
    /// Where it is saved.
    pub path: PathBuf,
    /// Its state.
    pub editor: Editor,
    /// The style it is set in.
    pub style: Style,
    /// Its fonts.
    pub book: FontBook,
    /// It laid out.
    pub view: NoteView,
    /// How far down the column the window's top is, in points.
    pub scroll: f64,
    /// Whether it has changes not yet saved.
    pub dirty: bool,
}

impl NotePane {
    /// The note at `path`, opened in its project's style.
    ///
    /// # Errors
    ///
    /// When the note cannot be read or its project opened.
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let text = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let project = Project::open(&path, None).map_err(|error| error.to_string())?;
        let style = Style::from_profile(&project.profile).0;
        let mut book = FontBook::new();
        let editor = Editor::new(&text);
        let view = editor.lay_out(&style, &mut book);

        Ok(Self {
            path,
            editor,
            style,
            book,
            view,
            scroll: 0.0,
            dirty: false,
        })
    }

    /// The window's title: the note's name, marked while unsaved.
    #[must_use]
    pub fn title(&self) -> String {
        let name = self
            .path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());

        if self.dirty {
            format!("{name} ●")
        } else {
            name
        }
    }

    /// Does what a key asks; true when the note changed or moved.
    pub fn key(&mut self, action: Action) -> bool {
        let before = self.editor.text().len();
        let text = self.editor.text().to_owned();
        let changed = match action {
            Action::Run(command) => self.editor.run(command),
            Action::Type(typed) => {
                self.editor.set_has_cursor(true);
                self.editor.input(&typed);
                true
            }
            Action::Save => {
                self.save();
                true
            }
            Action::Nothing => false,
        };
        if self.editor.text() != text || self.editor.text().len() != before {
            self.dirty = true;
        }
        if changed {
            self.relayout();
        }

        changed
    }

    /// Lays the note out again after a change.
    pub fn relayout(&mut self) {
        self.view = self.editor.lay_out(&self.style, &mut self.book);
    }

    /// Writes the note, replacing the file at once so a reader never sees
    /// it half written.
    pub fn save(&mut self) {
        let written =
            pinax::history::store::write_atomically(&self.path, self.editor.text().as_bytes());
        self.dirty = written.is_err();
    }

    /// A click at `x`, `y` in the column's points: the cursor goes there and
    /// is taken up.
    pub fn click(&mut self, x: f32, y: f32, extend: bool) {
        let offset = self.view.hit(x, y);
        let anchor = if extend {
            self.editor.selection().main().anchor
        } else {
            offset
        };
        self.editor.select(anchor, offset);
        self.editor.set_has_cursor(true);
        self.relayout();
    }

    /// The column's height with its margins.
    #[must_use]
    pub fn column_height(&self) -> f64 {
        f64::from(self.view.height) + 2.0 * MARGIN
    }

    /// Scrolls so the cursor is in a window `height` points tall.
    pub fn reveal_cursor(&mut self, height: f64) {
        let head = self.editor.selection().main().head;
        if let Some(caret) = self.view.caret(head) {
            let top = MARGIN + f64::from(caret.top);
            let bottom = top + f64::from(caret.height);
            if top < self.scroll {
                self.scroll = top - MARGIN;
            } else if bottom > self.scroll + height {
                self.scroll = bottom + MARGIN - height;
            }
        }
        self.scroll = self
            .scroll
            .clamp(0.0, (self.column_height() - height).max(0.0));
    }

    /// What is drawn: the selection behind the text, the text, and the
    /// cursor while it is up, in the column's points.
    #[must_use]
    pub fn items(&self) -> Vec<Item> {
        let range = self.editor.selection().main();
        let mut items: Vec<Item> = self
            .view
            .selection(range.from(), range.to())
            .into_iter()
            .filter(|_| !range.is_empty())
            .map(|(x, top, width, height)| Item::Fill {
                origin: (x, top),
                size: (width, height),
                color: SELECTED,
            })
            .collect();
        items.extend(self.view.items.iter().cloned());
        let caret = self
            .view
            .caret(range.head)
            .filter(|_| self.editor.has_cursor() && range.is_empty());
        if let Some(caret) = caret {
            items.push(Item::Fill {
                origin: (caret.x - 0.5, caret.top),
                size: (1.0, caret.height),
                color: CARET,
            });
        }

        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinax::editor::Unit;

    fn plain() -> ModifiersState {
        ModifiersState::empty()
    }

    #[test]
    fn typing_types_and_named_keys_run_commands() {
        assert_eq!(
            action(&Key::Character("a".into()), Some("a"), plain()),
            Action::Type("a".to_owned())
        );
        assert_eq!(
            action(&Key::Named(NamedKey::Enter), Some("\r"), plain()),
            Action::Run(Command::Enter)
        );
        assert_eq!(
            action(
                &Key::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::SHIFT
            ),
            Action::Run(Command::Move {
                unit: Unit::Character,
                forward: false,
                extend: true
            })
        );
    }

    #[test]
    fn command_keys_format_and_save_and_never_type() {
        assert_eq!(
            action(
                &Key::Character("b".into()),
                Some("b"),
                ModifiersState::SUPER
            ),
            Action::Run(Command::Bold)
        );
        assert_eq!(
            action(
                &Key::Character("s".into()),
                Some("s"),
                ModifiersState::SUPER
            ),
            Action::Save
        );
        assert_eq!(
            action(
                &Key::Character("q".into()),
                Some("q"),
                ModifiersState::SUPER
            ),
            Action::Nothing
        );
    }

    #[test]
    fn a_space_types_rather_than_scrolling() {
        assert_eq!(
            action(&Key::Named(NamedKey::Space), Some(" "), plain()),
            Action::Type(" ".to_owned())
        );
    }
}
