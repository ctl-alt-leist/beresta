//! Spelling in the workspace: the dictionary, read when first wanted; the
//! vocabularies beside it, each read from its file and read again when the
//! file changes; and the words of the open note none of them knows, found
//! again when the note or a vocabulary changes.
//!
//! Three vocabularies count: the writer's lexicon for every project, kept in
//! the configuration folder; the open note's project's lexicon, kept in its
//! `.pinax/` and shared with it; and the names of the authors its references
//! list. The last is never copied anywhere: the references file is the
//! source, so a name added to it or taken out counts at once.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pinax::editor::Editor;
use pinax::editor::spelling::Speller;
use pinax::editor::vocabulary::{self, Vocabulary};
use pinax::project::bibliography::Bibliography;

/// Where a word learned is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the open note's project, shared with it.
    Project,
    /// In the writer's own words, for every project.
    Everywhere,
}

/// The files a note is spelled against, beyond the dictionary and the
/// writer's own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// The project's lexicon, when the note is in a project.
    pub project_lexicon: Option<PathBuf>,
    /// The references file the project's profile names, if any.
    pub references: Option<PathBuf>,
}

/// What a vocabulary is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A lexicon.
    Words,
    /// A references file, of whose authors' names it is made.
    Names,
}

/// A vocabulary as read, with the size and time of the file it was read
/// from, so a change to the file is noticed.
struct Kept {
    stamp: Option<(SystemTime, u64)>,
    vocabulary: Vocabulary,
}

/// The workspace's spelling.
#[derive(Default)]
pub struct Spelling {
    /// Whether misspelled words are marked.
    pub is_on: bool,
    /// The dictionary, once read; `None` until spelling is first wanted.
    speller: Option<Speller>,
    /// The writer's lexicon, for every project, if words are kept.
    global: Option<PathBuf>,
    /// The vocabularies read, by the file each comes from.
    kept: HashMap<PathBuf, Kept>,
    /// Counts the vocabularies read, so a note checked against an older
    /// reading is checked again.
    readings: u64,
    /// The words left unmarked while the app is open.
    ignored: BTreeSet<String>,
    /// The text last checked, the sources and reading it was checked
    /// against, and the misspelled words found in it.
    checked: Option<(String, Sources, u64, Vec<Range<usize>>)>,
}

impl Spelling {
    /// Spelling marked, with the writer's own words kept in `global`.
    #[must_use]
    pub fn new(global: Option<PathBuf>) -> Self {
        Self {
            is_on: true,
            global,
            ..Self::default()
        }
    }

    /// The files of the vocabularies `sources` brings, with how each is
    /// read: the writer's own words first.
    fn files(&self, sources: &Sources) -> Vec<(PathBuf, Kind)> {
        let words = self.global.iter().chain(&sources.project_lexicon);

        words
            .map(|path| (path.clone(), Kind::Words))
            .chain(
                sources
                    .references
                    .iter()
                    .map(|path| (path.clone(), Kind::Names)),
            )
            .collect()
    }

    /// Reads again each vocabulary of `sources` whose file has changed
    /// since it was read, or that was never read.
    fn refresh(&mut self, sources: &Sources) {
        for (path, kind) in self.files(sources) {
            let stamp = std::fs::metadata(&path)
                .ok()
                .and_then(|data| data.modified().ok().map(|time| (time, data.len())));
            let is_fresh = self.kept.get(&path).is_some_and(|kept| kept.stamp == stamp);
            if !is_fresh {
                let vocabulary = match kind {
                    Kind::Words => Vocabulary::read(&path),
                    // A references file that cannot be read names no one
                    // until it can.
                    Kind::Names => Bibliography::read(&path, &mut Vec::new()).map_or_else(
                        |_| Vocabulary::default(),
                        |bibliography| Vocabulary::of_names(&bibliography),
                    ),
                };
                self.kept.insert(path, Kept { stamp, vocabulary });
                self.readings += 1;
            }
        }
    }

