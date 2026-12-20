//! The vault: the folder the app is opened on, and every file in it but the
//! hidden ones, in the order the file tree lists them.
//!
//! Any folder may be opened, a beresta project or not, however much it holds.
//! The tree is read breadth first up to a bound, so a folder of a hundred
//! thousand files opens as quickly as a book; a folder past the bound is
//! read when the writer opens it in the tree. A beresta project is read
//! whole, as the writer made it; a link to a folder is followed only when
//! the writer opens it, so a link back up the tree is never walked.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use beresta::project::order::sort_in_tree_order;
use beresta::project::paths::PROJECT_DIRECTORY;

/// How many files and folders a vault reads before it waits for the writer
/// to open a folder: more than any writer's vault holds, and few enough to
/// read in a moment.
pub const BOUND: usize = 10_000;

/// A file or folder of the vault.
#[allow(
    clippy::struct_excessive_bools,
    reason = "what a folder is and whether it was read are each so or not apart from the others"
)]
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
    /// Whether what a folder holds has been read; a folder not yet read
    /// shows as closed, and is read when opened.
    pub is_read: bool,
    /// Whether it is a link to a folder elsewhere.
    pub is_link: bool,
    /// Whether it is a folder found, as the tree was read, to be a beresta
    /// project.
    pub is_project: bool,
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
    /// The vault at `root`, read now, breadth first up to [`BOUND`] files
    /// and folders, a beresta project whole. Folders that cannot be read are
    /// shown empty.
    #[must_use]
    pub fn read(root: &Path) -> Self {
        Self::read_with(root, &HashSet::new())
    }

    /// The vault at `root`, read as [`Vault::read`] does, and the folders
    /// in `opened` as well, as the tree shows them open.
    #[must_use]
    pub fn read_with(root: &Path, opened: &HashSet<PathBuf>) -> Self {
        Self::read_within(root, opened, BOUND)
    }

    /// The vault at `root` read as [`Vault::read_with`] does, up to `bound`
    /// files and folders.
    fn read_within(root: &Path, opened: &HashSet<PathBuf>, bound: usize) -> Self {
        let is_project = beresta::project::find_root(root).is_ok();
        let mut nodes = list(root);
        let mut budget = bound.saturating_sub(nodes.len());
        if is_project {
            read_whole(&mut nodes);
        } else {
            read_breadth_first(&mut nodes, &mut budget);
        }
        let mut vault = Self {
            root: root.to_owned(),
            nodes,
        };
        vault.read_opened(opened);

        vault
    }

    /// Reads every folder in `opened` not yet read, and the folders down to
    /// it; true when any was.
    pub fn read_opened(&mut self, opened: &HashSet<PathBuf>) -> bool {
        let mut was_read = false;
        // Each pass reads the folders one level deeper, down to the deepest
        // folder opened.
        let mut is_reading = true;
        while is_reading {
            let mut unread = Vec::new();
            closed(&mut self.nodes, &mut unread);
            let mut opening: Vec<&mut Node> = unread
                .into_iter()
                .filter(|node| opened.contains(&node.path))
                .collect();
            is_reading = !opening.is_empty();
            for node in &mut opening {
                read_one(node);
            }
            was_read |= is_reading;
        }

        was_read
    }

    /// The beresta projects the vault holds, as far as its tree was read: the
    /// one holding it, when it is inside a project.
    #[must_use]
    pub fn projects(&self) -> Vec<PathBuf> {
        fn gather(nodes: &[Node], into: &mut Vec<PathBuf>) {
            for node in nodes {
                if node.is_project {
                    into.push(node.path.clone());
                } else {
                    gather(&node.children, into);
                }
            }
        }
        let mut found = Vec::new();
        match beresta::project::find_root(&self.root) {
            Ok(root) => found.push(root),
            Err(_) => gather(&self.nodes, &mut found),
        }

        found
    }

    /// Whether the folder `folder` is the vault's or one of its folders
    /// read, so that a change in it changes the tree.
    #[must_use]
    pub fn shows_within(&self, folder: &Path) -> bool {
        folder == self.root || self.find(folder).is_some_and(|node| node.is_read)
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
/// `.beresta` or `.git`.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// What `folder` holds, one level, its folders not yet read.
fn list(folder: &Path) -> Vec<Node> {
    let entries = std::fs::read_dir(folder).into_iter().flatten();
    let mut nodes: Vec<Node> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            // A link to a folder shows as a folder, as the writer sees it
            // in Finder.
            // The listing says what each entry is; only a link is looked
            // through, to say whether it leads to a folder.
            let kind = entry.file_type().ok();
            let is_link = kind.is_some_and(|kind| kind.is_symlink());
            let is_dir = kind.is_some_and(|kind| kind.is_dir()) || (is_link && path.is_dir());
            (!is_hidden(&name)).then(|| Node {
                children: Vec::new(),
                name,
                path,
                is_dir,
                is_read: !is_dir,
                is_link: is_link && is_dir,
                is_project: false,
            })
        })
        .collect();
    sort_in_tree_order(&mut nodes, |node| &node.name, |node| node.is_dir);

    nodes
}

