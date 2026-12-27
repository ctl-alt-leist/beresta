//! Portable names: a project syncs to every system, so each name it shares
//! must be one every system can keep. Windows refuses some characters, a
//! name ending in a dot or a space, and the names of its devices; Windows
//! and the Mac each keep one of two names that differ only by case; and a
//! name whose accents are written decomposed is another name to Linux than
//! the same name composed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::issues::Issue;

/// The characters Windows does not allow in a name, beside the control
/// characters.
const REFUSED: [char; 9] = ['<', '>', ':', '"', '|', '?', '*', '\\', '/'];

/// The names Windows keeps for its devices, whatever their case or
/// extension.
const DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Why `name` cannot be kept on every system, in words, or none when it can.
#[must_use]
pub fn fault(name: &str) -> Option<String> {
    let refused: BTreeSet<char> = name
        .chars()
        .filter(|character| REFUSED.contains(character) || character.is_control())
        .collect();
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let fault = if !refused.is_empty() {
        let shown: Vec<String> = refused
            .iter()
            .map(|character| {
                if character.is_control() {
                    format!("U+{:04X}", u32::from(*character))
                } else {
                    format!("“{character}”")
                }
            })
            .collect();
        Some(format!(
            "holds {}, which Windows does not allow in a name",
            shown.join(" and ")
        ))
    } else if name.ends_with('.') || name.ends_with(' ') {
        Some("ends in a dot or a space, which Windows drops from a name".to_owned())
    } else if DEVICES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(stem))
    {
        Some(format!("is named {stem}, which Windows keeps for a device"))
    } else if !is_nfc(name) {
        Some(
            "writes its accents decomposed, so Linux takes it for another name than the same \
             name composed; beresta format composes it"
                .to_owned(),
        )
    } else {
        None
    };

    fault
}

/// The problems of the names of `files`, each a path from the project's
/// root at `root` with `/` between names: a name that cannot be kept on
/// every system, and two in one folder that differ only by case.
#[must_use]
pub fn problems(root: &Path, files: &[String]) -> Vec<Issue> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for file in files {
        let mut path = String::new();
        for name in file.split('/') {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(name);
            names.insert(path.clone());
        }
    }
    let faults = names.iter().filter_map(|path| {
        let name = path.rsplit('/').next().unwrap_or(path);
        fault(name).map(|fault| {
            Issue::new(
                root.join(path).display().to_string(),
                format!("its name {fault}; rename it so every system can keep it"),
            )
        })
    });
    let mut folded: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for path in &names {
        let key: String = path.nfc().collect::<String>().to_lowercase();
        folded.entry(key).or_default().push(path);
    }
    let cases = folded.values().filter_map(|paths| match paths.as_slice() {
        [first, second, ..] => Some(Issue::new(
            root.join(second).display().to_string(),
            format!(
                "its name differs from {} only by case, and Windows and the Mac keep only one of \
                 the two in a folder; rename one of them",
                first.rsplit('/').next().unwrap_or(first)
            ),
        )),
        _ => None,
    });

    faults.chain(cases).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_every_system_keeps_has_no_fault() {
        for name in [
            "1. Fibers.md",
            "Schrödinger.md",
            "+figures",
            "a. Notation.md",
            "CONSOLE.md",
        ] {
            assert_eq!(fault(name), None, "{name}");
        }
    }

    #[test]
    fn a_name_windows_refuses_or_linux_reads_otherwise_has_its_fault() {
        assert!(fault("Gauge: Fibers.md").is_some_and(|fault| fault.contains("“:”")));
        assert!(fault("Why?.md").is_some_and(|fault| fault.contains("“?”")));
        assert!(fault("Draft.").is_some_and(|fault| fault.contains("dot")));
        assert!(
            fault("aux.md").is_some_and(|fault| fault.contains("AUX") || fault.contains("aux"))
        );
        let decomposed: String = "Schrödinger.md".nfd().collect();
        assert!(fault(&decomposed).is_some_and(|fault| fault.contains("decomposed")));
    }

    #[test]
    fn two_names_in_a_folder_that_differ_by_case_are_a_problem() {
        let files = [
            "Notes/fibers.md".to_owned(),
            "Notes/Fibers.md".to_owned(),
            "Other/fibers.md".to_owned(),
        ];
        let problems = problems(Path::new("/p"), &files);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].message.contains("only by case"));
    }
}
