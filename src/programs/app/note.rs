//! A note open for editing: the editor's state, its layout, and where the
//! window looks at it. Keys and clicks go to the editor; every change lays
//! the note out again and saves it shortly after.

use beresta::files::OUTSIDE_FOLDER;
use std::ops::Range;
use std::path::{Path, PathBuf};

use beresta::history::merge::merge_text;

use crate::find::MARK;
use crate::keys::{Key, Modifiers};
use std::time::Instant;

use crate::reading::Reading;
use beresta::document::format::wrap::DEFAULT_LINE_LENGTH;
use beresta::document::layout::fonts::FontBook;
use beresta::document::layout::kept::Kept;
use beresta::document::layout::pages::Item;
use beresta::document::layout::style::Style;
use beresta::document::layout::units::Color;
use beresta::document::model::{CitationStyle, Text};
use beresta::editor::asides::{self, Aside, Sources};
use beresta::editor::completion::Names;
use beresta::editor::follow::{self, Destination};
use beresta::editor::highlight::{self, Language};
use beresta::editor::view::{KeptBlocks, NoteView, Setting, measure};
use beresta::editor::{Command, Editor, Keyboard, Unit, text};
use beresta::project::images::reachable_images;

use crate::completing::Completing;
use beresta::project::Document;
use beresta::project::profile::{self, Listed, Profile};
use beresta::project::titles;

/// The space beside the column, in points, as the earlier editor left it.
pub const GUTTER: f32 = 24.0;

/// The space above the text, in ems of the body text.
const TOP_EMS: f32 = 3.5;

/// The space below the text, as a share of the window's height, so the
/// last line can be scrolled up to the middle.
const BOTTOM_SHARE: f64 = 0.45;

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

/// The color of the dots under a misspelled word: soft, so a mark waits
/// to be noticed rather than calling out.
pub const MISSPELLED: Color = Color {
    red: 0xd9,
    green: 0x8c,
    blue: 0x80,
};

/// The step between the dots under a misspelled word, and a dot's size.
const DOT_STEP: f32 = 3.0;
const DOT: f32 = 1.5;

/// What a key does in a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// A command.
    Run(Command),
    /// Typed text.
    Type(String),
    /// Save now.
    Save,
    /// Copy the selection to the clipboard.
    Copy,
    /// Cut the selection to the clipboard.
    Cut,
    /// Paste what the clipboard holds.
    Paste,
    /// Nothing.
    Nothing,
}

/// The action of a key: its logical key, the text it types, and the
/// modifiers held, on this system's keyboard.
#[must_use]
pub fn action(key: &Key, typed: Option<&str>, modifiers: Modifiers) -> Action {
    action_on(key, typed, modifiers, Keyboard::THIS)
}

/// The action of a key on `keyboard`. On Apple's keyboards ⌘ is the command
/// key and ⌃ jumps; on a PC's Control is the command key and Alt jumps.
#[must_use]
pub fn action_on(
    key: &Key,
    typed: Option<&str>,
    modifiers: Modifiers,
    keyboard: Keyboard,
) -> Action {
    let is_apple = keyboard == Keyboard::Apple;
    let command = if is_apple {
        modifiers.command
    } else {
        modifiers.control
    };
    let jumping = !command
        && if is_apple {
            modifiers.control
        } else {
            modifiers.alt
        };
    let shift = modifiers.shift;
    let alt = modifiers.alt;
    let name = match key {
        Key::Named(named) => named.editor_name(),
        Key::Character(text) => Some(text.as_str()),
        Key::Other => None,
    };
    let as_command = if jumping {
        name.and_then(|name| Command::for_jump(name, shift, keyboard))
    } else {
        name.and_then(|name| Command::for_key(name, command, shift, alt, keyboard))
    };
    let printable = typed.filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    // AltGr, which European keyboards type @, €, and braces with, arrives
    // on a PC as Control and Alt; the key it reports is then the character
    // it makes, which no shortcut uses, since they take letters and digits.
    let alt_graph = (!is_apple && modifiers.control && alt)
        .then_some(name)
        .flatten()
        .filter(|key| key.chars().count() == 1 && !key.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|key| printable.unwrap_or(key).to_owned());

    match (name, as_command, printable) {
        _ if alt_graph.is_some() => alt_graph.map_or(Action::Nothing, Action::Type),
        (Some("s"), _, _) if command => Action::Save,
        (Some("c"), None, _) if command => Action::Copy,
        (Some("x"), None, _) if command => Action::Cut,
        (Some("v"), None, _) if command => Action::Paste,
        (_, Some(found), _) => Action::Run(found),
        (_, None, Some(text)) if !command && !jumping => Action::Type(text.to_owned()),
        _ => Action::Nothing,
    }
}

/// Keeps `text`, another editor's version of the note at `path`, in the scratch folder
/// `_outside` beside it, which nothing compiles or syncs; gives where, or none when it could
/// not be written.
fn keep_outside(path: &Path, text: &str) -> Option<PathBuf> {
    let name = path.file_name()?;
    let kept = path.parent()?.join(OUTSIDE_FOLDER).join(name);

    beresta::files::write_atomically(&kept, text.as_bytes())
        .ok()
        .map(|()| kept)
}

/// What the editor holds of a file's `text`: all of it when the empty line
/// after the last line break is shown, and otherwise the text without that
/// break.
#[must_use]
pub fn shown_text(text: &str, shows_final_line: bool) -> &str {
    if shows_final_line {
        text
    } else {
        text.strip_suffix('\n').unwrap_or(text)
    }
}

/// What is written to the file for the editor's `text`: the line break
/// the editor does not show put back, so a file that is not empty ends
/// with one.
#[must_use]
pub fn file_text(text: &str, shows_final_line: bool) -> std::borrow::Cow<'_, str> {
    if shows_final_line || text.is_empty() {
        std::borrow::Cow::Borrowed(text)
    } else {
        std::borrow::Cow::Owned(format!("{text}\n"))
    }
}

/// The profiles the project holding `path` can be set through, in the
/// order a menu lists them; none for a note in no project.
fn profiles_of(path: &Path) -> Vec<Listed> {
    beresta::project::find_root(path).map_or_else(|_| Vec::new(), |root| profile::available(&root))
}

/// What a note is set among: its project, the project read as one
/// document, and the note's place in it.
pub struct Among {
    /// The document the note belongs to, read from its files.
    pub document: Document,
    /// The document's text, the open note as it is edited.
    pub text: Text,
    /// The note's place among the document's notes.
    pub index: usize,
}

/// The style a note at `path` is set in, through the profile `chosen` when
/// its project has one by that name and through the project's own
/// otherwise; the name of the profile it comes from; and what it is set
/// among: its project's, or the defaults and the note alone for a note in
/// no project, or the defaults with nothing to set among when even that
/// cannot be read.
fn style_for(path: &Path, chosen: Option<&str>) -> (Style, String, Option<Among>) {
    let is_chosen =
        chosen.is_some_and(|name| profiles_of(path).iter().any(|each| each.name == name));
    let profile_asked = chosen.filter(|_| is_chosen);
    // A note no document holds, a scratch note or one in no project, is set
    // as a document of its own, so its figures and tables still show.
    let among = Document::open(path, profile_asked)
        .ok()
        .and_then(|document| among_of(document, path))
        .or_else(|| {
            // A note its project cannot set, its profile unreadable, is
            // still shown, in the defaults.
            Document::loose(path, profile_asked)
                .or_else(|_| Document::in_defaults(path))
                .ok()
                .and_then(|document| among_of(document, path))
        });
    let defaults = Profile::defaults();
    let profile = among
        .as_ref()
        .map_or(&defaults, |among| &among.document.profile);
    let (style, name) = (Style::from_profile(profile).0, profile.name.clone());

    (style, name, among)
}

/// The note at `path` among `document`, when the document holds it.
fn among_of(document: Document, path: &Path) -> Option<Among> {
    let text = Text::read(&document).ok()?;
    // A note named from the command line may come with a relative path.
    let absolute = std::path::absolute(path).ok()?;
    let relative = absolute.strip_prefix(&document.project.root).ok()?;
    let index = text.index_of(relative)?;

    Some(Among {
        document,
        text,
        index,
    })
}

/// A note being edited.
pub struct NotePane {
    /// Where it is saved.
    pub path: PathBuf,
    /// Its state.
    pub editor: Editor,
    /// The style it is set in.
    pub style: Style,
    /// The name of the profile the style comes from.
    pub profile: String,
    /// The profile asked for, which the style comes from when the note's
    /// project has it; none for the project's own.
    pub chosen_profile: Option<String>,
    /// The profiles of the note's project, in the order a menu lists them.
    pub profiles: Vec<Listed>,
    /// What it is set among, when it is a note of a project.
    pub among: Option<Among>,
    /// How its citations print in this view, when chosen here rather than
    /// by the profile.
    pub citations: Option<CitationStyle>,
    /// Its fonts.
    pub book: FontBook,
    /// What was set from the book before, to set again at once.
    pub set: Kept,
    /// Its blocks as they were last laid out, and the works it cites, so a
    /// keystroke sets again only the block it changed.
    pub kept: (KeptBlocks, KeptBlocks),
    /// It laid out.
    pub view: NoteView,
    /// The width it is laid out at, in points: the printed column's, or
    /// less in a narrow window.
    pub width: f32,
    /// How far down the column the window's top is, in the column's points.
    pub scroll: f64,
    /// The text as last saved or read.
    saved: String,
    /// Where another editor's version was kept, when its change and this one's touched the
    /// same lines, until the workspace tells the writer.
    pub kept_outside: Option<PathBuf>,
    /// When it is next saved, while it has changes not yet saved.
    pub save_due: Option<Instant>,
    /// When it was opened, from which the editor's clock counts.
    opened: Instant,
    /// How far across the cursor goes on moving up or down, kept through
    /// a run of such moves so it comes back after a short line.
    goal_x: Option<f32>,
    /// The notes a link can name, by their paths in the vault, which the
    /// workspace gives it.
    pub notes: Vec<String>,
    /// The names offered as the writer types, while there are any.
    pub completing: Option<Completing>,
    /// Whether the last key jumped, so the cursor is brought into the
    /// middle of the window rather than just inside it.
    jumped: bool,
    /// What a citation or a footnote's mark shows, while it is shown.
    pub aside: Option<Shown>,
    /// The works the note cites, set below it, when it cites any.
    references: Option<NoteView>,
    /// The language of a file edited as plain text, which is not a note.
    pub language: Option<Language>,
}

