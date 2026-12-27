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
    /// Its PDF, as a path from the folder of the bibliography's file: a
    /// name beside it, or, in a library's catalog, which writes it `file`,
    /// a path from the library's root.
    #[serde(alias = "file")]
    pub file_name: Option<String>,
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

impl Reference {
    /// The work as a list of references gives it: its authors, its year,
    /// its title, and where it was published.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut text = self.authors.clone();
        if let Some(year) = &self.year {
            text.push_str(" (");
            text.push_str(year);
            text.push(')');
        }
        let parts = [Some(self.title.as_str()), self.publication.as_deref()];
        for part in parts.into_iter().flatten().filter(|part| !part.is_empty()) {
            if !text.is_empty() {
                text.push_str(". ");
            }
            text.push_str(part.trim_end_matches('.'));
        }
        if !text.is_empty() {
            text.push('.');
        }

        text
    }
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

    /// The PDF of the work `handle`, beside the bibliography's file, the
    /// file found through any link to it; none when the entry names no PDF
    /// or the PDF is not there.
    #[must_use]
    pub fn paper(&self, handle: &str) -> Option<PathBuf> {
        let file_name = self.get(handle)?.file_name.as_ref()?;
        let library = std::fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        let paper = library.parent()?.join(file_name);

        paper.is_file().then_some(paper)
    }

    /// The address the work `handle` can be read at: its own, its DOI's,
    /// or its arXiv page's.
    #[must_use]
    pub fn address(&self, handle: &str) -> Option<String> {
        let reference = self.get(handle)?;
        let doi = reference
            .doi
            .as_ref()
            .map(|doi| format!("https://doi.org/{doi}"));
        let arxiv = reference
            .arxiv
            .as_ref()
            .map(|arxiv| format!("https://arxiv.org/abs/{arxiv}"));

        reference.url.clone().or(doi).or(arxiv)
    }

    /// The entry for `handle` as the file writes it, from its table's
    /// header to the next table; none when the file cannot be read or holds
    /// no such entry.
    #[must_use]
    pub fn entry_source(&self, handle: &str) -> Option<String> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let names = |line: &str| {
            line.trim()
                .strip_prefix("handle")
                .map(str::trim_start)
                .and_then(|rest| rest.strip_prefix('='))
                .is_some_and(|value| value.trim().trim_matches('"') == handle)
        };
        let mut tables: Vec<Vec<&str>> = Vec::new();
        for line in text.lines() {
            match tables.last_mut() {
                Some(table) if !line.trim_start().starts_with('[') => table.push(line),
                _ => tables.push(vec![line]),
            }
        }
        let entry = tables
            .into_iter()
            .find(|table| table.iter().any(|line| names(line)))
            .map(|table| table.join("\n").trim_end().to_owned());

        entry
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

    // Unix permissions and links; Windows has its own.
    #[cfg(unix)]
    #[test]
    fn a_work_is_found_as_its_pdf_beside_the_library_or_at_its_address() {
        let directory = tempfile::tempdir().unwrap();
        let shelf = directory.path().join("shelf");
        std::fs::create_dir(&shelf).unwrap();
        let path = shelf.join("library.toml");
        let text = r#"
            [[papers]]
            handle = "page-1993"
            file_name = "page.pdf"
            arxiv = "hep-th/9306083"
            doi = "10.1103/PhysRevLett.71.3743"

            [[papers]]
            handle = "kogut-susskind-1975"
            file_name = "missing.pdf"
            arxiv = "hep-lat/0001"
        "#;
        std::fs::write(&path, text).unwrap();
        std::fs::write(shelf.join("page.pdf"), "%PDF").unwrap();
        // The project reaches the library through a link, as the vault does.
        let link = directory.path().join("linked.toml");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        let bibliography = Bibliography::read(&link, &mut Vec::new()).unwrap();

        assert_eq!(
            bibliography.paper("page-1993"),
            Some(std::fs::canonicalize(shelf.join("page.pdf")).unwrap())
        );
        assert_eq!(bibliography.paper("kogut-susskind-1975"), None);
        assert_eq!(
            bibliography.address("page-1993").as_deref(),
            Some("https://doi.org/10.1103/PhysRevLett.71.3743")
        );
        assert_eq!(
            bibliography.address("kogut-susskind-1975").as_deref(),
            Some("https://arxiv.org/abs/hep-lat/0001")
        );
        assert_eq!(bibliography.address("nobody"), None);
    }
}
