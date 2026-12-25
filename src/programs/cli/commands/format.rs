//! `beresta format`: the notes' paragraphs wrapped to the line length, and
//! what is mechanical of the house layout mended: tables aligned and lone
//! row breaks of aligned displays doubled.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use beresta::document::format::{lint, wrap};
use beresta::project::Project;

/// Wraps the paragraphs of every note at or under `target` to the
/// project's line length and mends what the profile's checks can, writing
/// each note that changes, and names them.
///
/// # Errors
///
/// When a note cannot be read or written, or the output written to.
pub fn run(project: &Project, target: &Path, output: &mut impl Write) -> io::Result<ExitCode> {
    let width = project.line_length();
    let rules = lint::Rules::from_profile(&project.profile);
    let target = std::path::absolute(target)?;
    let mut changed = Vec::new();
    // A document of one note takes its title from whichever of its two
    // titles was edited last.
    let titled =
        beresta::project::titles::settle(&project.folder(), None).map_err(io::Error::other)?;
    changed.extend(titled.and_then(|path| {
        path.strip_prefix(&project.root)
            .ok()
            .map(|path| path.display().to_string())
    }));

    for place in &project.notes {
        let path = project.root.join(&place.relative);
        if path.starts_with(&target) || target == project.root {
            let source = std::fs::read_to_string(&path)?;
            let wrapped = lint::fix(&wrap::wrap(&source, width), &rules);
            if wrapped != source {
                write_atomically(&path, &wrapped)?;
                changed.push(place.relative.display().to_string());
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

/// Replaces the file at `path` with `text` at once, so no reader sees it
/// half written.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(".{name}.wrapping"));
    std::fs::write(&temporary, text)?;

    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beresta::document::model::Document;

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
        let check = |project: &Project| {
            let document = Document::read(project).expect("it reads");
            let mut output = Vec::new();
            let _status =
                super::super::check::run(project, &document, &mut output).expect("it runs");
            String::from_utf8(output).expect("text")
        };
        let project = Project::open(root.path(), None).expect("it opens");
        assert!(
            check(&project).contains("Note.md:3: the line runs past 12"),
            "{}",
            check(&project)
        );

        let mut output = Vec::new();
        let _status = run(&project, root.path(), &mut output).expect("it runs");
        assert_eq!(
            std::fs::read_to_string(&note).expect("read"),
            "# Title\n\none two\nthree four\n"
        );
        assert!(
            check(&project).contains("no problems"),
            "{}",
            check(&project)
        );
    }
}