/// What following a link opens: a file in the app, or an address in the
/// browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// A file.
    File(PathBuf),
    /// A web address.
    Address(String),
}

/// Whether the file at `path` is a note, which is set as it prints rather
/// than edited as plain text.
#[must_use]
pub fn is_note(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "md")
}

/// Whether the file at `path` opens to be edited: a note, or a file of
/// text the editor colors or shows plain.
#[must_use]
pub fn is_editable(path: &Path) -> bool {
    let extension = path.extension().map_or_else(String::new, |extension| {
        extension.to_string_lossy().to_lowercase()
    });

    matches!(
        extension.as_str(),
        "md" | "toml" | "json" | "txt" | "csv" | "tex" | "bib" | "yaml" | "yml"
    )
}

/// What a mark shows beside the text: its works or its footnote, set in a
/// box beneath its line.
pub struct Shown {
    /// The mark's place in the note.
    pub span: Range<usize>,
    /// Whether it shows the bibliography's entries as written, which stays
    /// until put away rather than following the pointer.
    pub raw: bool,
    /// What it shows, laid out.
    view: NoteView,
    /// The box's top-left corner, in the column's points.
    origin: (f32, f32),
    /// The box's width and height.
    size: (f32, f32),
}

/// The room around what a box shows, in the column's points.
const ASIDE_PAD: f32 = 10.0;

/// The space between the note and the works it cites, in lines of text.
const REFERENCES_GAP_LINES: f32 = 3.0;

/// The box's border and its ground.
const ASIDE_BORDER: Color = Color {
    red: 0xd8,
    green: 0xd4,
    blue: 0xc8,
};
const ASIDE_GROUND: Color = Color {
    red: 0xfc,
    green: 0xfb,
    blue: 0xf7,
};

impl NotePane {
    /// The note at `path`, opened in its project's style.
    ///
    /// # Errors
    ///
    /// When the note cannot be read.
    pub fn open(path: PathBuf) -> Result<Self, String> {
        Self::open_as(path, None)
    }

    /// The note at `path`, opened through the profile `chosen` when its
    /// project has one by that name, and through the project's own
    /// otherwise.
    ///
    /// # Errors
    ///
    /// When the note cannot be read.
    pub fn open_as(path: PathBuf, chosen: Option<&str>) -> Result<Self, String> {
        let file = beresta::files::read_text(&path).map_err(|error| error.to_string())?;
        let (style, profile, among) = style_for(&path, chosen);
        let profiles = profiles_of(&path);
        let text = shown_text(&file, style.final_empty_line).to_owned();
        // A file that is not a note is edited as plain text, among nothing.
        let language = (!is_note(&path)).then(|| Language::of(&path));
        let among = among.filter(|_| language.is_none());
        let editor = if language.is_some() {
            Editor::plain(&text)
        } else {
            Editor::new(&text)
        };
        let saved = text;
        let width = measure(&style);
        let book = among.as_ref().map_or_else(FontBook::new, |among| {
            FontBook::for_project(&among.document.project.root)
        });
        let mut pane = Self {
            path,
            editor,
            style,
            profile,
            chosen_profile: chosen.map(str::to_owned),
            profiles,
            among,
            citations: None,
            book,
            set: Kept::default(),
            kept: (KeptBlocks::default(), KeptBlocks::default()),
            view: NoteView::default(),
            width,
            scroll: 0.0,
            saved,
            kept_outside: None,
            save_due: None,
            opened: Instant::now(),
            goal_x: None,
            notes: Vec::new(),
            completing: None,
            jumped: false,
            aside: None,
            references: None,
            language,
        };
        pane.relayout();

        Ok(pane)
    }

    /// The note `forward` of this one in its document, or the one before
    /// it: none for the last note, or the first, or a note in no project.
    #[must_use]
    pub fn neighbor(&self, forward: bool) -> Option<PathBuf> {
        let found = self.among.as_ref().and_then(|among| {
            let index = if forward {
                among.index.checked_add(1)
            } else {
                among.index.checked_sub(1)
            }?;
            among
                .text
                .notes
                .get(index)
                .map(|entry| among.document.project.root.join(&entry.place.relative))
        });

        found
    }

    /// The file's name: a note's without its extension, any other file's
    /// whole, so its kind shows.
    #[must_use]
    pub fn name(&self) -> String {
        let name = if self.language.is_some() {
            self.path.file_name()
        } else {
            self.path.file_stem()
        };

        name.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    /// The window's title: the note's name, marked while unsaved.
    #[must_use]
    pub fn title(&self) -> String {
        let name = self
            .path
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());

        if self.is_dirty() {
            format!("{name} ●")
        } else {
            name
        }
    }

