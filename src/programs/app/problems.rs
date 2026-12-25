//! The problems list: what `beresta check` finds in the open note's
//! document and its project, shown in the sidebar's place, each problem a
//! row of what is wrong over where it is, a click from its place.

use std::path::Path;

use beresta::document::layout::pages::Item;
use beresta::issues::Issue;

use crate::list::{List, PAD, TITLE};
use crate::sidebar::{HEADER, WIDTH};
use crate::ui::{self, HOVER, LabelLook, MUTED, Ui};

/// The height of a row: a line for what is wrong, and one for where.
pub const ROW: f32 = 40.0;

/// The problems panel, while it is open: where its rows are.
#[derive(Clone, Debug)]
pub struct ProblemsPanel {
    /// The rows, a problem each.
    pub list: List,
}

impl Default for ProblemsPanel {
    fn default() -> Self {
        Self {
            list: List::new(ROW),
        }
    }
}

impl ProblemsPanel {
    /// What is drawn below the sidebar's header in a window `height` tall:
    /// the panel's name, then a row for each of `problems`, its place
    /// named from `root`.
    pub fn items(&self, ui: &mut Ui, problems: &[Issue], root: &Path, height: f32) -> Vec<Item> {
        let mut items = vec![List::background(height)];
        let small = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let left = PAD + 8.0;
        let row_width = WIDTH - PAD - 8.0 - left;
        for (n, top) in self.list.shown(problems.len(), height) {
            let problem = &problems[n];
            if self.list.hovered == Some(n) {
                items.push(self.list.fill(top, HOVER));
            }
            let message = LabelLook::PLAIN.in_color(ui::TEXT);
            items.extend(ui.label(&problem.message, message, (left, top + 17.0), row_width));
            items.extend(ui.label(&place(problem, root), small, (left, top + 33.0), row_width));
        }
        items.push(List::title_band());
        let name = match problems.len() {
            0 => "No problems".to_owned(),
            1 => "1 problem".to_owned(),
            count => format!("{count} problems"),
        };
        items.extend(ui.label(
            &name,
            small,
            (left, ui::baseline_in(HEADER, TITLE, small)),
            WIDTH,
        ));

        items
    }
}

/// Where `problem` is, as its row names it: its file from `root`, and its
/// line when it has one.
#[must_use]
pub fn place(problem: &Issue, root: &Path) -> String {
    let file = Path::new(&problem.origin);
    let shown = file.strip_prefix(root).unwrap_or(file).display();

    match problem.line {
        Some(line) => format!("{shown}, line {line}"),
        None => shown.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_names_its_place() {
        let root = Path::new("/Projects/Book");
        let at = Issue::at("/Projects/Book/1. Fibers.md", 12, "a line runs long");
        assert_eq!(place(&at, root), "1. Fibers.md, line 12");
        let whole = Issue::new("/Projects/Book/+code/movie.mp4", "it waits");
        assert_eq!(place(&whole, root), "+code/movie.mp4");
    }
}
