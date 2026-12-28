//! `+document.toml`: what this document is, as opposed to how documents of
//! its kind are set. It names the document's title and authors, the profile
//! it is set through, the file of its references, and, in `[style]`, any way
//! this one document departs from its profile.

use crate::files::DOCUMENT_FILE;
use std::path::Path;

use serde::{Deserialize, Deserializer};
use toml::Table;

use crate::issues::Issue;
use crate::project::error::ProjectError;

/// The document's information, from the `[document]` table of `+document.toml`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct DocumentInfo {
    /// The title.
    pub title: Option<String>,
    /// The subtitle.
    pub subtitle: Option<String>,
    /// The authors, in order. An author is a name, or a table of a name
    /// and an affiliation; one author may stand alone.
    #[serde(default, deserialize_with = "one_or_many")]
    pub authors: Vec<Author>,
    /// The date as it is printed, or `"auto"` for the date of the build.
    pub date: Option<String>,
    /// Keywords.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// The name of the profile the document is set through by default.
    pub profile: Option<String>,
    /// The file of the document's references, from the document's folder;
    /// when none is named, the nearest `+references.toml`.
    pub references: Option<String>,
    /// Whether the document is a notebook: notes that are each a document of
    /// their own, in no order and needing no numbers, each built, shown in the
    /// pages, and numbered alone.
    #[serde(default)]
    pub notebook: bool,
    /// The document's own departures from its profile, the `[style]` table,
    /// laid over the profile last.
    #[serde(skip)]
    pub style: Option<Table>,
    /// Its cover, the `[cover]` table, when it has one.
    #[serde(skip)]
    pub cover: Option<Cover>,
    /// Keys beresta does not read, reported as issues.
    #[serde(flatten)]
    unknown: Table,
}

/// An author as the byline prints them: a name, and where they work, if
/// anywhere.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Author {
    /// The name, as it is printed.
    pub name: String,
    /// The affiliation, as it is printed.
    #[serde(default)]
    pub affiliation: Option<String>,
}

impl Author {
    /// An author of `name` alone.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            affiliation: None,
        }
    }
}

/// A cover, a page before the title page, in layers: art supplied whole,
/// set alone; or a design of the title, the subtitle, and the authors, over
/// an image if one is named.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Cover {
    /// The design the title is set in: `classic`, `band`, or `low`.
    pub design: Option<String>,
    /// An image under the title, found as a figure's is.
    pub image: Option<String>,
    /// A whole cover, an image found as a figure's is, set alone on the
    /// page.
    pub art: Option<String>,
    /// The color of the title's text, over an image that wants it.
    pub color: Option<String>,
    /// Keys beresta does not read, reported as issues.
    #[serde(flatten)]
    unknown: Table,
}

/// Keys renamed, with what they are now, so a file that still uses one is
/// told so.
const RENAMED: [(&str, &str); 1] = [("document.type", "document.profile")];

/// The file as a whole: the `[document]` table, the `[style]` table, and
/// anything else.
#[derive(Deserialize)]
struct DocumentFile {
    document: Option<DocumentInfo>,
    style: Option<Table>,
    cover: Option<Cover>,
    #[serde(flatten)]
    unknown: Table,
}

impl DocumentInfo {
    /// Reads `+document.toml` in `root`; a project without one has an empty
    /// document. Keys beresta does not read are added to `issues`.
    ///
    /// # Errors
    ///
    /// When the file exists and cannot be read or is not of the expected shape.
    pub fn read(root: &Path, issues: &mut Vec<Issue>) -> Result<Self, ProjectError> {
        let path = root.join(DOCUMENT_FILE);
        let document = if path.is_file() {
            let text = crate::files::read_text(&path).map_err(ProjectError::from)?;
            let file: DocumentFile =
                toml::from_str(&text).map_err(|source| ProjectError::Toml {
                    origin: DOCUMENT_FILE.to_owned(),
                    source: Box::new(source),
                })?;
            let mut document = file.document.unwrap_or_default();
            document.style = file.style;
            let unknown_tables = file.unknown.keys().map(|key| format!("[{key}]"));
            let unknown_keys = document.unknown.keys().map(|key| format!("document.{key}"));
            let unknown_cover = file
                .cover
                .iter()
                .flat_map(|cover| cover.unknown.keys().map(|key| format!("cover.{key}")));
            let unknown: Vec<String> = unknown_tables
                .chain(unknown_keys)
                .chain(unknown_cover)
                .collect();
            document.cover = file.cover;

            for key in unknown {
                let renamed = RENAMED
                    .iter()
                    .find(|(old, _)| *old == key)
                    .map(|(_, new)| format!("{key} is now {new}"));
                issues.push(Issue::new(
                    DOCUMENT_FILE,
                    renamed.unwrap_or_else(|| format!("{key} is not read by beresta")),
                ));
            }

            document
        } else {
            Self::default()
        };

        Ok(document)
    }
}

fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Author>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Name(String),
        Author(Author),
    }

    // A list is tried first: an author's table may also be read from an
    // array of its fields, which would take two names for a name and an
    // affiliation.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ManyOrOne {
        Many(Vec<Written>),
        One(Written),
    }

    let written = match ManyOrOne::deserialize(deserializer)? {
        ManyOrOne::Many(values) => values,
        ManyOrOne::One(value) => vec![value],
    };
    let authors = written
        .into_iter()
        .map(|author| match author {
            Written::Name(name) => Author::named(&name),
            Written::Author(author) => author,
        })
        .collect();

    Ok(authors)
}