    /// Whether the text differs from what was last saved, so undoing back
    /// to the saved text leaves nothing to save.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.editor.text() != self.saved
    }

    /// Sets the editor's clock to `now`, so typing is undone in the bursts
    /// it was typed in.
    fn tell_time(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.opened).as_millis();
        self.editor
            .set_time(u64::try_from(elapsed).unwrap_or(u64::MAX));
    }

    /// After a change at `now`: laid out again, and a save put off until
    /// the writer pauses.
    fn changed(&mut self, now: Instant) {
        self.save_due = self.is_dirty().then_some(now + beresta::timing::AUTOSAVE);
        self.relayout();
    }

    /// Does what a key asks at `now`; true when the note changed or moved.
    pub fn key(&mut self, action: Action, now: Instant) -> bool {
        self.tell_time(now);
        // A key puts a box away, and Escape does only that, keeping the
        // cursor up; a modifier pressed alone leaves it.
        let put_away = action != Action::Nothing && self.aside.take().is_some();
        let action = if put_away && action == Action::Run(Command::PutCursorDown) {
            Action::Nothing
        } else {
            action
        };
        // With no cursor, keys that would move or edit wait for a click.
        let is_without_cursor = matches!(
            action,
            Action::Run(
                Command::Undo | Command::Redo | Command::SelectAll | Command::PutCursorDown
            ) | Action::Save
                | Action::Copy
                | Action::Cut
                | Action::Paste
                | Action::Nothing
        );
        let action = if self.editor.has_cursor() || is_without_cursor {
            action
        } else {
            Action::Nothing
        };
        if matches!(action, Action::Run(Command::SelectAll)) {
            self.editor.set_has_cursor(true);
        }
        let before = self.editor.text().to_owned();
        let is_typing = matches!(action, Action::Type(_) | Action::Run(Command::Backspace));
        self.jumped = matches!(action, Action::Run(Command::Jump { .. }));
        let chosen = self.choose(&action);
        let is_vertical = matches!(
            action,
            Action::Run(Command::Move {
                unit: Unit::Line,
                ..
            })
        );
        if !is_vertical {
            self.goal_x = None;
        }
        let handled = chosen.unwrap_or_else(|| match action {
            Action::Run(Command::Move {
                unit: Unit::Line,
                forward,
                extend,
            }) => {
                self.move_vertically(forward, extend);
                true
            }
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
            // The clipboard is the app's to reach; these come back through
            // `cut` and `paste`.
            Action::Copy | Action::Cut | Action::Paste | Action::Nothing => false,
        });
        if self.editor.text() == before {
            self.relayout();
        } else {
            if self.language.is_none() {
                self.editor.rewrap(self.line_length());
            }
            self.changed(now);
        }
        if chosen.is_none() {
            self.completing = if is_typing && self.language.is_none() {
                self.offer()
            } else {
                None
            };
        }

        handled || put_away
    }

    /// What a key does while names are offered: Up and Down move the
    /// choice, Enter and Tab take it, Escape puts the list away. None when
    /// no names are offered or the key is not one of these.
    fn choose(&mut self, action: &Action) -> Option<bool> {
        let completing = self.completing.as_mut()?;
        let chosen = match action {
            Action::Run(Command::Move {
                unit: Unit::Line,
                forward,
                extend: false,
            }) => {
                completing.step(if *forward { 1 } else { -1 });
                Some(true)
            }
            Action::Run(Command::Enter | Command::Indent) => {
                let completing = self.completing.take()?;
                if let Some(choice) = completing.chosen() {
                    self.editor.accept(&completing.completion, choice);
                }
                Some(true)
            }
            Action::Run(Command::PutCursorDown) => {
                self.completing = None;
                Some(true)
            }
            _ => None,
        };

        chosen
    }

    /// The names to offer at the cursor, if it is where a name goes.
    fn offer(&self) -> Option<Completing> {
        let head = self.editor.selection().main().head;
        let text = self.editor.text();
        let line_start = text[..head].rfind('\n').map_or(0, |at| at + 1);
        let before = &text[line_start..head];
        // Gathering the names reads the project's folders, so it waits
        // until a name could go here.
        let may_name = before.contains("[[") || before.contains("[@") || before.starts_with(":::");

        may_name
            .then(|| self.editor.completion(&self.names()))
            .flatten()
            .map(Completing::new)
    }

    /// What the note can name: the vault's notes, the document's labels
    /// with what they print, the bibliography's works, and the images in
    /// reach of the note.
    #[must_use]
    pub fn names(&self) -> Names {
        let directory = self.path.parent().unwrap_or(&self.path);
        let root = self
            .among
            .as_ref()
            .map_or(directory, |among| among.document.project.root.as_path());
        let references = self.among.as_ref().map_or_else(Vec::new, |among| {
            among
                .text
                .references
                .iter()
                .map(|(label, printed)| (label.clone(), printed.clone()))
                .collect()
        });
        let library = self
            .among
            .as_ref()
            .and_then(|among| among.document.bibliography.as_ref())
            .map_or_else(Vec::new, |bibliography| {
                bibliography
                    .references
                    .values()
                    .map(|work| {
                        let year = work.year.as_deref().unwrap_or_default();
                        (
                            work.handle.clone(),
                            format!("{} {year}", work.authors).trim().to_owned(),
                        )
                    })
                    .collect()
            });

        Names {
            notes: self.notes.clone(),
            references,
            library,
            figures: reachable_images(directory, root),
        }
    }

    /// The longest a paragraph's source line runs: the project's line
    /// length, or the default for a note in no project.
    #[must_use]
    pub fn line_length(&self) -> usize {
        self.among
            .as_ref()
            .map_or(DEFAULT_LINE_LENGTH, |among| among.document.line_length())
    }

    /// Moves the cursor to the line above or below as the note is laid
    /// out, not as its source is broken, so a wrapped paragraph is walked
    /// line by line. Past the first line or the last it goes to the note's
    /// start or end. A selection of several ranges becomes its main one.
    fn move_vertically(&mut self, forward: bool, extend: bool) {
        let range = self.editor.selection().main();
        let is_up = self.editor.has_cursor();
        let x = self
            .goal_x
            .or_else(|| self.view.caret(range.head).map(|caret| caret.x))
            .unwrap_or(0.0);
        let edge = if forward { self.editor.text().len() } else { 0 };
        let head = self.view.vertical(range.head, forward, x).unwrap_or(edge);
        let anchor = if extend { range.anchor } else { head };
        if is_up {
            self.editor.select(anchor, head);
            self.goal_x = Some(x);
        } else {
            // The first move only takes the cursor up, as the editor's own
            // motion does.
            self.editor.set_has_cursor(true);
        }
    }

    /// Cuts the selection, or the cursor's line, and gives what was cut.
    pub fn cut(&mut self, now: Instant) -> String {
        let cut = if self.editor.has_cursor() {
            self.tell_time(now);
            let cut = self.editor.cut();
            self.changed(now);
            cut
        } else {
            String::new()
        };

        cut
    }

    /// Pastes `pasted` where the selection is.
    pub fn paste(&mut self, pasted: &str, now: Instant) {
        if self.editor.has_cursor() {
            self.tell_time(now);
            self.editor.paste(pasted);
            self.changed(now);
        }
    }

    /// Reads the note again after it changed on disk. An edit made
    /// elsewhere is taken in only while this one has nothing unsaved, so
    /// the writer's typing is never lost; true when the text changed.
    pub fn take_in_disk(&mut self) -> bool {
        let shows_final_line = self.style.final_empty_line;
        let on_disk = beresta::files::read_text(&self.path)
            .ok()
            .map(|file| shown_text(&file, shows_final_line).to_owned());
        let changed = on_disk.filter(|text| *text != self.saved);
        if let Some(outside) = &changed {
            // The file is the truth, and another editor may have changed it while this one has
            // edits not yet saved: the two are merged from the text both began with, so neither
            // is lost. Where both changed the same lines the merge keeps this side's, and the
            // other's whole file is kept beside the note for the writer to compare.
            let text = if self.is_dirty() {
                let (merged, is_clashed) = merge_text(&self.saved, self.editor.text(), outside);
                if is_clashed {
                    self.kept_outside = keep_outside(&self.path, outside);
                }
                merged
            } else {
                outside.clone()
            };
            self.editor.set_text(&text);
            outside.clone_into(&mut self.saved);
            self.relayout();
        }

        changed.is_some()
    }

    /// Sets the note again in its project's style, after the profile
    /// changed.
    pub fn restyle(&mut self) {
        let (style, profile, among) = style_for(&self.path, self.chosen_profile.as_deref());
        // A change to whether the last line break is shown takes the text
        // through its file form, unsaved edits and all.
        if style.final_empty_line != self.style.final_empty_line {
            let was = self.style.final_empty_line;
            let now = style.final_empty_line;
            let text = file_text(self.editor.text(), was).into_owned();
            let saved = file_text(&self.saved, was);
            self.editor.set_text(shown_text(&text, now));
            self.saved = shown_text(&saved, now).to_owned();
        }
        self.style = style;
        self.profile = profile;
        self.among = among;
        self.profiles = profiles_of(&self.path);
        self.relayout();
    }

    /// Sets the note through the profile `chosen`, when its project has
    /// one by that name, or through the project's own.
    pub fn set_profile(&mut self, chosen: Option<String>) {
        self.chosen_profile = chosen;
        self.restyle();
    }

    /// The profile the note's pages are laid out and exported through: the
    /// one chosen, when its project has it, or none for the project's own.
    #[must_use]
    pub fn profile_in_force(&self) -> Option<&str> {
        self.chosen_profile
            .as_deref()
            .filter(|chosen| *chosen == self.profile)
    }

    /// Prints the note's citations in `style`, or as the profile says when
    /// it is none.
    pub fn set_citations(&mut self, style: Option<CitationStyle>) {
        self.citations = style;
        self.relayout();
    }

    /// How the note's citations print: as chosen for the view, else as its
    /// profile says.
    #[must_use]
    pub fn citation_style(&self) -> CitationStyle {
        let style = self.citations.unwrap_or_else(|| {
            self.among
                .as_ref()
                .map_or_default(|among| CitationStyle::from_profile(&among.document.profile))
        });

        style
    }

    /// Lays the file out again after a change: a plain file line by line,
    /// a note among its project.
    pub fn relayout(&mut self) {
        match self.language {
            Some(language) => {
                self.view = self.editor.lay_out_plain(
                    &self.style,
                    &mut self.book,
                    &mut self.set,
                    self.width,
                    language,
                );
            }
            None => self.relayout_note(),
        }
    }

    /// Lays a note out again among its project, the document first taking
    /// in the text as edited so its numbers count what is on the page.
    fn relayout_note(&mut self) {
        let text = self.editor.text();
        if let Some(among) = self.among.as_mut() {
            let is_stale = among
                .text
                .notes
                .get(among.index)
                .is_some_and(|note| note.source != text);
            if is_stale {
                among
                    .text
                    .take_parsed_source(among.index, text, self.editor.tree());
            }
            among.text.citation_style = self
                .citations
                .unwrap_or_else(|| CitationStyle::from_profile(&among.document.profile));
        }
        let setting = self.among.as_ref().map(|among| Setting {
            document: &among.document,
            text: &among.text,
            index: among.index,
        });
        self.view = self.editor.lay_out_kept(
            &self.style,
            &mut self.book,
            &mut self.set,
            setting.as_ref(),
            self.width,
            &mut self.kept.0,
        );
        let heading = self
            .among
            .as_ref()
            .and_then(|among| {
                among
                    .document
                    .profile
                    .setting("bibliography.references_heading_text")
                    .and_then(toml::Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "References".to_owned());
        let listed = asides::references(
            self.editor.text(),
            self.editor.tree(),
            self.sources(),
            &heading,
        );
        self.references = listed.map(|source| {
            Editor::new(&source).lay_out_references_kept(
                &self.style,
                &mut self.book,
                &mut self.set,
                self.width,
                &mut self.kept.1,
            )
        });
    }

    /// Where the note's citations are looked up.
    fn sources(&self) -> Sources<'_> {
        Sources {
            bibliography: self
                .among
                .as_ref()
                .and_then(|among| among.document.bibliography.as_ref()),
            document: self.among.as_ref().map(|among| &among.text),
        }
    }

    /// The space the works the note cites take below it, with the gap
    /// before them.
    fn references_height(&self) -> f32 {
        self.references.as_ref().map_or(0.0, |references| {
            REFERENCES_GAP_LINES * self.style.text.size + references.height
        })
    }

    /// Shows what the mark at `(x, y)` of the column shows, a citation's
    /// works or with `raw` its bibliography entries, or a footnote's text,
    /// in a box beneath its line, kept within a window `height` of the
    /// column's points tall. Without `raw` the box follows the pointer,
    /// leaving when it leaves the mark and its box; a raw box stays until
    /// put away. True when what is shown changed.
    pub fn show_aside(&mut self, (x, y): (f32, f32), raw: bool, height: f64) -> bool {
        let is_note = self.language.is_none();
        let is_over_box = self.aside.as_ref().is_some_and(|shown| {
            let (left, top) = shown.origin;
            (left..left + shown.size.0).contains(&x) && (top..top + shown.size.1).contains(&y)
        });
        let found = self
            .view
            .under(x, y)
            .filter(|_| is_note)
            .and_then(|offset| {
                asides::aside_at(
                    self.editor.text(),
                    self.editor.tree(),
                    offset,
                    self.sources(),
                    raw,
                )
            });
        let is_kept = is_over_box || self.aside.as_ref().is_some_and(|shown| shown.raw && !raw);
        let is_same = match (&found, &self.aside) {
            (Some(aside), Some(shown)) => aside.span == shown.span && raw == shown.raw,
            _ => false,
        };
        let changed = match found {
            Some(_) if is_same || (is_kept && !raw) => false,
            Some(aside) => {
                self.aside = Some(self.set_aside(aside, (x, y), raw, height));
                true
            }
            None if is_kept => false,
            None => self.aside.take().is_some(),
        };

        changed
    }

    /// Lays out what `aside` shows, in a box under the line at `(x, y)`,
    /// or above it when the window has no room below.
    fn set_aside(&mut self, aside: Aside, (x, y): (f32, f32), raw: bool, height: f64) -> Shown {
        let width = if aside.is_toml {
            (0.9 * self.width).min(46.0 * self.style.text.size)
        } else {
            (0.7 * self.width).min(34.0 * self.style.text.size)
        };
        let inner = width - 2.0 * ASIDE_PAD;
        let printed = aside.printed.and_then(|place| {
            let among = self.among.as_ref()?;
            NoteView::printed(
                &self.style,
                &mut self.book,
                &mut self.set,
                &among.document,
                &among.text,
                place,
                inner,
            )
        });
        let view = if let Some(printed) = printed {
            printed
        } else if aside.is_toml {
            let lines: Vec<_> = aside.source.lines().map(highlight::toml).collect();
            NoteView::code(&lines, &self.style, &mut self.book, &mut self.set, inner)
        } else {
            Editor::new(&aside.source).lay_out_in(
                &self.style,
                &mut self.book,
                &mut self.set,
                None,
                inner,
            )
        };
        let size = (width, view.height + 2.0 * ASIDE_PAD);
        let line = self
            .view
            .lines
            .iter()
            .find(|line| line.top <= y && y < line.top + line.height);
        let (line_top, line_bottom) =
            line.map_or((y, y), |line| (line.top, line.top + line.height));
        let gap = 0.3 * self.style.text.size;
        let window_bottom = self.scroll + height - f64::from(self.top());
        let below = line_bottom + gap;
        let top = if f64::from(below + size.1) > window_bottom && line_top - gap - size.1 > 0.0 {
            line_top - gap - size.1
        } else {
            below
        };
        let left = (x - 2.0 * ASIDE_PAD).clamp(0.0, (self.width - width).max(0.0));

        Shown {
            span: aside.span,
            raw,
            view,
            origin: (left, top),
            size,
        }
    }

    /// Writes the note, replacing the file at once so a reader never sees
    /// it half written.
    /// A note that fails to save stays unsaved and is tried again at the
    /// next change or on closing.
    pub fn save(&mut self) {
        // What another editor wrote since the last save or read is taken in first, so a save
        // never writes over it, even before the watcher has told of it.
        self.take_in_disk();
        let file = file_text(self.editor.text(), self.style.final_empty_line);
        let written = beresta::files::write_atomically(&self.path, file.as_bytes());
        if written.is_ok() {
            // A heading edited in a document of one note is its title, so
            // the document takes it.
            let is_retitled = titles::heading_of(&self.saved) != titles::heading_of(&file)
                && titles::heading_of(&file).is_some();
            if is_retitled {
                drop(titles::settle(&self.path, Some(titles::Side::Note)));
            }
            self.editor.text().clone_into(&mut self.saved);
        }
        self.save_due = None;
    }

    /// Saves if the writer has paused long enough by `now`; true when it
    /// did.
    pub fn save_if_due(&mut self, now: Instant) -> bool {
        let is_due = self.save_due.is_some_and(|due| due <= now);
        if is_due {
            self.save();
        }

        is_due
    }

    /// A press at `(x, y)` in the column, the `count`th of quick presses
    /// there, the first of which landed at `first`. One places the cursor,
    /// or with `extend` takes the selection to it; two take the word, or
    /// with `extend` everything touching it up to whitespace; three take
    /// the sentence, or with `extend` the paragraph. While the button is
    /// held the note keeps the look it had, so nothing moves under the
    /// pointer, and no cursor is drawn until it is let go. Gives where the
    /// press landed.
    pub fn press(
        &mut self,
        x: f32,
        y: f32,
        extend: bool,
        count: u8,
        first: Option<usize>,
    ) -> usize {
        self.editor.set_pointer_down(true);
        self.aside = None;
        let offset = first.unwrap_or_else(|| self.view.hit(x, y));
        let text = self.editor.text();
        let (anchor, head) = match (count, extend) {
            (0 | 1, true) if self.editor.has_cursor() => {
                (self.editor.selection().main().anchor, offset)
            }
            (0 | 1, _) => (offset, offset),
            (2, is_whole) => {
                let word = text::word_or_token_at(text, offset, is_whole);
                (word.start, word.end)
            }
            (_, false) => {
                let sentence = text::sentence_at(text, offset);
                (sentence.start, sentence.end)
            }
            (_, true) => {
                let paragraph = text::paragraph_at(text, offset);
                (paragraph.start, paragraph.end)
            }
        };
        self.editor.select(anchor, head);
        self.relayout();

        offset
    }

    /// Where the link, wikilink, or citation at `(x, y)` of the column
    /// leads, if one is there; nothing in a plain file.
    #[must_use]
    pub fn destination_at(&self, (x, y): (f32, f32)) -> Option<Destination> {
        self.view
            .under(x, y)
            .filter(|_| self.language.is_none())
            .and_then(|offset| {
                follow::destination_at(self.editor.text(), self.editor.tree(), offset)
            })
    }

    /// The note's project as one document for the reader, each note laid
    /// out as the editor lays it out with no cursor in it, at the width the
    /// note is laid out at; the note alone outside a project.
    pub fn reading(&mut self) -> Reading {
        let width = self.width;
        let views = if let Some(among) = &self.among {
            among
                .text
                .notes
                .iter()
                .enumerate()
                .map(|(n, entry)| {
                    let setting = Setting {
                        document: &among.document,
                        text: &among.text,
                        index: n,
                    };
                    let view = Editor::new(&entry.source).lay_out_in(
                        &self.style,
                        &mut self.book,
                        &mut self.set,
                        Some(&setting),
                        width,
                    );
                    (
                        among.document.project.root.join(&entry.place.relative),
                        view,
                    )
                })
                .collect()
        } else {
            let view = Editor::new(self.editor.text()).lay_out_in(
                &self.style,
                &mut self.book,
                &mut self.set,
                None,
                width,
            );
            vec![(self.path.clone(), view)]
        };
        let title = self
            .among
            .as_ref()
            .and_then(|among| among.document.info.title.clone())
            .unwrap_or_else(|| self.name());

        Reading::new(title, views, self.style.text.size)
    }

    /// Scrolls to `scroll`, kept within the column in a window `height` of
    /// its points tall.
    pub fn scroll_to(&mut self, scroll: f64, height: f64) {
        let most = (self.column_height(height) - height).max(0.0);
        self.scroll = scroll.clamp(0.0, most);
    }

    /// Puts the cursor at `offset` and scrolls it into a window `height` of
    /// the column's points tall, as a jump does: away from the edges.
    pub fn go_to(&mut self, offset: usize, height: f64) {
        self.aside = None;
        self.editor.set_has_cursor(true);
        self.editor.select(offset, offset);
        self.relayout();
        self.jumped = true;
        self.reveal_cursor(height);
    }

    /// Puts the cursor at `offset` and scrolls so that its line sits a fifth
    /// of the way down a window `height` of the column's points tall, as a
    /// heading chosen in the outline does, whether or not it was in sight.
    pub fn place_at(&mut self, offset: usize, height: f64) {
        self.go_to(offset, height);
        if let Some(caret) = self.view.caret(offset) {
            let top = f64::from(self.top() + caret.top);
            self.scroll_to(top - crate::view::PLACED * height, height);
        }
    }

    /// Where the figure or equation `key` is written in the project: the
    /// path of its note, and the offset in it; none outside a project or
    /// for a key that names nothing.
    #[must_use]
    pub fn reference_place(&self, key: &str) -> Option<(PathBuf, usize)> {
        self.among.as_ref().and_then(|among| {
            among.text.reference_place(key).map(|(n, offset)| {
                let place = &among.text.notes[n].place.relative;
                (among.document.project.root.join(place), offset)
            })
        })
    }

    /// The work `key`'s PDF beside the bibliography, or else in the
    /// library at `library`, or else the address it can be read at.
    #[must_use]
    pub fn work(&self, key: &str, library: Option<&Path>) -> Option<Opened> {
        let bibliography = self
            .among
            .as_ref()
            .and_then(|among| among.document.bibliography.as_ref())?;

        bibliography
            .paper(key)
            .or_else(|| library.and_then(|root| in_library(root, key)))
            .map(Opened::File)
            .or_else(|| bibliography.address(key).map(Opened::Address))
    }

    /// The pointer, held, moved to `(x, y)`: the selection runs from where
    /// it began to there.
    pub fn drag(&mut self, x: f32, y: f32) {
        let head = self.view.hit(x, y);
        let anchor = self.editor.selection().main().anchor;
        self.editor.select(anchor, head);
        self.relayout();
    }

    /// The button was let go: the cursor is drawn, and the note shows what
    /// the selection reveals.
    pub fn release(&mut self) {
        self.editor.set_pointer_down(false);
        self.editor.set_has_cursor(true);
        self.relayout();
    }

    /// Takes the cursor away, as a click outside the text does: nothing is
    /// selected, nothing revealed, and keys wait for a click.
    pub fn put_cursor_away(&mut self) {
        let head = self.editor.selection().main().head;
        self.editor.select(head, head);
        self.editor.set_has_cursor(false);
        self.relayout();
    }

    /// Selects `from..to` and scrolls it into a window `height` of the
    /// column's points tall.
    pub fn select(&mut self, from: usize, to: usize, height: f64) {
        self.editor.select(from, to);
        self.editor.set_has_cursor(true);
        self.goal_x = None;
        self.relayout();
        self.reveal_cursor(height);
    }

    /// The widest the note is set: the printed column's width.
    #[must_use]
    pub fn measure(&self) -> f32 {
        measure(&self.style)
    }

    /// Lays the note out `width` wide, if it is not already.
    #[allow(clippy::float_cmp, reason = "a width set is compared with itself")]
    pub fn set_width(&mut self, width: f32) {
        if width != self.width {
            self.width = width;
            self.relayout();
        }
    }

    /// The space above the text, in the column's points.
    #[must_use]
    pub fn top(&self) -> f32 {
        TOP_EMS * self.style.text.size
    }

    /// The column's height with the space above and below the text, in a
    /// window `height` of the column's points tall.
    #[must_use]
    pub fn column_height(&self, height: f64) -> f64 {
        f64::from(self.top() + self.view.height + self.references_height()) + BOTTOM_SHARE * height
    }

    /// Scrolls so the cursor is in a window `height` of the column's points
    /// tall. After a jump it is kept between a quarter and three quarters
    /// of the way down, so a jump never lands at an edge; otherwise it is
    /// kept just inside.
    pub fn reveal_cursor(&mut self, height: f64) {
        let head = self.editor.selection().main().head;
        let (space, band) = if self.jumped {
            (0.25 * height, 0.25 * height)
        } else {
            (f64::from(self.style.text.size), 0.0)
        };
        if let Some(caret) = self.view.caret(head) {
            let top = f64::from(self.top() + caret.top);
            let bottom = top + f64::from(caret.height);
            if top < self.scroll + band {
                self.scroll = (top - space).max(0.0);
            } else if bottom > self.scroll + height - band {
                self.scroll = bottom + space - height;
            }
        }
        self.scroll = self
            .scroll
            .clamp(0.0, (self.column_height(height) - height).max(0.0));
    }

    /// Scrolls by `amount` of the column's points in a window `height` of
    /// them tall.
    pub fn scroll_by(&mut self, amount: f64, height: f64) {
        let most = (self.column_height(height) - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// The words of the note, as the status bar counts them.
    #[must_use]
    pub fn word_count(&self) -> usize {
        self.editor
            .text()
            .split(|character: char| !(character.is_alphanumeric() || character == '\''))
            .filter(|word| !word.is_empty())
            .count()
    }

    /// The cursor's line and column, counted from one.
    #[must_use]
    pub fn line_and_column(&self) -> (usize, usize) {
        let text = self.editor.text();
        let head = self.editor.selection().main().head.min(text.len());
        let line = beresta::editor::text::line_at(text, head);

        (line.number, text[line.from..head].chars().count() + 1)
    }

    /// What is drawn: `marks` and the selection behind the text, the
    /// text, dots under the `misspelled` words, and the cursor while it is
    /// up, in the column's points.
    #[must_use]
    pub fn items(&self, marks: &[Range<usize>], misspelled: &[Range<usize>]) -> Vec<Item> {
        self.items_within(marks, misspelled, f32::MIN..f32::MAX)
    }

    /// As [`NotePane::items`], with only what reaches the heights `shown`
    /// of the column: what the window shows of a long note, so a frame
    /// draws a screen's worth, not the whole note.
    #[must_use]
    pub fn items_within(
        &self,
        marks: &[Range<usize>],
        misspelled: &[Range<usize>],
        shown: Range<f32>,
    ) -> Vec<Item> {
        let reaches = |item: &Item| item.reaches(shown.start, shown.end);
        let range = self.editor.selection().main();
        let mut items: Vec<Item> = marks
            .iter()
            .flat_map(|mark| self.view.selection_within(mark.start, mark.end, &shown))
            .map(|(x, top, width, height)| Item::Fill {
                origin: (x, top),
                size: (width, height),
                color: MARK,
            })
            .collect();
        items.extend(
            self.view
                .selection_within(range.from(), range.to(), &shown)
                .into_iter()
                .filter(|_| !range.is_empty())
                .map(|(x, top, width, height)| Item::Fill {
                    origin: (x, top),
                    size: (width, height),
                    color: SELECTED,
                }),
        );
        items.extend(self.view.items.iter().filter(|item| reaches(item)).cloned());
        items.extend(
            misspelled
                .iter()
                .flat_map(|word| self.view.selection_within(word.start, word.end, &shown))
                .flat_map(|(x, top, width, height)| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a word is a few dots wide"
                    )]
                    let count = (width / DOT_STEP).ceil().max(1.0) as usize;
                    (0..count).map(move |n| {
                        #[allow(clippy::cast_precision_loss, reason = "a word is a few dots wide")]
                        let left = x + n as f32 * DOT_STEP;
                        Item::Fill {
                            origin: (left, top + height - DOT),
                            size: (DOT, DOT),
                            color: MISSPELLED,
                        }
                    })
                }),
        );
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
        if let Some(references) = &self.references {
            let below = self.view.height + REFERENCES_GAP_LINES * self.style.text.size;
            items.extend(
                references
                    .items
                    .iter()
                    .cloned()
                    .map(|item| item.moved(0.0, below))
                    .filter(reaches),
            );
        }
        if let Some(shown) = &self.aside {
            let (left, top) = shown.origin;
            items.push(Item::Fill {
                origin: (left - 1.0, top - 1.0),
                size: (shown.size.0 + 2.0, shown.size.1 + 2.0),
                color: ASIDE_BORDER,
            });
            items.push(Item::Fill {
                origin: shown.origin,
                size: shown.size,
                color: ASIDE_GROUND,
            });
            items.extend(
                shown
                    .view
                    .items
                    .iter()
                    .cloned()
                    .map(|item| item.moved(left + ASIDE_PAD, top + ASIDE_PAD)),
            );
        }

        items
    }
}