    /// The vocabularies of `sources`, as last read.
    fn vocabularies(&self, sources: &Sources) -> Vec<&Vocabulary> {
        self.files(sources)
            .iter()
            .filter_map(|(path, _)| self.kept.get(path))
            .map(|kept| &kept.vocabulary)
            .collect()
    }

    /// The words of `editor`'s note that neither the dictionary nor the
    /// vocabularies of `sources` know, none while spelling is off.
    pub fn misspelled(&mut self, editor: &Editor, sources: &Sources) -> Vec<Range<usize>> {
        let text = editor.text();
        if self.is_on {
            self.refresh(sources);
            let readings = self.readings;
            let is_fresh = self.checked.as_ref().is_some_and(|(checked, by, read, _)| {
                checked == text && by == sources && *read == readings
            });
            if !is_fresh {
                if self.speller.is_none() {
                    self.speller = Speller::english();
                }
                let vocabularies = self.vocabularies(sources);
                let found = self.speller.as_ref().map_or_else(Vec::new, |speller| {
                    speller.misspelled(text, editor.tree(), &vocabularies)
                });
                self.checked = Some((text.to_owned(), sources.clone(), readings, found));
            }
        }
        let ignored = &self.ignored;

        self.checked
            .as_ref()
            .filter(|_| self.is_on)
            .map_or_else(Vec::new, |(_, _, _, found)| {
                found
                    .iter()
                    .filter(|word| !ignored.contains(&text[(*word).clone()]))
                    .cloned()
                    .collect()
            })
    }

    /// The words `word` may have been meant to be, the names and words of
    /// `sources` first.
    pub fn suggestions(&mut self, word: &str, sources: &Sources) -> Vec<String> {
        self.refresh(sources);
        if self.speller.is_none() {
            self.speller = Speller::english();
        }
        let vocabularies = self.vocabularies(sources);

        self.speller
            .as_ref()
            .map_or_else(Vec::new, |speller| speller.suggestions(word, &vocabularies))
    }

    /// The places a word can be learned in for a note among `sources`:
    /// its project, when it has one, and every project, when words are
    /// kept.
    #[must_use]
    pub fn places(&self, sources: &Sources) -> Vec<Place> {
        let project = sources.project_lexicon.as_ref().map(|_| Place::Project);
        let everywhere = self.global.as_ref().map(|_| Place::Everywhere);

        project.into_iter().chain(everywhere).collect()
    }

    /// Takes `word` as spelled rightly from now on, in the note's project
    /// or in every project, as `place` says. A word that cannot be kept is
    /// still left unmarked while the app is open.
    pub fn learn(&mut self, word: &str, place: Place, sources: &Sources) {
        let path = match place {
            Place::Project => sources.project_lexicon.as_ref(),
            Place::Everywhere => self.global.as_ref(),
        };
        let is_kept = path.is_some_and(|path| vocabulary::add_word(path, word).is_ok());
        if is_kept {
            // Read again at once, though the file's time may not show it.
            if let Some(path) = path {
                self.kept.remove(path);
            }
        } else {
            self.ignored.insert(word.to_owned());
        }
    }

    /// Leaves `word` unmarked until the app quits.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.to_owned());
    }
}

