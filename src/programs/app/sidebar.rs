//! The sidebar: the vault's name above every file in it, folders opening and
//! closing on a click, the open file's row marked.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;

use crate::files::Renaming;
use crate::ui::{self, ACTIVE, BORDER, Button, CHROME, HOVER, LabelLook, MUTED, Ui};
use crate::vault::{Node, Vault};

/// The sidebar's width, in points.
pub const WIDTH: f32 = 270.0;
/// The height of the header holding the vault's name.
pub const HEADER: f32 = 38.0;
/// The height of a row.
pub const ROW: f32 = 24.0;
/// How far each level of folders is indented.
pub const INDENT: f32 = 14.0;
/// The room before a row's label: the chevron's for a folder, and the same
/// for a file so their names line up.
const LEAD: f32 = 22.0;
/// The space around the rows.
const PAD: f32 = 6.0;
/// The room between a folder's chapters and its appendices, a rule across
/// its middle: a row let go in its upper half follows the last chapter, in
/// its lower half comes before the first appendix.
pub const DIVIDER: f32 = 12.0;

/// A row of the tree as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    /// The file or folder.
    pub node: &'a Node,
    /// How deep it is.
    pub depth: usize,
    /// For a folder, whether it is open.
    pub is_open: bool,
}

/// A row being dragged to another place in the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Dragging {
    /// The file or folder dragged.
    pub path: PathBuf,
    /// Where the pointer is.
    pub point: (f32, f32),
    /// The name it would take, let go there, as the page following the
    /// pointer shows it; its own name when it would not move.
    pub shown: String,
}

/// Where a dragged row would land, let go where the pointer is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landing {
    /// Into a folder, after what it holds of the row's role.
    Into(PathBuf),
    /// Beside a row: above it, or below it, among its siblings.
    Beside {
        /// The row beside which it lands.
        path: PathBuf,
        /// Whether below it.
        is_below: bool,
    },
}

/// The sidebar's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sidebar {
    /// The folders open.
    pub expanded: HashSet<PathBuf>,
    /// The file open in the window.
    pub active: Option<PathBuf>,
    /// How far down the rows are scrolled.
    pub scroll: f32,
    /// Whether it is hidden.
    pub is_hidden: bool,
    /// The row the pointer is over, by its place in the rows.
    pub hovered: Option<usize>,
    /// The name being written for a row's file, in place of its label.
    pub renaming: Option<Renaming>,
    /// The row being dragged.
    pub dragging: Option<Dragging>,
}

impl Sidebar {
    /// How wide it is as shown.
    #[must_use]
    pub fn width(&self) -> f32 {
        if self.is_hidden { 0.0 } else { WIDTH }
    }

