//! A document of one note is titled twice: by `title` in its
//! `+document.toml`, and by the `#` heading its note opens with. The two
//! are kept the same, the one edited last giving the title to the other,
//! and a note that opens without the heading is given it.

use crate::files::DOCUMENT_FILE;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::issues::Issue;
use crate::project::{Project, ProjectError};
use crate::toml_edits::{self, Place, TomlError};

/// Which of the two was edited last, and gives the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The note's `#` heading.
    Note,
    /// The `title` in `+document.toml`.
    Document,
}

/// The title a note's text gives: its first line with words on it, when
/// that line is a `#` heading.
#[must_use]
pub fn heading_of(text: &str) -> Option<&str> {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .and_then(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|title| !title.is_empty())
}

/// The note `text` opening with `title` as its `#` heading: the heading
/// it opens with replaced, or one put above everything else.
#[must_use]
pub fn with_heading(text: &str, title: &str) -> String {
    let heading = format!("# {title}");
    let opening = text
        .lines()
        .position(|line| !line.trim().is_empty())
        .filter(|&n| {
            text.lines()
                .nth(n)
                .is_some_and(|line| line.starts_with("# "))
        });
    let with = match opening {
        Some(n) => {
            let lines: Vec<&str> = text
                .lines()
                .enumerate()
                .map(|(m, line)| if m == n { heading.as_str() } else { line })
                .collect();
            let ending = if text.ends_with('\n') { "\n" } else { "" };
            format!("{}{ending}", lines.join("\n"))
        }
        None if text.trim().is_empty() => format!("{heading}\n"),
        None => format!("{heading}\n\n{text}"),
    };

    with
}

/// The `+document.toml` text `text` with `title` as its document's title: set where the
/// title stands, or put first in the `[document]` table, made first when there is none,
/// everything else kept as written. A `document` written inline is left as it is.
///
/// # Errors
///
/// The text is not TOML.
pub fn with_title(text: &str, title: &str) -> Result<String, TomlError> {
    let mut document = toml_edits::document(text)?;
    if let Some(table) = toml_edits::table(&mut document, "document") {
        toml_edits::set(table, "title", title, &[], Place::First);
    }

    Ok(document.to_string())
}

/// The document `start` belongs to, when it is a document of one note
/// with a `+document.toml`: the note's path and that file's.
fn titled_twice(start: &Path) -> Result<Option<(Project, PathBuf, PathBuf)>, ProjectError> {
    let project = Project::open(start, None)?;
    let document_file = project.folder().join(DOCUMENT_FILE);
    let note = match project.notes.as_slice() {
        [place] if document_file.is_file() => Some(project.root.join(&place.relative)),
        _ => None,
    };

    Ok(note.map(|note| (project, note, document_file)))
}

/// Makes the two titles of the document `start` belongs to the same, when
/// it is a document of one note: the side `latest` names gives its title
/// to the other, or, with none named, the file edited last does; a note
/// with no heading is given the document's title, and a document with no
/// title the note's. Gives the file rewritten, if one was.
///
/// # Errors
///
/// When the document cannot be read, or the file rewritten.
pub fn settle(start: &Path, latest: Option<Side>) -> Result<Option<PathBuf>, ProjectError> {
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|source| ProjectError::Read {
            path: path.to_path_buf(),
            source,
        })
    };
    let write = |path: &Path, text: &str| {
        crate::files::write_atomically(path, text.as_bytes()).map_err(ProjectError::from)
    };
    let mut rewritten = None;
    if let Some((project, note, document_file)) = titled_twice(start)? {
        let text = read(&note)?;
        let heading = heading_of(&text).map(str::to_owned);
        let title = project.document.title.clone();
        let latest = latest.unwrap_or_else(|| {
            let changed = |path: &Path| {
                fs::metadata(path)
                    .and_then(|data| data.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH)
            };
            if changed(&note) > changed(&document_file) {
                Side::Note
            } else {
                Side::Document
            }
        });
        match (heading, title) {
            (Some(heading), title)
                if title.as_deref() != Some(heading.as_str())
                    && (latest == Side::Note || title.is_none()) =>
            {
                let text = read(&document_file)?;
                let titled =
                    with_title(&text, &heading).map_err(|source| ProjectError::Unchangeable {
                        origin: document_file.display().to_string(),
                        source: Box::new(source),
                    })?;
                write(&document_file, &titled)?;
                rewritten = Some(document_file);
            }
            (heading, Some(title)) if heading.as_deref() != Some(title.as_str()) => {
                write(&note, &with_heading(&text, &title))?;
                rewritten = Some(note);
            }
            _ => {}
        }
    }

    Ok(rewritten)
}

