//! `+document.toml`: what the document is, as opposed to how it is set.

use std::path::Path;

use serde::{Deserialize, Deserializer};
use toml::Table;

use crate::issues::Issue;
use crate::project::error::ProjectError;
use crate::project::paths::DOCUMENT_FILE;

/// The document's information, from the `[document]` table of `+document.toml`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct DocumentInfo {
    /// The title.
    pub title: Option<String>,
    /// The subtitle.
    pub subtitle: Option<String>,
    /// The authors, in order; one author may be written as a string.
    #[serde(default, deserialize_with = "one_or_many")]
    pub authors: Vec<String>,
    /// The date as it is printed, or `"auto"` for the date of the build.
    pub date: Option<String>,
    /// Keywords.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// The name of the profile the document builds with by default.
    #[serde(rename = "type")]
    pub profile: Option<String>,
    /// Keys pinax does not read, reported as issues.
    #[serde(flatten)]
    unknown: Table,
}

/// The file as a whole: the `[document]` table and anything else.
#[derive(Deserialize)]
struct DocumentFile {
    document: Option<DocumentInfo>,
    #[serde(flatten)]
    unknown: Table,
}

impl DocumentInfo {
    /// Reads `+document.toml` in `root`; a project without one has an empty
    /// document. Keys pinax does not read are added to `issues`.
    ///
    /// # Errors
    ///
    /// When the file exists and cannot be read or is not of the expected shape.
    pub fn read(root: &Path, issues: &mut Vec<Issue>) -> Result<Self, ProjectError> {
        let path = root.join(DOCUMENT_FILE);
        let document = if path.is_file() {
            let text = std::fs::read_to_string(&path).map_err(|source| ProjectError::Read {
                path: path.clone(),
                source,
            })?;
            let file: DocumentFile =
                toml::from_str(&text).map_err(|source| ProjectError::Toml {
                    origin: DOCUMENT_FILE.to_owned(),
                    source: Box::new(source),
                })?;
            let document = file.document.unwrap_or_default();
            let unknown_tables = file.unknown.keys().map(|key| format!("[{key}]"));
            let unknown_keys = document.unknown.keys().map(|key| format!("document.{key}"));

            for key in unknown_tables.chain(unknown_keys) {
                issues.push(Issue::new(
                    DOCUMENT_FILE,
                    format!("{key} is not read by pinax"),
                ));
            }

            document
        } else {
            Self::default()
        };

        Ok(document)
    }
}

fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }

    let values = match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(value) => vec![value],
        OneOrMany::Many(values) => values,
    };

    Ok(values)
}