/// Reads what the folder `node` holds, one level.
fn read_one(node: &mut Node) {
    node.children = list(&node.path);
    node.is_read = true;
}

/// The folders under `nodes` not yet read, gathered into `into`.
fn closed<'a>(nodes: &'a mut [Node], into: &mut Vec<&'a mut Node>) {
    for node in nodes {
        if node.is_dir && !node.is_read {
            into.push(node);
        } else {
            closed(&mut node.children, into);
        }
    }
}

/// Reads every folder under `nodes`, but for links.
fn read_whole(nodes: &mut [Node]) {
    for node in nodes.iter_mut().filter(|node| node.is_dir && !node.is_link) {
        read_one(node);
        read_whole(&mut node.children);
    }
}

/// Reads the folders under `nodes` a level at a time while `budget` lasts,
/// a beresta project whole whatever the budget, and never a link.
fn read_breadth_first(nodes: &mut [Node], budget: &mut usize) {
    let mut is_reading = true;
    while is_reading && *budget > 0 {
        let mut unread = Vec::new();
        closed(nodes, &mut unread);
        let mut level: Vec<&mut Node> = unread.into_iter().filter(|node| !node.is_link).collect();
        is_reading = !level.is_empty();
        for node in &mut level {
            let is_project = node.path.join(PROJECT_DIRECTORY).is_dir();
            node.is_project = is_project;
            if is_project {
                read_one(node);
                read_whole(&mut node.children);
            } else if *budget > 0 {
                read_one(node);
                *budget = budget.saturating_sub(node.children.len());
            }
        }
    }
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
            ".beresta/profiles/book.toml",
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

    #[test]
    fn a_large_folder_is_read_breadth_first_up_to_the_bound() {
        let root = vault_of(&[
            "A/B/C/deep.md",
            "A/a.md",
            "Book/.beresta/project.toml",
            "Book/Part/Chapter/note.md",
            "Z/z.md",
        ]);
        let shallow = Vault::read_within(root.path(), &HashSet::new(), 5);
        let folder = |vault: &Vault, path: &str| {
            vault.find(&root.path().join(path)).map(|node| node.is_read)
        };
        // The top's three folders, then the first level of the first, and
        // no further.
        assert_eq!(folder(&shallow, "A"), Some(true));
        assert_eq!(folder(&shallow, "Z"), Some(false), "the bound is spent");
        assert_eq!(folder(&shallow, "A/B"), Some(false));
        assert_eq!(folder(&shallow, "A/B/C"), None, "not yet read");
        // A project is read whole, whatever the bound.
        assert_eq!(folder(&shallow, "Book/Part/Chapter"), Some(true));
        assert!(
            shallow
                .find(&root.path().join("Book/Part/Chapter/note.md"))
                .is_some()
        );
        assert_eq!(shallow.projects(), [root.path().join("Book")]);
        let book = Vault::read(&root.path().join("Book/Part"));
        assert_eq!(book.projects(), [root.path().join("Book")]);
        assert!(!shallow.shows_within(&root.path().join("A/B")));
        assert!(shallow.shows_within(&root.path().join("A")));
        assert!(shallow.shows_within(root.path()));

        // A folder the tree opens is read, and the folders down to it.
        let mut opened = shallow.clone();
        let wanted: HashSet<PathBuf> = ["A/B", "A/B/C"]
            .iter()
            .map(|path| root.path().join(path))
            .collect();
        assert!(opened.read_opened(&wanted));
        assert!(opened.find(&root.path().join("A/B/C/deep.md")).is_some());
        assert!(!opened.read_opened(&wanted), "once");
        let again = Vault::read_within(root.path(), &wanted, 5);
        assert!(again.find(&root.path().join("A/B/C/deep.md")).is_some());

        let whole = Vault::read(root.path());
        assert!(whole.find(&root.path().join("A/B/C/deep.md")).is_some());
    }

    #[test]
    fn a_link_to_a_folder_is_followed_only_when_opened() {
        let root = vault_of(&["Notes/one.md"]);
        let link = root.path().join("Notes/Loop");
        std::os::unix::fs::symlink(root.path(), &link).expect("linked");
        let vault = Vault::read(root.path());
        let node = vault.find(&link).expect("the link is shown");
        assert!(node.is_dir && node.is_link && !node.is_read);

        let mut opened = vault.clone();
        opened.read_opened(&HashSet::from([link.clone()]));
        assert!(
            opened.find(&link.join("Notes")).is_some(),
            "it is read once opened"
        );
        assert!(
            opened.find(&link.join("Notes/Loop/Notes")).is_none(),
            "and the link within it is not"
        );
    }
}
