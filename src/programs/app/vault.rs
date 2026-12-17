//! The vault: the folder the app is opened on, and every file in it but the
//! hidden ones, in the order the file tree lists them.

use std::path::{Path, PathBuf};

use pinax::project::order::sort_in_tree_order;

/// A file or folder of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
    /// What a folder holds, in the tree's order; nothing for a file.
    pub children: Vec<Node>,
    /// Whether it is a folder.
    pub is_dir: bool,
}

impl Node {
    /// Whether it is a note.
    #[must_use]
    pub fn is_note(&self) -> bool {
        !self.is_dir
            && Path::new(&self.name)
                .extension()
                .is_some_and(|extension| extension == "md")
    }

    /// Whether it is a PDF.
    #[must_use]
    pub fn is_pdf(&self) -> bool {
        !self.is_dir
            && Path::new(&self.name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    }

    /// The name the tree shows: a note's without `.md`.
    #[must_use]
    pub fn shown_name(&self) -> &str {
        if self.is_note() {
            self.name.strip_suffix(".md").unwrap_or(&self.name)
        } else {
            &self.name
        }
    }
}

/// An opened vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vault {
    /// The folder.
    pub root: PathBuf,
    /// What it holds.
    pub nodes: Vec<Node>,
}

impl Vault {
    /// The vault at `root`, read now. Folders that cannot be read are shown
    /// empty.
    #[must_use]
    pub fn read(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            nodes: read_folder(root),
        }
    }

    /// The vault's name: its folder's.
    #[must_use]
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Every note, in the tree's order.
    #[must_use]
    pub fn notes(&self) -> Vec<&Node> {
        let mut notes = Vec::new();
        collect_notes(&self.nodes, &mut notes);

        notes
    }

    /// The node at `path`, if the vault holds it.
    #[must_use]
    pub fn find(&self, path: &Path) -> Option<&Node> {
        find_in(&self.nodes, path)
    }
}

fn find_in<'a>(nodes: &'a [Node], path: &Path) -> Option<&'a Node> {
    nodes.iter().find_map(|node| {
        if node.path == path {
            Some(node)
        } else if node.is_dir && path.starts_with(&node.path) {
            find_in(&node.children, path)
        } else {
            None
        }
    })
}

fn collect_notes<'a>(nodes: &'a [Node], into: &mut Vec<&'a Node>) {
    for node in nodes {
        if node.is_note() {
            into.push(node);
        }
        collect_notes(&node.children, into);
    }
}

/// Whether a name is hidden from the tree: a dot file or folder, such as
/// `.pinax` or `.git`.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn read_folder(folder: &Path) -> Vec<Node> {
    let entries = std::fs::read_dir(folder).into_iter().flatten();
    let mut nodes: Vec<Node> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            // A link to a folder is followed, as the tree shows what the
            // writer sees in Finder.
            let is_dir = path.is_dir();
            (!is_hidden(&name)).then(|| Node {
                children: if is_dir {
                    read_folder(&path)
                } else {
                    Vec::new()
                },
                name,
                path,
                is_dir,
            })
        })
        .collect();
    sort_in_tree_order(&mut nodes, |node| &node.name, |node| node.is_dir);

    nodes
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A vault in a temporary folder holding `files`, each a relative path
    /// written with its own name as its text; a path ending in `/` is an
    /// empty folder.
    pub fn vault_of(files: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("a temporary directory");
        for file in files {
            let path = root.path().join(file);
            if file.ends_with('/') {
                std::fs::create_dir_all(&path).expect("the folder is made");
            } else {
                std::fs::create_dir_all(path.parent().expect("a parent")).expect("it is made");
                std::fs::write(&path, file).expect("the file is written");
            }
        }

        root
    }

    fn names(nodes: &[Node]) -> Vec<&str> {
        nodes.iter().map(|node| node.name.as_str()).collect()
    }

    #[test]
    fn folders_come_first_then_symbols_then_document_order() {
        let root = vault_of(&[
            "10. Ten.md",
            "2. Two.md",
            "Loose.md",
            "a. Appendix.md",
            "+figures/x.png",
            "Chapter/1. One.md",
            "_scratch/",
        ]);
        let vault = Vault::read(root.path());
        assert_eq!(
            names(&vault.nodes),
            [
                "+figures",
                "_scratch",
                "Chapter",
                "2. Two.md",
                "10. Ten.md",
                "a. Appendix.md",
                "Loose.md"
            ]
        );
    }

    #[test]
    fn hidden_files_are_left_out_and_notes_are_found_in_folders() {
        let root = vault_of(&[
            ".pinax/profiles/book.toml",
            ".DS_Store",
            "Part/Note.md",
            "data.json",
        ]);
        let vault = Vault::read(root.path());
        assert_eq!(names(&vault.nodes), ["Part", "data.json"]);
        let notes: Vec<&str> = vault.notes().iter().map(|note| note.shown_name()).collect();
        assert_eq!(notes, ["Note"]);
        let note = root.path().join("Part/Note.md");
        assert_eq!(
            vault.find(&note).map(|node| node.name.as_str()),
            Some("Note.md")
        );
        assert!(vault.find(&root.path().join("Part/Other.md")).is_none());
    }
}