/// Moves the words learned before they were kept in the configuration
/// folder, in the file at `old`, into the writer's words at `global`.
pub fn move_learned(old: &Path, global: &Path) {
    let words = Vocabulary::read(old);
    let text = std::fs::read_to_string(old).unwrap_or_default();
    let is_moved = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .all(|word| vocabulary::add_word(global, word).is_ok());
    if is_moved && !words.is_empty() {
        drop(std::fs::remove_file(old));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(spelling: &mut Spelling, editor: &Editor, sources: &Sources) -> Vec<String> {
        spelling
            .misspelled(editor, sources)
            .into_iter()
            .map(|word| editor.text()[word].to_owned())
            .collect()
    }

    #[test]
    fn a_word_learned_for_a_project_stays_there_and_one_learned_everywhere_goes_everywhere() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let global = folder.path().join("config/lexicon.txt");
        let book = Sources {
            project_lexicon: Some(folder.path().join("Book/.pinax/lexicon.txt")),
            references: None,
        };
        let essay = Sources {
            project_lexicon: Some(folder.path().join("Essay/.pinax/lexicon.txt")),
            references: None,
        };
        let editor = Editor::new("The holonomies of anyons are recieved and wrnog.\n");
        let mut spelling = Spelling::new(Some(global.clone()));
        assert_eq!(spelling.places(&book), [Place::Project, Place::Everywhere]);
        assert_eq!(spelling.places(&Sources::default()), [Place::Everywhere]);
        assert_eq!(
            words(&mut spelling, &editor, &book),
            ["holonomies", "anyons", "recieved", "wrnog"]
        );
        spelling.learn("holonomies", Place::Project, &book);
        spelling.learn("anyons", Place::Everywhere, &book);
        spelling.ignore("wrnog");
        assert_eq!(words(&mut spelling, &editor, &book), ["recieved"]);
        assert_eq!(
            words(&mut spelling, &editor, &essay),
            ["holonomies", "recieved"]
        );
        spelling.is_on = false;
        assert_eq!(words(&mut spelling, &editor, &book), Vec::<String>::new());

        let mut again = Spelling::new(Some(global));
        assert_eq!(words(&mut again, &editor, &book), ["recieved", "wrnog"]);
        assert_eq!(
            std::fs::read_to_string(folder.path().join("Book/.pinax/lexicon.txt"))
                .ok()
                .as_deref(),
            Some("holonomies\n")
        );
        let mut unkept = Spelling::new(None);
        unkept.learn("recieved", Place::Everywhere, &Sources::default());
        assert_eq!(
            words(&mut unkept, &editor, &Sources::default()),
            ["holonomies", "anyons", "wrnog"],
            "a word not kept is still left unmarked"
        );
    }

    #[test]
    fn the_names_of_the_references_count_and_follow_the_file_as_it_changes() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let references = folder.path().join("works.toml");
        let entry = |handle: &str, authors: &str| {
            format!("[[papers]]\nhandle = \"{handle}\"\nauthors = \"{authors}\"\ntitle = \"A\"\n\n")
        };
        std::fs::write(&references, entry("thooft-1974", "Gerard 't Hooft")).expect("written");
        let sources = Sources {
            project_lexicon: None,
            references: Some(references.clone()),
        };
        let editor = Editor::new("As Hooft and Schrödinger showed.\n");
        let mut spelling = Spelling::new(None);
        assert_eq!(words(&mut spelling, &editor, &sources), ["Schrödinger"]);
        assert_eq!(
            spelling
                .suggestions("Hoft", &sources)
                .first()
                .map(String::as_str),
            Some("Hooft")
        );

        // A longer file, so its size shows the change whatever the clock.
        let both = entry("thooft-1974", "Gerard 't Hooft")
            + &entry("schrodinger-1926", "Erwin Schrödinger");
        std::fs::write(&references, both).expect("written");
        assert_eq!(
            words(&mut spelling, &editor, &sources),
            Vec::<String>::new()
        );
        std::fs::write(&references, "not toml at all [[").expect("written");
        assert_eq!(
            words(&mut spelling, &editor, &sources),
            ["Hooft", "Schrödinger"],
            "a file that cannot be read names no one"
        );
    }

    #[test]
    fn words_learned_before_move_into_the_writers_own() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let old = folder.path().join("state/words.txt");
        let global = folder.path().join("config/lexicon.txt");
        std::fs::create_dir_all(folder.path().join("state")).expect("made");
        std::fs::write(&old, "spinor\nanyon\n").expect("written");
        move_learned(&old, &global);
        assert!(!old.exists());
        assert_eq!(
            std::fs::read_to_string(&global).ok().as_deref(),
            Some("anyon\nspinor\n")
        );
        move_learned(&old, &global);
        assert!(global.exists(), "nothing to move leaves the words be");
    }
}
