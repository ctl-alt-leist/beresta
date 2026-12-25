//! The outline: the open note's headings, shown in the sidebar's place,
//! each indented by its level, the one the cursor is under marked.

use beresta::document::layout::pages::Item;
use beresta::editor::outline::Heading;

use crate::list::{List, PAD};
use crate::sidebar::{HEADER, INDENT, ROW, WIDTH};
use crate::ui::{self, ACTIVE, HOVER, LabelLook, MUTED, Ui};

/// The outline panel, while it is open: where its rows are.
#[derive(Clone, Debug)]
pub struct Outline {
    /// The rows, a heading each.
    pub list: List,
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            list: List::new(ROW),
        }
    }
}

impl Outline {
    /// What is drawn below the sidebar's header in a window `height` tall:
    /// the panel's name, then a row for each of `headings`, `current`
    /// marked.
    pub fn items(
        &self,
        ui: &mut Ui,
        headings: &[Heading],
        current: Option<usize>,
        height: f32,
    ) -> Vec<Item> {
        let mut items = vec![List::background(height)];
        let shallowest = headings
            .iter()
            .map(|heading| heading.level)
            .min()
            .unwrap_or(1);
        for (n, top) in self.list.shown(headings.len(), height) {
            let heading = &headings[n];
            let is_current = current == Some(n);
            let look = LabelLook::PLAIN
                .in_color(if heading.level > shallowest + 1 {
                    MUTED
                } else {
                    ui::TEXT
                })
                .at_weight(if is_current { 500 } else { 400 });
            if is_current || self.list.hovered == Some(n) {
                let color = if is_current { ACTIVE } else { HOVER };
                items.push(self.list.fill(top, color));
            }
            let depth = f32::from(heading.level - shallowest);
            let left = PAD + 8.0 + depth * INDENT;
            let title = if heading.title.is_empty() {
                "Untitled"
            } else {
                &heading.title
            };
            items.extend(ui.label(
                title,
                look,
                (left, ui::baseline_in(top, ROW, look)),
                WIDTH - PAD - 8.0 - left,
            ));
        }
        items.push(List::title_band());
        let small = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let name = if headings.is_empty() {
            "No headings"
        } else {
            "Outline"
        };
        items.extend(ui.label(
            name,
            small,
            (
                PAD + 8.0,
                ui::baseline_in(HEADER, crate::list::TITLE, small),
            ),
            WIDTH,
        ));

        items
    }
}
