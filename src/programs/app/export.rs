//! Export: a note's whole document, or the note, as it falls in the
//! document or as a document of its own, built to a PDF beside it, on a
//! thread of its own so the window never waits; and the card that asks
//! which, and in what format.

use std::path::{Path, PathBuf};

use beresta::build::Standing;
use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;

use crate::note::CARET;
use crate::ui::{self, ACTIVE, BORDER, FAINT, HOVER, LabelLook, MUTED, Ui};

/// How much is exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The whole document the note belongs to.
    Document,
    /// The note as it falls in the whole document: numbered as there, its
    /// pages from the page it begins on.
    Note,
    /// The note as a document of its own, numbered from the start.
    NoteAlone,
}

impl Scope {
    /// Every scope, in the order the card offers them.
    pub const ALL: [Self; 3] = [Self::Document, Self::Note, Self::NoteAlone];

    /// What the card calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Document => "The whole document",
            Self::Note => "This note, as it falls in the document",
            Self::NoteAlone => "This note, as a document of its own",
        }
    }

    /// How the note is set when it is built without the rest.
    #[must_use]
    pub fn standing(self) -> Standing {
        let standing = match self {
            Self::NoteAlone => Standing::Alone,
            Self::Document | Self::Note => Standing::InDocument,
        };

        standing
    }
}

/// What `scope` of the note at `note` builds: its document's folder for
/// the whole document, the note itself otherwise.
///
/// # Errors
///
/// When the note is in no project, which has no document to build.
pub fn target(note: &Path, scope: Scope) -> Result<PathBuf, String> {
    let root = beresta::project::document_target(note)
        .map_err(|_| format!("{} is in no project, so it has no PDF", display_name(note)))?;

    Ok(match scope {
        Scope::Document => root,
        Scope::Note | Scope::NoteAlone => note.to_owned(),
    })
}

/// Builds `target` through `profile`, or its project's own when none, set
/// as `standing` says when it is part of a document: what to say when it
/// is done, or why it failed.
///
/// # Errors
///
/// When the build fails, with what failed.
pub fn run(target: &Path, profile: Option<&str>, standing: Standing) -> Result<String, String> {
    let built = beresta::build::build_as(target, profile, standing)
        .map_err(|error| format!("Export failed: {error}"))?;
    let pages = if built.pages == 1 { "page" } else { "pages" };

    Ok(format!(
        "Exported {}, {} {pages}",
        display_name(&built.output),
        built.pages
    ))
}

// =============================================================================
// The card
// =============================================================================

/// The card's width.
const WIDTH: f32 = 380.0;
/// The space inside its edge.
const INSET: f32 = 24.0;
/// The height of its head: its title and the note's name.
const HEAD: f32 = 76.0;
/// A choice's height.
const ROW: f32 = 32.0;
/// The format's line, beneath the choices.
const FORMAT: f32 = 44.0;
/// The foot, holding its buttons.
const FOOT: f32 = 58.0;
/// A button's size.
const BUTTON: (f32, f32) = (84.0, 30.0);

/// What a press on the card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Chooses what is exported.
    Scope(Scope),
    /// Exports what is chosen.
    Export,
    /// Closes the card, exporting nothing.
    Cancel,
    /// Nothing, but the card keeps the press.
    Card,
    /// Lands beside the card, which closes it.
    Outside,
}

/// The card that asks what of a note to export, and in what format.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The note exported, or whose document is.
    pub note: PathBuf,
    /// What of it is exported.
    pub scope: Scope,
    /// The profile it is built through, when the note shows one other than
    /// its project's own.
    pub profile: Option<String>,
}

impl Card {
    /// The card for `note`, its whole document chosen.
    #[must_use]
    pub fn of(note: &Path, profile: Option<String>) -> Self {
        Self {
            note: note.to_path_buf(),
            scope: Scope::Document,
            profile,
        }
    }

    /// The next choice, or with `forward` false the one before, around.
    pub fn step(&mut self, forward: bool) {
        let at = Scope::ALL
            .iter()
            .position(|scope| *scope == self.scope)
            .unwrap_or(0);
        let count = Scope::ALL.len();
        let next = if forward {
            (at + 1) % count
        } else {
            (at + count - 1) % count
        };
        self.scope = Scope::ALL[next];
    }

    /// Its top-left corner and size, in a window `size` big.
    #[must_use]
    pub fn frame(size: (f32, f32)) -> (f32, f32, f32, f32) {
        let width = WIDTH.min(0.9 * size.0);
        #[allow(clippy::cast_precision_loss, reason = "three choices")]
        let height = HEAD + Scope::ALL.len() as f32 * ROW + FORMAT + FOOT;

        (0.5 * (size.0 - width), 0.18 * size.1, width, height)
    }

    /// The row of the `n`th choice: its top-left corner and size.
    fn row(size: (f32, f32), n: usize) -> ((f32, f32), (f32, f32)) {
        let (left, top, width, _) = Self::frame(size);
        #[allow(clippy::cast_precision_loss, reason = "three choices")]
        let down = n as f32 * ROW;

        (
            (left + INSET - 8.0, top + HEAD + down),
            (width - 2.0 * INSET + 16.0, ROW),
        )
    }

    /// The Export button's corner, and Cancel's to its left.
    fn buttons(size: (f32, f32)) -> ((f32, f32), (f32, f32)) {
        let (left, top, width, height) = Self::frame(size);
        let y = top + height - 0.5 * FOOT - 0.5 * BUTTON.1;
        let export = (left + width - INSET - BUTTON.0, y);

        (export, (export.0 - 10.0 - BUTTON.0, y))
    }