    /// The rows shown: every node whose folders are all open.
    #[must_use]
    pub fn rows<'a>(&self, vault: &'a Vault) -> Vec<Row<'a>> {
        let mut rows = Vec::new();
        self.collect(&vault.nodes, 0, &mut rows);

        rows
    }

    fn collect<'a>(&self, nodes: &'a [Node], depth: usize, rows: &mut Vec<Row<'a>>) {
        for node in nodes {
            let is_open = node.is_dir && self.expanded.contains(&node.path);
            rows.push(Row {
                node,
                depth,
                is_open,
            });
            if is_open {
                self.collect(&node.children, depth + 1, rows);
            }
        }
    }

    /// Marks `path` as the open file and opens the folders down to it.
    pub fn set_active(&mut self, root: &Path, path: Option<&Path>) {
        self.active = path.map(Path::to_owned);
        let folders = path
            .into_iter()
            .flat_map(Path::ancestors)
            .skip(1)
            .take_while(|folder| folder.starts_with(root) && *folder != root);
        self.expanded.extend(folders.map(Path::to_owned));
    }

    /// The top of row `n`, below the window's top, as scrolled, a divider
    /// before each first appendix pushing the rows after it down.
    #[must_use]
    pub fn row_top(&self, vault: &Vault, n: usize) -> f32 {
        let dividers = self
            .rows(vault)
            .iter()
            .take(n + 1)
            .filter(|row| chapter_before(vault, row.node).is_some())
            .count();
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let room = n as f32 * ROW + dividers as f32 * DIVIDER;

        HEADER + PAD - self.scroll + room
    }

    /// The place among the rows of the row a point `y` below the window's
    /// top falls on; none in a divider.
    #[must_use]
    pub fn index_at(&self, vault: &Vault, y: f32) -> Option<usize> {
        let count = self.rows(vault).len();
        let index = (0..count).find(|n| {
            let top = self.row_top(vault, *n);
            (top..top + ROW).contains(&y)
        });

        index.filter(|_| y >= HEADER)
    }

    /// The divider a point `y` falls in, as the first appendix below it,
    /// by its place among the rows, and whether `y` is in its upper half.
    fn divider_at(&self, vault: &Vault, y: f32) -> Option<(usize, bool)> {
        let rows = self.rows(vault);
        let found = rows.iter().enumerate().find_map(|(n, row)| {
            let top = self.row_top(vault, n);
            let is_in = chapter_before(vault, row.node).is_some()
                && (top - DIVIDER..top).contains(&y)
                && y >= HEADER;
            is_in.then_some((n, y < top - 0.5 * DIVIDER))
        });

        found
    }

    /// The folder whose row a point `y` below the window's top falls on,
    /// if it falls on a folder's.
    #[must_use]
    pub fn folder_at(&self, vault: &Vault, y: f32) -> Option<PathBuf> {
        self.row_at(vault, y)
            .filter(|row| row.node.is_dir)
            .map(|row| row.node.path.clone())
    }

    /// The row a point `y` below the window's top falls on.
    #[must_use]
    pub fn row_at<'a>(&self, vault: &'a Vault, y: f32) -> Option<Row<'a>> {
        self.index_at(vault, y)
            .and_then(|index| self.rows(vault).into_iter().nth(index))
    }

    /// Where the row dragged would land, let go at `point`: into a folder
    /// when over the middle of its row, otherwise above or below the row
    /// under the pointer; never on itself or within itself, and nowhere off
    /// the sidebar.
    #[must_use]
    pub fn landing(&self, vault: &Vault, dragged: &Path, point: (f32, f32)) -> Option<Landing> {
        let index = self
            .index_at(vault, point.1)
            .filter(|_| point.0 < self.width());
        let row = index.and_then(|index| {
            self.rows(vault)
                .into_iter()
                .nth(index)
                .map(|row| (index, row))
        });
        let landing = row.map(|(index, row)| {
            let within = (point.1 - self.row_top(vault, index)) / ROW;
            if row.node.is_dir && (0.25..0.75).contains(&within) {
                Landing::Into(row.node.path.clone())
            } else {
                Landing::Beside {
                    path: row.node.path.clone(),
                    is_below: within >= 0.5,
                }
            }
        });

        // In a divider: after the last chapter above it, or before the
        // first appendix below it.
        let divided = self
            .divider_at(vault, point.1)
            .filter(|_| landing.is_none() && point.0 < self.width())
            .and_then(|(n, is_upper)| {
                let appendix = self.rows(vault).into_iter().nth(n)?.node;
                let landed = if is_upper {
                    Landing::Beside {
                        path: chapter_before(vault, appendix)?.path.clone(),
                        is_below: true,
                    }
                } else {
                    Landing::Beside {
                        path: appendix.path.clone(),
                        is_below: false,
                    }
                };
                Some(landed)
            });

        landing.or(divided).filter(|landing| {
            let onto = match landing {
                Landing::Into(path) | Landing::Beside { path, .. } => path,
            };
            !onto.starts_with(dragged)
        })
    }

    /// The pointer is over `y`, or out of the sidebar; true when the row it
    /// is over changed.
    pub fn hover(&mut self, vault: &Vault, y: Option<f32>) -> bool {
        let hovered = y.and_then(|y| self.index_at(vault, y));
        let changed = hovered != self.hovered;
        self.hovered = hovered;

        changed
    }

    /// A click at `y`: a folder opens or closes, and a file is given back to
    /// be opened.
    pub fn click(&mut self, vault: &Vault, y: f32) -> Option<PathBuf> {
        let row = self
            .row_at(vault, y)
            .map(|row| (row.node.path.clone(), row.node.is_dir));

        match row {
            Some((path, true)) => {
                if !self.expanded.remove(&path) {
                    self.expanded.insert(path);
                }
                None
            }
            Some((path, false)) => Some(path),
            None => None,
        }
    }

    /// Scrolls by `amount`, within what the rows need in a window `height`
    /// tall.
    pub fn scroll_by(&mut self, vault: &Vault, amount: f32, height: f32) {
        let count = self.rows(vault).len();
        // The bottom of the row after the last is where the rows end.
        let end = self.row_top(vault, count) + self.scroll;
        let most = (end + PAD - height).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// The button in the header that opens another vault.
    #[must_use]
    pub fn vault_button() -> Button {
        Button::in_bar("⋯", WIDTH - 9.0 - Button::SIZE.0, 0.0, HEADER)
    }

    /// What is drawn, for a window `height` tall, the vault button marked
    /// when `is_button_hovered`.
    pub fn items(
        &self,
        ui: &mut Ui,
        vault: &Vault,
        height: f32,
        is_button_hovered: bool,
    ) -> Vec<Item> {
        let mut items = vec![
            ui::fill((0.0, 0.0), (WIDTH, height), CHROME),
            ui::fill((WIDTH - 1.0, 0.0), (1.0, height), BORDER),
        ];
        let rows = self.rows(vault);
        for (n, row) in rows.iter().enumerate() {
            let top = self.row_top(vault, n);
            if top + ROW > HEADER && top < height {
                items.extend(self.row_items(ui, row, top, self.hovered == Some(n)));
            }
            let middle = top - 0.5 * DIVIDER;
            if chapter_before(vault, row.node).is_some() && middle > HEADER && middle < height {
                #[allow(clippy::cast_precision_loss, reason = "folders nest a few deep")]
                let left = PAD + 8.0 + row.depth as f32 * INDENT + LEAD;
                items.push(ui::fill(
                    (left, middle - 0.5),
                    (WIDTH - PAD - 8.0 - left, 1.0),
                    BORDER,
                ));
            }
        }
        items.extend(self.dragging_items(ui, vault, &rows));
        // The header is drawn over rows scrolled under it.
        let header_look = LabelLook::PLAIN.at_weight(600);
        items.push(ui::fill((0.0, 0.0), (WIDTH - 1.0, HEADER), CHROME));
        items.push(ui::fill((0.0, HEADER - 1.0), (WIDTH - 1.0, 1.0), BORDER));
        items.extend(ui.label(
            &vault.name(),
            header_look,
            (14.0, ui::baseline_in(0.0, HEADER, header_look)),
            WIDTH - 23.0 - Button::SIZE.0,
        ));
        items.extend(Self::vault_button().items(ui, is_button_hovered));

        items
    }

    /// What a drag draws: where the row would land, a line between rows or
    /// the folder marked, and a page with the row's name following the
    /// pointer.
    fn dragging_items(&self, ui: &mut Ui, vault: &Vault, rows: &[Row]) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(dragging) = &self.dragging {
            let accent = crate::note::CARET;
            let index_of = |path: &Path| rows.iter().position(|row| row.node.path == path);
            match self.landing(vault, &dragging.path, dragging.point) {
                Some(Landing::Into(folder)) => {
                    if let Some(n) = index_of(&folder) {
                        let top = self.row_top(vault, n);
                        items.push(ui::fill((PAD, top), (WIDTH - 2.0 * PAD, ROW), ACTIVE));
                        items.extend(self.row_items(ui, &rows[n], top, false));
                    }
                }
                Some(Landing::Beside { path, is_below }) => {
                    if let Some(n) = index_of(&path) {
                        let top = self.row_top(vault, n) + if is_below { ROW } else { 0.0 };
                        #[allow(clippy::cast_precision_loss, reason = "folders nest a few deep")]
                        let left = PAD + 8.0 + rows[n].depth as f32 * INDENT;
                        items.push(ui::fill(
                            (left, top - 1.0),
                            (WIDTH - PAD - left, 2.0),
                            accent,
                        ));
                    }
                }
                None => {}
            }
            let name = &dragging.shown;
            let look = LabelLook::PLAIN;
            let width = (ui.width(name, look) + 24.0).min(WIDTH - 2.0 * PAD);
            let corner = (dragging.point.0 + 10.0, dragging.point.1 - 0.5 * ROW);
            items.push(ui::fill(
                (corner.0 - 1.0, corner.1 - 1.0),
                (width + 2.0, ROW + 2.0),
                BORDER,
            ));
            items.push(ui::fill(corner, (width, ROW), PAPER));
            items.push(ui::fill(
                (corner.0 + 7.0, corner.1 + 6.0),
                (2.0, ROW - 12.0),
                accent,
            ));
            let baseline = ui::baseline_in(corner.1, ROW, look);
            items.extend(ui.label(name, look, (corner.0 + 14.0, baseline), width - 18.0));
        }

        items
    }

    fn row_items(&self, ui: &mut Ui, row: &Row, top: f32, is_hovered: bool) -> Vec<Item> {
        let node = row.node;
        let is_active = self.active.as_deref() == Some(node.path.as_path());
        let is_auxiliary = node.name.starts_with('_') || node.name.starts_with('+');
        let look = LabelLook::PLAIN
            .in_color(if is_auxiliary { MUTED } else { ui::TEXT })
            .at_weight(if is_active { 500 } else { 400 })
            // A PDF beside the note it was built from reads apart from it.
            .in_italic(node.is_pdf());
        #[allow(clippy::cast_precision_loss, reason = "folders nest a few deep")]
        let left = PAD + 8.0 + row.depth as f32 * INDENT;
        let baseline = ui::baseline_in(top, ROW, look);
        let mut items = Vec::new();
        if is_active || is_hovered {
            let color = if is_active { ACTIVE } else { HOVER };
            items.push(ui::fill((PAD, top), (WIDTH - 2.0 * PAD, ROW), color));
        }
        if node.is_dir {
            let chevron = if row.is_open { "▾" } else { "▸" };
            items.extend(ui.label(chevron, look.in_color(MUTED), (left, baseline), LEAD));
        }
        let label_left = left + LEAD;
        let label_width = WIDTH - PAD - 8.0 - label_left;
        let renaming = self
            .renaming
            .as_ref()
            .filter(|renaming| renaming.path == node.path);
        if let Some(renaming) = renaming {
            // The field covers the label, the name written in it, the caret
            // after it.
            let field_left = label_left - 4.0;
            let field_width = label_width + 4.0;
            items.push(ui::fill(
                (field_left - 1.0, top + 1.0),
                (field_width + 2.0, ROW - 2.0),
                BORDER,
            ));
            items.push(ui::fill(
                (field_left, top + 2.0),
                (field_width, ROW - 4.0),
                PAPER,
            ));
            let plain = LabelLook::PLAIN;
            items.extend(ui.label(&renaming.field, plain, (label_left, baseline), label_width));
            let typed = ui.width(&renaming.field, plain).min(label_width);
            items.push(ui::fill(
                (label_left + typed + 1.0, top + 5.0),
                (1.5, ROW - 10.0),
                crate::note::CARET,
            ));
        } else {
            items.extend(ui.label(node.shown_name(), look, (label_left, baseline), label_width));
        }

        items
    }
}

