//! `beresta format`: the notes' paragraphs wrapped to the line length, and
//! what is mechanical of the house layout mended: tables aligned and lone
//! row breaks of aligned displays doubled; and names written with their
//! accents decomposed written composed.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use beresta::document::format::{lint, wrap};
use beresta::project::Document;

/// Wraps the paragraphs of every note at or under `target` to the
/// project's line length and mends what the profile's checks can, writing
/// each note that changes, and names them.
///
/// # Errors
///
/// When a note cannot be read or written, or the output written to.
pub fn run(document: &Document, target: &Path, output: &mut impl Write) -> io::Result<ExitCode> {
    let width = document.line_length();
    let rules = lint::Rules::from_profile(&document.profile);
    let target = std::path::absolute(target)?;
    let mut changed = Vec::new();
    // A document of one note takes its title from whichever of its two
    // titles was edited last.
    let titled =
        beresta::project::titles::settle(&document.folder(), None).map_err(io::Error::other)?;
    changed.extend(titled.and_then(|path| {
        path.strip_prefix(&document.project.root)
            .ok()
            .map(|path| path.display().to_string())
    }));

    let is_targeted = |path: &Path| path.starts_with(&target) || target == document.project.root;
    changed.extend(compose_names(document, &is_targeted)?);

    for place in &document.notes {
        // Its name composed, if it was not.
        let relative: String = place.relative.to_string_lossy().nfc().collect();
        let path = document.project.root.join(&relative);
        if is_targeted(&path) {
            let written = std::fs::read(&path)?;
            let source = beresta::files::read_text(&path).map_err(io::Error::other)?;
            let wrapped = lint::fix(&wrap::wrap(&source, width), &rules);
            // A note in another system's form is written in the one form.
            if wrapped.as_bytes() != written {
                beresta::files::write_atomically(&path, wrapped.as_bytes())
                    .map_err(io::Error::other)?;
                changed.push(relative);
            }
        }
    }

    changed.sort();
    changed.dedup();
    if changed.is_empty() {
        writeln!(
            output,
            "every note is formatted, wrapped to {width} characters"
        )?;
    } else {
        writeln!(output, "formatted, wrapped to {width} characters:")?;
        for note in &changed {
            writeln!(output, "  {note}")?;
        }
    }

    Ok(ExitCode::SUCCESS)
}

/// Renames each note, and each folder holding one, whose name writes its
/// accents decomposed, as an older Mac did, to the name composed, mending
/// the links to it, and gives the names it wrote. The deepest go first, so
/// a folder's own path is whole when its turn comes.
fn compose_names(
    document: &Document,
    is_targeted: &impl Fn(&Path) -> bool,
) -> io::Result<Vec<String>> {
    let root = &document.project.root;
    let decomposed: BTreeSet<PathBuf> = document
        .notes
        .iter()
        .flat_map(|place| place.relative.ancestors().map(Path::to_path_buf))
        .filter(|relative| {
            relative
                .file_name()
                .is_some_and(|name| !is_nfc(&name.to_string_lossy()))
        })
        .filter(|relative| is_targeted(&root.join(relative)))
        .collect();
    let mut renamed = Vec::new();
    for relative in decomposed.iter().rev() {
        let name: String = relative
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().nfc().collect());
        beresta::ops::arrange::rename(&root.join(relative), &name, root)
            .map_err(io::Error::other)?;
        renamed.push(relative.to_string_lossy().nfc().collect());
    }

    Ok(renamed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beresta::document::model::Text;

    #[test]
    fn format_wraps_what_check_reports_and_check_is_then_quiet() {
        let root = tempfile::tempdir().expect("a temporary directory");
        std::fs::create_dir_all(root.path().join(".beresta/profiles")).expect("the anchor");
        std::fs::write(
            root.path().join(".beresta/profiles/article.toml"),
            "[source]\nline_length = 12\n",
        )
        .expect("the profile");
        let note = root.path().join("Note.md");
        std::fs::write(&note, "# Title\n\none two three four\n").expect("the note");
        let check = |document: &Document| {
            let text = Text::read(document).expect("it reads");
            let mut output = Vec::new();
            let _status = super::super::check::run(document, &text, &mut output).expect("it runs");
            String::from_utf8(output).expect("text")
        };
        let document = Document::open(root.path(), None).expect("it opens");
        assert!(
            check(&document).contains("Note.md:3: the line runs past 12"),
            "{}",
            check(&document)
        );

        let mut output = Vec::new();
        let _status = run(&document, root.path(), &mut output).expect("it runs");
        assert_eq!(
            std::fs::read_to_string(&note).expect("read"),
            "# Title\n\none two\nthree four\n"
        );
        assert!(
            check(&document).contains("no problems"),
            "{}",
            check(&document)
        );
    }
}