    /// What a press at `point` does, in a window `size` big.
    #[must_use]
    pub fn hit(point: (f32, f32), size: (f32, f32)) -> Hit {
        let inside = |(origin, extent): ((f32, f32), (f32, f32))| {
            point.0 >= origin.0
                && point.0 < origin.0 + extent.0
                && point.1 >= origin.1
                && point.1 < origin.1 + extent.1
        };
        let (left, top, width, height) = Self::frame(size);
        let (export, cancel) = Self::buttons(size);
        let chosen = (0..Scope::ALL.len()).find(|n| inside(Self::row(size, *n)));
        match chosen {
            Some(n) => Hit::Scope(Scope::ALL[n]),
            None if inside((export, BUTTON)) => Hit::Export,
            None if inside((cancel, BUTTON)) => Hit::Cancel,
            None if inside(((left, top), (width, height))) => Hit::Card,
            None => Hit::Outside,
        }
    }

    /// What is drawn, in a window `size` big.
    pub fn items(&self, ui: &mut Ui, size: (f32, f32)) -> Vec<Item> {
        let (left, top, width, height) = Self::frame(size);
        let inner = width - 2.0 * INSET;
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        let title = LabelLook {
            size: 17.0,
            ..LabelLook::PLAIN.at_weight(600)
        };
        let small = LabelLook {
            size: 11.5,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        items.extend(ui.label("Export", title, (left + INSET, top + 34.0), inner));
        let name = display_name(&self.note);
        let name = name.strip_suffix(".md").unwrap_or(&name);
        items.extend(ui.label(name, small, (left + INSET, top + 54.0), inner));
        for (n, scope) in Scope::ALL.iter().enumerate() {
            let (origin, extent) = Self::row(size, n);
            if *scope == self.scope {
                items.push(ui::fill(origin, extent, ACTIVE));
                items.push(ui::fill(origin, (3.0, extent.1), CARET));
            }
            items.extend(ui.label(
                scope.label(),
                LabelLook::PLAIN,
                (
                    origin.0 + 14.0,
                    ui::baseline_in(origin.1, extent.1, LabelLook::PLAIN),
                ),
                extent.0 - 20.0,
            ));
        }
        #[allow(clippy::cast_precision_loss, reason = "three choices")]
        let format_top = top + HEAD + Scope::ALL.len() as f32 * ROW + 10.0;
        items.push(ui::fill((left + INSET, format_top), (inner, 1.0), FAINT));
        let line = ui::baseline_in(format_top, FORMAT, LabelLook::PLAIN);
        items.extend(ui.label("Format", small, (left + INSET, line), inner));
        items.extend(ui.label("PDF", LabelLook::PLAIN, (left + INSET + 64.0, line), inner));

        let (export, cancel) = Self::buttons(size);
        for (corner, label, is_primary) in [(cancel, "Cancel", false), (export, "Export", true)] {
            let (fill, look) = if is_primary {
                (CARET, LabelLook::PLAIN.at_weight(600).in_color(PAPER))
            } else {
                (HOVER, LabelLook::PLAIN)
            };
            items.push(ui::fill(corner, BUTTON, fill));
            let label_width = ui.width(label, look);
            items.extend(ui.label(
                label,
                look,
                (
                    corner.0 + 0.5 * (BUTTON.0 - label_width),
                    ui::baseline_in(corner.1, BUTTON.1, look),
                ),
                BUTTON.0,
            ));
        }

        items
    }
}

/// The file name of `path`, for a message.
fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_exports_alone_or_with_its_document_and_says_where() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("Book");
        // A project with no profile file of its own builds with the
        // defaults.
        std::fs::create_dir_all(project.join(".beresta/profiles")).expect("made");
        let note = project.join("1. One.md");
        std::fs::write(&note, "# One\n\nSome text.\n").expect("written");
        std::fs::write(project.join("2. Two.md"), "# Two\n\nMore text.\n").expect("written");

        assert_eq!(target(&note, Scope::Note), Ok(note.clone()));
        let whole = target(&note, Scope::Document).expect("a project");
        assert_eq!(whole.canonicalize().ok(), project.canonicalize().ok());

        let said = run(&whole, None, Standing::InDocument).expect("it builds");
        assert!(said.starts_with("Exported Book.pdf, "), "{said}");
        assert!(root.path().join("Book.pdf").is_file());
        let alone = run(&note, None, Standing::InDocument).expect("it builds");
        assert_eq!(alone, "Exported 1. One.pdf, 1 page");
        assert!(project.join("1. One.pdf").is_file());

        let loose = root.path().join("Loose.md");
        std::fs::write(&loose, "text\n").expect("written");
        let refused = target(&loose, Scope::Note).expect_err("no project");
        assert!(refused.contains("Loose.md"), "{refused}");
        assert!(run(&root.path().join("Missing.md"), None, Standing::InDocument).is_err());
        let refused =
            run(&note, Some("thesis"), Standing::InDocument).expect_err("no such profile");
        assert!(refused.contains("thesis"), "{refused}");
        std::fs::write(project.join(".beresta/profiles/thesis.toml"), "").expect("written");
        assert!(run(&note, Some("thesis"), Standing::InDocument).is_ok());
        assert!(
            run(&note, Some("beresta:article"), Standing::InDocument).is_ok(),
            "beresta's own"
        );
        assert_eq!(target(&note, Scope::NoteAlone), Ok(note.clone()));
        assert_eq!(Scope::NoteAlone.standing(), Standing::Alone);
        assert!(run(&note, None, Standing::Alone).is_ok(), "alone");
    }
}
