//! The bibliography a profile cites from: a file in the reading library's
//! format, a `[[papers]]` array whose entries each carry a handle.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};

use crate::issues::Issue;
use crate::project::error::ProjectError;

/// A work a citation can name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Reference {
    /// The handle a citation names it by: `[@page-1993]`.
    pub handle: String,
    /// The authors, as they are printed.
    #[serde(default)]
    pub authors: String,
    /// The year, written as a number or as text.
    #[serde(default, deserialize_with = "year")]
    pub year: Option<String>,
    /// The title.
    #[serde(default)]
    pub title: String,
    /// Where the work appeared: a journal and its volume and pages, or a publisher.
    pub publication: Option<String>,
    /// Its arXiv identifier.
    pub arxiv: Option<String>,
    /// Its DOI.
    pub doi: Option<String>,
    /// Its address.
    pub url: Option<String>,
}

/// The works a project cites from, by handle.
#[derive(Clone, Debug)]
pub struct Bibliography {
    /// The file, as the profile names it from the project root.
    pub path: PathBuf,
    /// Its works, by handle.
    pub references: BTreeMap<String, Reference>,
}

#[derive(Deserialize)]
struct LibraryFile {
    #[serde(default)]
    papers: Vec<Reference>,
}

impl Bibliography {
    /// Reads the bibliography at `path`, which may lie outside the project.
    /// A handle that appears twice is reported in `issues`, and the first
    /// entry keeps it.
    ///
    /// # Errors
    ///
    /// When the file cannot be read or is not in the library's format.
    pub fn read(path: &Path, issues: &mut Vec<Issue>) -> Result<Self, ProjectError> {
        let origin = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|source| ProjectError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let file: LibraryFile = toml::from_str(&text).map_err(|source| ProjectError::Toml {
            origin: origin.clone(),
            source: Box::new(source),
        })?;
        let mut references = BTreeMap::new();

        for reference in file.papers {
            if references.contains_key(&reference.handle) {
                issues.push(Issue::new(
                    &origin,
                    format!("{} appears more than once", reference.handle),
                ));
            } else {
                references.insert(reference.handle.clone(), reference);
            }
        }

        Ok(Self {
            path: path.to_path_buf(),
            references,
        })
    }

    /// The work called `handle`.
    #[must_use]
    pub fn get(&self, handle: &str) -> Option<&Reference> {
        self.references.get(handle)
    }
}

fn year<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Year {
        Number(i64),
        Text(String),
    }

    let year = Option::<Year>::deserialize(deserializer)?.map(|year| match year {
        Year::Number(number) => number.to_string(),
        Year::Text(text) => text,
    });

    Ok(year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_read_by_handle_and_a_repeated_handle_is_reported() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.toml");
        let text = r#"
            [vocabulary]
            area = { holography = "black holes and boundaries" }

            [[papers]]
            handle = "page-1993"
            year = 1993
            title = "Information in Black Hole Radiation"
            authors = "Don N. Page"
            tags = ["page-curve"]

            [[papers]]
            handle = "page-1993"
            title = "A second entry under the same handle"
        "#;
        std::fs::write(&path, text).unwrap();
        let mut issues = Vec::new();
        let bibliography = Bibliography::read(&path, &mut issues).unwrap();
        let reference = bibliography.get("page-1993").unwrap();

        assert_eq!(reference.year.as_deref(), Some("1993"));
        assert_eq!(reference.title, "Information in Black Hole Radiation");
        assert_eq!(issues.len(), 1);
    }
}