/// The chapter just before `node` in its folder, when `node` is the first
/// appendix after it, where the divider between the two stands.
fn chapter_before<'a>(vault: &'a Vault, node: &Node) -> Option<&'a Node> {
    use beresta::project::roles::{Division, Role};
    let siblings = node
        .path
        .parent()
        .and_then(|parent| vault.find(parent).map(|folder| folder.children.as_slice()))
        .unwrap_or(&vault.nodes);
    let names: Vec<&str> = siblings
        .iter()
        .map(|sibling| sibling.name.as_str())
        .collect();
    let role = |node: &Node| {
        let stem = node.name.strip_suffix(".md").unwrap_or(&node.name);
        Division::of(stem, &names).role
    };
    let place = siblings
        .iter()
        .position(|sibling| sibling.path == node.path);
    let before = place
        .and_then(|place| place.checked_sub(1))
        .and_then(|before| siblings.get(before));

    before.filter(|before| role(node) == Role::Appendix && role(before) == Role::Chapter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::vault_of;

    fn names(sidebar: &Sidebar, vault: &Vault) -> Vec<String> {
        sidebar
            .rows(vault)
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.node.shown_name()))
            .collect()
    }

    /// The `y` of the middle of row `n`.
    fn row_y(n: u16) -> f32 {
        HEADER + PAD + (f32::from(n) + 0.5) * ROW
    }

    #[test]
    fn a_click_on_a_folder_opens_it_and_again_closes_it() {
        let root = vault_of(&["Part/One.md", "Part/Two.md", "Loose.md"]);
        let vault = Vault::read(root.path());
        let mut sidebar = Sidebar::default();
        assert_eq!(names(&sidebar, &vault), ["Part", "Loose"]);
        assert_eq!(sidebar.click(&vault, row_y(0)), None);
        assert_eq!(names(&sidebar, &vault), ["Part", "  One", "  Two", "Loose"]);
        assert_eq!(
            sidebar.click(&vault, row_y(2)),
            Some(root.path().join("Part/Two.md"))
        );
        sidebar.click(&vault, row_y(0));
        assert_eq!(names(&sidebar, &vault), ["Part", "Loose"]);
        assert_eq!(sidebar.click(&vault, HEADER - 1.0), None);
        assert_eq!(sidebar.click(&vault, row_y(9)), None);
    }

    #[test]
    fn the_row_under_the_pointer_is_marked_until_it_leaves() {
        let root = vault_of(&["One.md", "Two.md"]);
        let vault = Vault::read(root.path());
        let mut sidebar = Sidebar::default();
        assert!(sidebar.hover(&vault, Some(row_y(1))));
        assert_eq!(sidebar.hovered, Some(1));
        assert!(!sidebar.hover(&vault, Some(row_y(1) + 1.0)));
        assert!(sidebar.hover(&vault, Some(HEADER - 1.0)));
        assert_eq!(sidebar.hovered, None);
        sidebar.hover(&vault, Some(row_y(0)));
        assert!(sidebar.hover(&vault, None));
        assert_eq!(sidebar.hovered, None);
    }

    #[test]
    fn opening_a_file_opens_the_folders_down_to_it() {
        let root = vault_of(&["A/B/Deep.md", "A/Other.md"]);
        let vault = Vault::read(root.path());
        let mut sidebar = Sidebar::default();
        let deep = root.path().join("A/B/Deep.md");
        sidebar.set_active(root.path(), Some(&deep));
        assert_eq!(names(&sidebar, &vault), ["A", "  B", "    Deep", "  Other"]);
        assert!(!sidebar.expanded.contains(root.path()));
        assert_eq!(sidebar.active, Some(deep));
    }

    #[test]
    fn scrolling_stops_where_the_rows_end() {
        let files: Vec<String> = (1..=40).map(|n| format!("{n}. Note.md")).collect();
        let names: Vec<&str> = files.iter().map(String::as_str).collect();
        let root = vault_of(&names);
        let vault = Vault::read(root.path());
        let mut sidebar = Sidebar::default();
        sidebar.scroll_by(&vault, 10_000.0, 400.0);
        let most = HEADER + 2.0 * PAD + 40.0 * ROW - 400.0;
        assert!((sidebar.scroll - most).abs() < 1e-3);
        assert_eq!(
            sidebar
                .row_at(&vault, 400.0 - 2.0 * PAD - 1.0)
                .map(|row| row.node.shown_name().to_owned()),
            Some("40. Note".to_owned())
        );
        sidebar.scroll_by(&vault, -20_000.0, 400.0);
        assert!(sidebar.scroll.abs() < 1e-3);
    }
}