/// The PDF of the work `handle` in the library at `root`, when the library
/// has it here: a project's references copy the entries of the works it
/// cites, whose files stay in the library.
fn in_library(root: &Path, handle: &str) -> Option<PathBuf> {
    let library = beresta::library::Library::open(root).ok()?;

    library.work(handle).and_then(|work| library.path_of(work))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::NamedKey;
    use beresta::document::layout::pages::Item;
    use beresta::editor::jumps::Landmark;

    fn plain() -> Modifiers {
        Modifiers::NONE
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
            action(&Key::Named(NamedKey::ArrowLeft), None, Modifiers::SHIFT),
            Action::Run(Command::Move {
                unit: Unit::Character,
                forward: false,
                extend: true
            })
        );
    }

    #[test]
    fn control_jumps_forward_and_with_shift_back_and_never_types() {
        let jump = |landmark, forward| Action::Run(Command::Jump { landmark, forward });
        let action = |key: &Key, typed, held| action_on(key, typed, held, Keyboard::Apple);
        let control = Modifiers::CONTROL;
        let back = Modifiers::CONTROL | Modifiers::SHIFT;
        assert_eq!(
            action(&Key::Character("m".into()), Some("\r"), control),
            jump(Landmark::Equation, true)
        );
        assert_eq!(
            action(&Key::Character("2".into()), Some("2"), back),
            jump(Landmark::Heading(2), false)
        );
        assert_eq!(
            action(&Key::Character("q".into()), Some("q"), control),
            Action::Nothing
        );
        // ⌘M makes inline math, and ⌘L no list.
        assert_eq!(
            action(&Key::Character("m".into()), Some("m"), Modifiers::COMMAND),
            Action::Run(Command::Math)
        );
        assert_ne!(
            action(&Key::Character("l".into()), Some("l"), Modifiers::COMMAND),
            Action::Run(Command::BulletList)
        );
    }

    #[test]
    fn a_pc_keyboard_jumps_with_alt_moves_with_control_and_types_with_alt_graph() {
        let action = |key: &str, typed, held| {
            action_on(&Key::Character(key.into()), typed, held, Keyboard::Pc)
        };
        let alt = Modifiers::ALT;
        let control = Modifiers::CONTROL;
        assert_eq!(
            action("m", Some("m"), alt),
            Action::Run(Command::Jump {
                landmark: Landmark::Equation,
                forward: true
            })
        );
        assert_eq!(action("w", Some("w"), alt), Action::Nothing);
        assert_eq!(action("b", Some("b"), control), Action::Run(Command::Bold));
        assert_eq!(
            action_on(
                &Key::Named(crate::keys::NamedKey::ArrowRight),
                None,
                control,
                Keyboard::Pc
            ),
            Action::Run(Command::Move {
                unit: Unit::Word,
                forward: true,
                extend: false
            })
        );
        // AltGr, as Control and Alt, types what it makes; with a digit it
        // stays the shortcut it is.
        assert_eq!(
            action("€", Some("€"), control | alt),
            Action::Type("€".to_owned())
        );
        assert_ne!(
            action("1", None, control | alt),
            Action::Type("1".to_owned())
        );
    }

    #[test]
    fn a_file_that_is_not_a_note_is_edited_as_plain_text() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let long = format!("{{\n  \"title\": \"{}\"\n}}\n", ["word"; 60].join(" "));
        let path = root.path().join("settings.json");
        std::fs::write(&path, &long).expect("the file is written");
        let mut pane = NotePane::open(path).expect("it opens");
        pane.editor.set_has_cursor(true);
        assert_eq!(pane.language, Some(Language::Json));
        assert_eq!(pane.name(), "settings.json");
        assert!(!is_editable(Path::new("paper.pdf")));
        assert!(is_editable(Path::new("library.toml")));

        // The key's line wraps on screen but keeps its one line in the file.
        let after_brace = 1;
        pane.editor.select(after_brace, after_brace);
        let now = Instant::now();
        pane.key(Action::Run(Command::Enter), now);
        for typed in ["$", "("] {
            pane.key(Action::Type(typed.to_owned()), now);
        }
        pane.key(Action::Run(Command::Bold), now);
        let text = pane.editor.text().to_owned();
        assert!(text.starts_with("{\n$(\n  \"title\""), "{text:?}");
        assert_eq!(
            text.lines().count(),
            long.lines().count() + 1,
            "nothing rewrapped"
        );
        let key_line = text.find("\"title\"").expect("the key");
        pane.editor.select(key_line, key_line);
        pane.key(Action::Run(Command::Enter), now);
        assert!(
            pane.editor.text()[key_line..].starts_with("\n  \"title\""),
            "the indent is kept"
        );
        let rows = pane
            .view
            .lines
            .iter()
            .filter(|line| line.stops.iter().any(|stop| stop.offset > key_line + 20))
            .count();
        assert!(rows > 2, "the long line wraps on screen: {rows}");
    }

    #[test]
    fn a_reference_shows_its_equation_as_it_prints_while_the_pointer_rests_on_it() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[equations]\nnumbered = true\n",
        )
        .expect("the profile is written");
        let text = "See [@eq:gauss] here.\n\n$$\nE = 1\n$$\n{#first}\n\n$$\nB = 0\n$$\n{#gauss}\n";
        let path = root.path().join("Note.md");
        std::fs::write(&path, text).expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        pane.editor.set_has_cursor(true);
        let at = text.find("eq:gauss").expect("the reference");
        let carets: Vec<_> = (at - 2..at + 9)
            .filter_map(|offset| pane.view.caret(offset))
            .collect();
        let (first, last) = (
            carets.first().expect("drawn"),
            carets.last().expect("drawn"),
        );
        let point = (
            f32::midpoint(first.x, last.x),
            first.top + 0.5 * first.height,
        );
        assert!(pane.show_aside(point, false, 800.0));
        let shown = pane.aside.as_ref().expect("a box");
        assert_eq!(
            shown.span,
            text.find("[@").expect("it")..text.find(" here").expect("it")
        );
        let texts: String = shown
            .view
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some(run.text.to_string()),
                _ => None,
            })
            .collect();
        assert!(
            texts.contains("(2)"),
            "the second equation, with its number: {texts:?}"
        );
        assert!(!texts.contains("See"), "the equation alone: {texts:?}");
    }

    #[test]
    fn a_mark_shows_its_work_or_its_footnote_while_the_pointer_rests_on_it() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\nreferences = \"library.toml\"\n",
        )
        .expect("the profile is written");
        std::fs::write(
            root.path().join("library.toml"),
            "[[papers]]\nhandle = \"page-1993\"\nyear = 1993\n\
             title = \"Information in Black Hole Radiation\"\nauthors = \"Don N. Page\"\n",
        )
        .expect("the library is written");
        let text = "Radiation [@page-1993] and a note[^n].\n\n[^n]: A footnote.\n";
        let path = root.path().join("Note.md");
        std::fs::write(&path, text).expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        pane.editor.set_has_cursor(true);
        let height = 800.0;
        let point_of = |pane: &NotePane, at: &str| {
            let caret = pane
                .view
                .caret(text.find(at).expect("the mark"))
                .expect("a place");
            (caret.x + 0.5, caret.top + 0.5 * caret.height)
        };
        let citation = text.find("[@").expect("a citation")..text.find(" and").expect("and");
        let footnote = text.find("[^n]").expect("a footnote mark");
        let shown = |pane: &NotePane| {
            pane.aside
                .as_ref()
                .map(|shown| (shown.span.clone(), shown.raw))
        };

        // The works the note cites are listed below it.
        let bare = f64::from(pane.top() + pane.view.height) + BOTTOM_SHARE * height;
        assert!(pane.column_height(height) > bare + 20.0);
        assert!(pane.items(&[], &[]).iter().any(|item| matches!(
            item,
            Item::Text { run, .. } if run.text.contains("Page") && !text.contains("Page")
        )));

        let on_citation = point_of(&pane, "[@");
        assert!(pane.show_aside(on_citation, false, height));
        assert_eq!(shown(&pane), Some((citation.clone(), false)));
        assert!(
            !pane.show_aside(on_citation, false, height),
            "resting changes nothing"
        );
        let off = (pane.width + 40.0, on_citation.1);
        assert!(pane.show_aside(off, false, height));
        assert_eq!(shown(&pane), None, "it leaves with the pointer");
        pane.show_aside(point_of(&pane, "[^n]"), false, height);
        assert_eq!(shown(&pane), Some((footnote..footnote + 4, false)));

        // A right press shows the entry as written, which stays until put away.
        assert!(pane.show_aside(on_citation, true, height));
        assert_eq!(shown(&pane), Some((citation, true)));
        pane.show_aside(off, false, height);
        assert!(pane.aside.is_some(), "it stays as the pointer leaves");
        assert!(pane.key(Action::Run(Command::PutCursorDown), Instant::now()));
        assert_eq!(shown(&pane), None);
        assert!(pane.editor.has_cursor(), "Escape put away only the box");
        pane.show_aside(on_citation, true, height);
        pane.press(off.0, off.1, false, 1, None);
        assert_eq!(shown(&pane), None, "a click puts it away");
    }

    #[test]
    fn a_jump_brings_the_cursor_between_a_quarter_and_three_quarters_down() {
        let paragraphs: Vec<String> = (0..60).map(|n| format!("Paragraph {n}.")).collect();
        let (_root, mut pane) = pane(&paragraphs.join("\n\n"));
        let height = 400.0;
        let caret_at = |pane: &NotePane| {
            let head = pane.editor.selection().main().head;
            let caret = pane.view.caret(head).expect("a caret");
            (f64::from(pane.top() + caret.top) - pane.scroll) / height
        };
        let jump = |forward| {
            Action::Run(Command::Jump {
                landmark: Landmark::Paragraph,
                forward,
            })
        };
        for _ in 0..30 {
            pane.key(jump(true), Instant::now());
            pane.reveal_cursor(height);
            let place = caret_at(&pane);
            // At the top of the note there is nothing above to scroll to.
            let at_top = pane.scroll == 0.0;
            assert!(at_top || (0.2..=0.8).contains(&place), "{place}");
        }
        assert!(pane.scroll > 0.0, "the jumps scrolled");
        let scrolled = pane.scroll;
        pane.key(jump(false), Instant::now());
        pane.reveal_cursor(height);
        assert!(
            (pane.scroll - scrolled).abs() < 1e-9,
            "a jump within the band does not scroll"
        );
        // An arrow key keeps the cursor just inside, as before.
        let down = Action::Run(Command::Move {
            unit: Unit::Line,
            forward: true,
            extend: false,
        });
        for _ in 0..20 {
            pane.key(down.clone(), Instant::now());
            pane.reveal_cursor(height);
        }
        assert!(caret_at(&pane) > 0.8, "{}", caret_at(&pane));
    }

    #[test]
    fn command_keys_format_and_save_and_never_type() {
        // ⌘ on Apple's keyboards, Control elsewhere.
        let command = crate::menus::COMMAND;
        assert_eq!(
            action(&Key::Character("b".into()), Some("b"), command),
            Action::Run(Command::Bold)
        );
        assert_eq!(
            action(&Key::Character("s".into()), Some("s"), command),
            Action::Save
        );
        assert_eq!(
            action(&Key::Character("q".into()), Some("q"), command),
            Action::Nothing
        );
    }

    /// A note holding `text` in a project of its own with the default
    /// profile, and the directory that holds it.
    #[test]
    fn a_frame_draws_what_the_window_shows_of_a_long_note() {
        let text = "A line of the note.\n\n".repeat(200);
        let (_root, pane) = pane(&text);
        let all = pane.items(&[], &[]);
        let height = pane.view.height;
        assert!(height > 2000.0, "a long note");
        let shown = pane.items_within(&[], &[], 500.0..900.0);
        assert!(!shown.is_empty() && shown.len() < all.len() / 4);
        let text = |items: &[Item], within: bool| -> Vec<Item> {
            items
                .iter()
                .filter(|item| matches!(item, Item::Text { .. }))
                .filter(|item| !within || item.reaches(500.0, 900.0))
                .cloned()
                .collect()
        };
        assert_eq!(text(&shown, false), text(&all, true));
    }

    fn pane(text: &str) -> (tempfile::TempDir, NotePane) {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(root.path().join(".beresta/profiles/article.toml"), "")
            .expect("the profile is written");
        let path = root.path().join("Note.md");
        std::fs::write(&path, text).expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        // As a click would.
        pane.editor.set_has_cursor(true);

        (root, pane)
    }

    fn down(extend: bool) -> Action {
        Action::Run(Command::Move {
            unit: Unit::Line,
            forward: true,
            extend,
        })
    }

    #[test]
    fn down_walks_a_wrapped_paragraph_line_by_line() {
        let text = "word ".repeat(120);
        let (_root, mut pane) = pane(text.trim_end());
        pane.editor.select(7, 7);
        pane.editor.set_has_cursor(true);
        let start = pane.view.caret(7).expect("a caret");
        pane.key(down(false), Instant::now());
        let head = pane.editor.selection().main().head;
        let below = pane.view.caret(head).expect("a caret");
        assert!(head > 7 && head < text.len() / 2);
        assert!(below.top > start.top);
        assert!(pane.editor.selection().main().is_empty());
    }

    #[test]
    fn down_with_shift_extends_and_on_the_last_line_goes_to_the_end() {
        let (_root, mut pane) = pane("one two");
        pane.editor.select(2, 2);
        pane.editor.set_has_cursor(true);
        pane.key(down(true), Instant::now());
        let range = pane.editor.selection().main();
        assert_eq!((range.anchor, range.head), (2, 7));
    }

    #[test]
    fn the_goal_holds_through_a_short_line() {
        let (_root, mut pane) = pane("a long first line\n\na long third line");
        pane.editor.select(10, 10);
        pane.editor.set_has_cursor(true);
        pane.key(down(false), Instant::now());
        assert_eq!(pane.editor.selection().main().head, 18);
        pane.key(down(false), Instant::now());
        let head = pane.editor.selection().main().head;
        assert!((26..=30).contains(&head), "{head}");
    }

    #[test]
    fn a_note_opens_without_a_cursor_and_keys_wait_for_a_click() {
        let (_root, mut pane) = pane("one two");
        pane.put_cursor_away();
        let opened = NotePane::open(pane.path.clone()).expect("it opens");
        assert!(!opened.editor.has_cursor());
        pane.key(Action::Type("x".to_owned()), Instant::now());
        pane.key(down(false), Instant::now());
        pane.paste("pasted", Instant::now());
        assert_eq!(pane.editor.text(), "one two");
        assert!(!pane.editor.has_cursor());
        pane.press(0.0, 0.0, false, 1, None);
        assert!(
            !pane.editor.has_cursor(),
            "no cursor while the button is held"
        );
        pane.release();
        assert!(pane.editor.has_cursor());
        pane.key(Action::Type("x".to_owned()), Instant::now());
        assert_eq!(pane.editor.text(), "xone two");
    }

    #[test]
    fn what_a_press_reveals_waits_for_the_button_to_be_let_go() {
        let text = "Some **bold** words.";
        // The cursor stands at the start, away from the bold.
        let (_root, mut pane) = pane(text);
        let drawn = |pane: &NotePane| -> String {
            pane.view
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Text { run, .. } => Some(run.text.to_string()),
                    _ => None,
                })
                .collect()
        };
        pane.press(0.0, 0.0, false, 1, Some(text.find("bold").expect("there")));
        assert!(!drawn(&pane).contains("**"), "{}", drawn(&pane));
        pane.release();
        assert!(drawn(&pane).contains("**"), "{}", drawn(&pane));
    }

    #[test]
    fn names_are_offered_as_a_link_a_citation_or_a_figure_is_typed() {
        let (root, pane) = pane("");
        std::fs::write(
            root.path().join("works.toml"),
            "[[papers]]\nhandle = \"page-1993\"\nauthors = \"Don N. Page\"\nyear = 1993\n\n\
             [[papers]]\nhandle = \"hawking-1975\"\nauthors = \"Stephen Hawking\"\nyear = 1975\n",
        )
        .expect("the bibliography");
        std::fs::write(
            root.path().join("+document.toml"),
            "[document]\nreferences = \"works.toml\"\n",
        )
        .expect("the profile");
        std::fs::create_dir(root.path().join("+figures")).expect("the figures");
        std::fs::write(root.path().join("+figures/loop.svg"), "").expect("an image");
        let mut pane = NotePane::open(pane.path.clone()).expect("it opens again");
        pane.editor.set_has_cursor(true);
        pane.notes = vec!["1. Bundles/1. Fibers.md".to_owned()];
        let now = Instant::now();
        let type_in = |pane: &mut NotePane, typed: &str| {
            for character in typed.chars() {
                pane.key(Action::Type(character.to_string()), now);
            }
        };
        let offered = |pane: &NotePane| -> Vec<String> {
            pane.completing
                .as_ref()
                .map_or_else(Vec::new, |completing| {
                    completing
                        .completion
                        .choices
                        .iter()
                        .map(|choice| choice.label.clone())
                        .collect()
                })
        };
        let run = |pane: &mut NotePane, command: Command| {
            pane.key(Action::Run(command), now);
        };
        let down = Command::Move {
            unit: Unit::Line,
            forward: true,
            extend: false,
        };

        type_in(&mut pane, "See [@");
        assert_eq!(offered(&pane), ["hawking-1975", "page-1993"]);
        run(&mut pane, down);
        run(&mut pane, Command::Enter);
        assert_eq!(pane.editor.text(), "See [@page-1993]");
        assert!(pane.completing.is_none());

        run(&mut pane, Command::SelectAll);
        type_in(&mut pane, "A [[fib");
        assert_eq!(offered(&pane), ["1. Fibers"]);
        run(&mut pane, Command::Indent);
        assert_eq!(pane.editor.text(), "A [[1. Fibers]]");

        run(&mut pane, Command::SelectAll);
        type_in(&mut pane, "::: figure l");
        assert_eq!(offered(&pane), ["loop.svg"]);
        run(&mut pane, Command::PutCursorDown);
        assert!(pane.completing.is_none() && pane.editor.has_cursor());
        let across = |forward| Command::Move {
            unit: Unit::Character,
            forward,
            extend: false,
        };
        run(&mut pane, across(false));
        assert!(pane.completing.is_none(), "moving offers nothing");
        run(&mut pane, across(true));
        run(&mut pane, Command::Backspace);
        assert_eq!(offered(&pane), ["loop.svg"]);
        type_in(&mut pane, "x");
        assert!(pane.completing.is_none(), "nothing fits");
    }

    #[test]
    fn quick_presses_take_the_word_the_token_the_sentence_and_the_paragraph() {
        let text = "A half-baked plan. It works.\n\nNext.";
        let (_root, mut pane) = pane(text);
        let at = text.find("baked").expect("there") + 1;
        let selected = |pane: &NotePane| {
            let range = pane.editor.selection().main();
            pane.editor.text()[range.from()..range.to()].to_owned()
        };
        pane.press(0.0, 0.0, false, 2, Some(at));
        assert_eq!(selected(&pane), "baked");
        pane.press(0.0, 0.0, true, 2, Some(at));
        assert_eq!(selected(&pane), "half-baked");
        pane.press(0.0, 0.0, false, 3, Some(at));
        assert_eq!(selected(&pane), "A half-baked plan.");
        pane.press(0.0, 0.0, true, 3, Some(at));
        assert_eq!(selected(&pane), "A half-baked plan. It works.");
        pane.release();
    }

    #[test]
    fn a_move_across_sets_a_new_goal() {
        let (_root, mut pane) = pane("abcdef\n\nabcdef\n\nabcdef");
        pane.editor.select(2, 2);
        pane.editor.set_has_cursor(true);
        pane.key(down(false), Instant::now());
        let right = Action::Run(Command::Move {
            unit: Unit::Character,
            forward: true,
            extend: false,
        });
        pane.key(right, Instant::now());
        assert_eq!(pane.editor.selection().main().head, 8);
        pane.key(down(false), Instant::now());
        pane.key(down(false), Instant::now());
        assert_eq!(pane.editor.selection().main().head, 16);
    }

    #[test]
    fn saving_writes_the_note_and_clears_the_mark() {
        let (root, mut pane) = pane("one");
        pane.key(Action::Type("!".to_owned()), Instant::now());
        assert!(pane.is_dirty() && pane.title().ends_with('●'));
        pane.key(Action::Save, Instant::now());
        assert!(!pane.is_dirty() && !pane.title().ends_with('●'));
        let written = std::fs::read_to_string(root.path().join("Note.md")).expect("it reads");
        assert_eq!(written, format!("{}\n", pane.editor.text()));
        assert_ne!(written, "one\n");
    }

    #[test]
    fn a_change_is_saved_once_the_writer_pauses() {
        let (root, mut pane) = pane("one");
        let start = Instant::now();
        pane.key(Action::Type("!".to_owned()), start);
        let later = start + beresta::timing::AUTOSAVE / 2;
        pane.key(Action::Type("?".to_owned()), later);
        assert!(!pane.save_if_due(start + beresta::timing::AUTOSAVE));
        assert!(pane.save_if_due(later + beresta::timing::AUTOSAVE));
        let written = std::fs::read_to_string(root.path().join("Note.md")).expect("it reads");
        assert_eq!(written, format!("{}\n", pane.editor.text()));
        assert_eq!(pane.save_due, None);
    }

    #[test]
    fn the_last_line_break_is_kept_in_the_file_and_shown_only_when_asked() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("made");
        let path = root.path().join("Note.md");
        std::fs::write(&path, "# Title\n\nLast line.\n").expect("written");
        let mut pane = NotePane::open(path.clone()).expect("it opens");
        assert_eq!(pane.editor.text(), "# Title\n\nLast line.");
        assert!(!pane.is_dirty());
        pane.editor.set_has_cursor(true);
        pane.key(Action::Type("!".to_owned()), Instant::now());
        pane.save();
        let written = std::fs::read_to_string(&path).expect("read");
        assert_eq!(written, "!# Title\n\nLast line.\n");

        // An edit made elsewhere is read the same way, and leaves the
        // note unchanged in the writer's eyes.
        std::fs::write(&path, "Changed.\n").expect("written");
        assert!(pane.take_in_disk());
        assert_eq!(pane.editor.text(), "Changed.");
        assert!(!pane.is_dirty());

        // The profile can show the line again, the text unchanged.
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[editor]\nfinal_empty_line = true\n",
        )
        .expect("written");
        pane.restyle();
        assert_eq!(pane.editor.text(), "Changed.\n");
        assert!(!pane.is_dirty());
        pane.save();
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "Changed.\n");
        assert_eq!(file_text("", false), "", "an empty file stays empty");
    }

    #[test]
    fn undoing_back_to_the_saved_text_leaves_nothing_to_save() {
        let (_root, mut pane) = pane("one");
        let start = Instant::now();
        pane.key(Action::Type("!".to_owned()), start);
        pane.key(
            Action::Run(Command::Undo),
            start + beresta::timing::AUTOSAVE / 4,
        );
        assert!(!pane.is_dirty());
        assert_eq!(pane.save_due, None);
    }

    #[test]
    fn typing_after_a_pause_is_undone_on_its_own() {
        let (_root, mut pane) = pane("");
        let start = Instant::now();
        pane.key(Action::Type("a".to_owned()), start);
        pane.key(
            Action::Type("b".to_owned()),
            start + 4 * beresta::timing::AUTOSAVE,
        );
        pane.key(
            Action::Run(Command::Undo),
            start + 5 * beresta::timing::AUTOSAVE,
        );
        assert_eq!(pane.editor.text(), "a");
    }

    #[test]
    fn cut_and_paste_move_text_and_put_off_a_save() {
        let (_root, mut pane) = pane("one two");
        let now = Instant::now();
        pane.editor.select(0, 4);
        assert_eq!(pane.cut(now), "one ");
        assert_eq!(pane.save_due, Some(now + beresta::timing::AUTOSAVE));
        pane.editor.select(3, 3);
        pane.paste(" one", now);
        assert_eq!(pane.editor.text(), "two one");
        assert!(pane.is_dirty());
    }

    #[test]
    fn an_edit_made_elsewhere_is_taken_in_and_merged_with_unsaved_changes() {
        let (root, mut pane) = pane("First line.\n\nSecond line.\n\nThird line.");
        let path = root.path().join("Note.md");
        std::fs::write(
            &path,
            "First line, from Helix.\n\nSecond line.\n\nThird line.\n",
        )
        .expect("written");
        assert!(pane.take_in_disk());
        assert!(pane.editor.text().starts_with("First line, from Helix."));
        assert!(!pane.is_dirty());
        assert!(!pane.take_in_disk());
        // An edit here, not yet saved, and another there meanwhile: both stay.
        let end = pane.editor.text().len();
        pane.editor.select(end, end);
        pane.key(Action::Type(" Here.".to_owned()), Instant::now());
        std::fs::write(
            &path,
            "First line, from Helix.\n\nSecond, again.\n\nThird line.\n",
        )
        .expect("written");
        assert!(pane.take_in_disk());
        assert!(pane.editor.text().contains("Second, again."));
        assert!(pane.editor.text().ends_with("Third line. Here."));
        assert_eq!(pane.kept_outside, None, "no lines clashed");
        // Saved before the watcher tells of a change, the change is still kept.
        std::fs::write(
            &path,
            "First, third time.\n\nSecond, again.\n\nThird line.\n",
        )
        .expect("written");
        pane.save();
        let file = std::fs::read_to_string(&path).expect("read");
        assert!(file.starts_with("First, third time.") && file.contains("Third line. Here."));
    }

    #[test]
    fn where_both_editors_changed_one_line_the_other_version_is_kept_beside() {
        let (root, mut pane) = pane("One line.");
        let path = root.path().join("Note.md");
        let end = pane.editor.text().len();
        pane.editor.select(end, end);
        pane.key(Action::Type(" Here.".to_owned()), Instant::now());
        std::fs::write(&path, "One line, from Helix.\n").expect("written");
        assert!(pane.take_in_disk());
        assert_eq!(pane.editor.text(), "One line. Here.");
        let kept = root.path().join(OUTSIDE_FOLDER).join("Note.md");
        assert_eq!(pane.kept_outside.as_deref(), Some(kept.as_path()));
        assert_eq!(
            std::fs::read_to_string(&kept).expect("kept"),
            "One line, from Helix."
        );
    }

    #[test]
    fn a_changed_profile_restyles_the_note() {
        let (root, mut pane) = pane("text");
        let before = pane.style.text.size;
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[typography]\nbase_size = \"20pt\"\n",
        )
        .expect("written");
        pane.restyle();
        assert!(
            (pane.style.text.size - before).abs() > 1.0,
            "{} {before}",
            pane.style.text.size
        );
    }

    #[test]
    fn a_note_in_no_project_opens_in_the_default_style() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("Loose.md");
        std::fs::write(&path, "# Loose\n\nText.").expect("the note is written");
        let pane = NotePane::open(path).expect("the note opens");
        assert!(pane.view.lines.len() > 1);
        assert!(NotePane::open(folder.path().join("Missing.md")).is_err());
    }

    #[test]
    fn an_equation_typed_above_another_numbers_it_again() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor is made");
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[equations]\nnumbered = true\n",
        )
        .expect("the profile is written");
        let path = root.path().join("Note.md");
        std::fs::write(&path, "Text.\n\n$$\ny = 2\n$$\n").expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        let numbers = |pane: &NotePane| {
            pane.view
                .items
                .iter()
                .filter(|item| matches!(item, Item::Text { run, .. } if run.text.starts_with('(')))
                .count()
        };
        assert_eq!(numbers(&pane), 1);
        pane.editor
            .set_text("$$\nx = 1\n$$\n\nText.\n\n$$\ny = 2\n$$\n");
        pane.relayout();
        assert_eq!(numbers(&pane), 2);
        let among = pane.among.as_ref().expect("the note is in its project");
        assert_eq!(among.text.notes[0].source, pane.editor.text());
    }

    #[test]
    fn the_status_counts_words_and_finds_the_cursor() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("Loose.md");
        std::fs::write(&path, "# One\n\nTwo don't ψ.").expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        assert_eq!(pane.word_count(), 4);
        pane.editor.select(13, 13);
        assert_eq!(pane.line_and_column(), (3, 7));
        pane.editor.select(0, 0);
        assert_eq!(pane.line_and_column(), (1, 1));
    }

    #[test]
    fn typing_wraps_the_paragraph_to_the_projects_line_length() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(folder.path().join(".beresta/profiles")).expect("the anchor");
        std::fs::write(
            folder.path().join(".beresta/profiles/article.toml"),
            "[source]\nline_length = 12\n",
        )
        .expect("the profile");
        let path = folder.path().join("Note.md");
        std::fs::write(&path, "one two").expect("the note is written");
        let mut pane = NotePane::open(path).expect("the note opens");
        assert_eq!(pane.line_length(), 12);
        pane.editor.select(7, 7);
        pane.editor.set_has_cursor(true);
        let now = Instant::now();
        for character in " three four".chars() {
            pane.key(Action::Type(character.to_string()), now);
        }
        assert_eq!(pane.editor.text(), "one two\nthree four");
    }

    #[test]
    fn a_note_in_no_project_sets_its_tables_as_they_print() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let path = folder.path().join("Loose.md");
        let table = "| a | b |\n|---|---|\n| 1 | 2 |\n";
        std::fs::write(&path, format!("Text.\n\n{table}")).expect("the note is written");
        let pane = NotePane::open(path).expect("the note opens");
        assert!(pane.among.is_some());
        let drawn: String = pane
            .view
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some(run.text.to_string()),
                _ => None,
            })
            .collect();
        assert!(!drawn.contains('|'), "{drawn}");
    }

    #[test]
    fn a_space_types_rather_than_scrolling() {
        assert_eq!(
            action(&Key::Named(NamedKey::Space), Some(" "), plain()),
            Action::Type(" ".to_owned())
        );
    }

    #[test]
    fn a_misspelled_word_is_dotted_beneath_from_its_start_to_its_end() {
        let root = tempfile::tempdir().expect("a temporary directory");
        let text = "The fiber is recieved here.";
        let path = root.path().join("Note.md");
        std::fs::write(&path, text).expect("the note is written");
        let pane = NotePane::open(path).expect("the note opens");
        let word = text.find("recieved").expect("the word")..text.find(" here").expect("after");
        let dots: Vec<(f32, f32)> = pane
            .items(&[], std::slice::from_ref(&word))
            .into_iter()
            .filter_map(|item| match item {
                Item::Fill { origin, color, .. } if color == MISSPELLED => Some(origin),
                _ => None,
            })
            .collect();
        let (x, top, width, height) = pane.view.selection(word.start, word.end)[0];
        assert!(dots.len() > 5, "{dots:?}");
        assert!(dots.iter().all(|(left, y)| {
            (x..x + width).contains(left) && *y >= top + 0.5 * height && *y < top + height
        }));
        assert!(pane.items(&[], &[]).iter().all(|item| !matches!(
            item,
            Item::Fill { color, .. } if *color == MISSPELLED
        )));
    }
}