/// A problem when the two titles of `project`'s document differ, or its
/// one note has no heading.
#[must_use]
pub fn issue(project: &Project) -> Option<Issue> {
    let note = match project.notes.as_slice() {
        [place] if project.folder().join(DOCUMENT_FILE).is_file() => {
            Some(project.root.join(&place.relative))
        }
        _ => None,
    };
    let text = note.as_ref().and_then(|note| fs::read_to_string(note).ok());
    let heading = text.as_deref().and_then(heading_of);
    let title = project.document.title.as_deref();
    let message = match (&note, heading, title) {
        (Some(_), Some(heading), Some(title)) if heading != title => Some(
            "the note's heading and the title in +document.toml differ; beresta format gives \
             each the one edited last",
        ),
        (Some(_), None, Some(_)) => Some(
            "the note does not open with the document's title as its heading; beresta format \
             puts it there",
        ),
        (Some(_), Some(_), None) => {
            Some("+document.toml has no title; beresta format gives it the note's heading")
        }
        _ => None,
    };

    message.and_then(|message| note.map(|note| Issue::new(note.display().to_string(), message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_is_read_from_the_first_line_with_words_on_it() {
        assert_eq!(
            heading_of("\n# Links That Emerge\n\nText.\n"),
            Some("Links That Emerge")
        );
        assert_eq!(heading_of("Text.\n\n# Later\n"), None);
        assert_eq!(heading_of("## A Section\n"), None);
    }

    #[test]
    fn a_heading_is_replaced_or_put_first() {
        assert_eq!(with_heading("# Old\n\nText.\n", "New"), "# New\n\nText.\n");
        assert_eq!(with_heading("Text.\n", "New"), "# New\n\nText.\n");
        assert_eq!(with_heading("## Part\n", "New"), "# New\n\n## Part\n");
    }

    #[test]
    fn a_title_is_replaced_or_put_first_in_the_document_table() {
        let text = "[document]\nprofile = \"article\"\ntitle = \"Old\"\nsubtitle = \"S\"\n";
        assert_eq!(
            with_title(text, "New \"One\"").expect("TOML"),
            "[document]\nprofile = \"article\"\ntitle = 'New \"One\"'\nsubtitle = \"S\"\n"
        );
        assert_eq!(
            with_title("[document]\nprofile = \"article\"\n", "New").expect("TOML"),
            "[document]\ntitle = \"New\"\nprofile = \"article\"\n"
        );
        // The title keeps how it is written, and a header with a comment beside it is the
        // same table, not a reason to make another.
        let commented = "[document]  # the paper\ntitle=\"Old\"\n";
        let titled = with_title(commented, "New").expect("TOML");
        assert_eq!(titled, "[document]  # the paper\ntitle=\"New\"\n");
        let untitled = "[document]  # the paper\nprofile = \"article\"\n";
        let titled = with_title(untitled, "New").expect("TOML");
        assert_eq!(
            titled,
            "[document]  # the paper\ntitle = \"New\"\nprofile = \"article\"\n"
        );
        assert!(toml::from_str::<toml::Table>(&titled).is_ok(), "{titled}");
    }

    /// A project holding a paper of one note, `Paper/Paper.md`, with
    /// `+document.toml` titled `title` and the note `note`.
    fn paper(title: &str, note: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().expect("a temporary directory");
        fs::create_dir_all(root.path().join(".beresta")).expect("the anchor");
        let folder = root.path().join("Paper");
        fs::create_dir_all(&folder).expect("the paper");
        let document = folder.join(DOCUMENT_FILE);
        fs::write(
            &document,
            format!("[document]\nprofile = \"article\"\ntitle = \"{title}\"\n"),
        )
        .expect("written");
        let paper = folder.join("Paper.md");
        fs::write(&paper, note).expect("written");

        (root, document, paper)
    }

    #[test]
    fn the_side_edited_last_gives_the_title_to_the_other() {
        let (_root, document, note) = paper("Old", "# New\n\nText.\n");
        assert_eq!(
            settle(&note, Some(Side::Note)).expect("settled"),
            Some(document.clone())
        );
        assert!(
            fs::read_to_string(&document)
                .expect("read")
                .contains("title = \"New\"")
        );
        assert_eq!(settle(&note, Some(Side::Note)).expect("settled"), None);

        fs::write(&document, "[document]\ntitle = \"Newer\"\n").expect("written");
        assert_eq!(
            settle(&document, Some(Side::Document)).expect("settled"),
            Some(note.clone())
        );
        assert_eq!(
            fs::read_to_string(&note).expect("read"),
            "# Newer\n\nText.\n"
        );
    }

    #[test]
    fn a_note_without_its_heading_is_given_the_title_whichever_was_edited_last() {
        let (_root, _document, note) = paper("Links That Emerge", "Text.\n");
        assert_eq!(
            settle(&note, Some(Side::Note)).expect("settled"),
            Some(note.clone())
        );
        assert_eq!(
            fs::read_to_string(&note).expect("read"),
            "# Links That Emerge\n\nText.\n"
        );
    }

    #[test]
    fn a_document_of_several_notes_is_left_as_it_is() {
        let (_root, document, note) = paper("Old", "# New\n");
        let other = note.with_file_name("Other.md");
        fs::write(&other, "# Other\n").expect("written");
        assert_eq!(settle(&note, Some(Side::Note)).expect("settled"), None);
        assert!(
            fs::read_to_string(&document)
                .expect("read")
                .contains("title = \"Old\"")
        );
    }
}
