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
/// The header button's mark: the midline ellipsis on Apple's systems, and
/// three middle dots elsewhere, which every Latin face carries where the
/// ellipsis is often missing, as from Windows's faces.
const MORE: &str = if crate::menus::IS_APPLE {
    "⋯"
} else {
    "\u{b7}\u{b7}\u{b7}"
};
/// The room of a divider between the runs of a folder's names, a rule
/// across its middle.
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
    /// First among a folder's names of a role, which has none yet: the
    /// first front matter, or the first appendix.
    First {
        /// The folder.
        folder: PathBuf,
        /// The role it takes.
        role: beresta::project::roles::Role,
    },
}

/// A divider between the runs of a folder's names, front matter from the
/// body or the body from the appendices: a row let go in its upper half ends
/// the run above, in its lower half starts the run below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divider {
    /// The row it stands before, by its place among the rows; the count of
    /// rows when it stands after the last.
    pub at: usize,
    /// How deep the folder's names are.
    pub depth: usize,
    /// Where a row let go in its upper half lands.
    pub upper: Landing,
    /// Where a row let go in its lower half lands.
    pub lower: Landing,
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

    /// The dividers among the rows shown, in the order drawn: only while a
    /// row is dragged, since they are places to let it go, and otherwise
    /// none, so the tree reads as one list.
    #[must_use]
    pub fn dividers(&self, vault: &Vault) -> Vec<Divider> {
        self.dividers_of(&self.rows(vault))
    }

    /// The dividers shown among `rows`, the rows shown.
    fn dividers_of(&self, rows: &[Row]) -> Vec<Divider> {
        if self.dragging.is_some() {
            dividers_among(rows)
        } else {
            Vec::new()
        }
    }

    /// The top of row `n`, below the window's top, as scrolled, each divider
    /// before it pushing it down.
    #[must_use]
    pub fn row_top(&self, vault: &Vault, n: usize) -> f32 {
        self.top_among(&self.dividers(vault), n)
    }

    /// The top of row `n` among `dividers`.
    fn top_among(&self, dividers: &[Divider], n: usize) -> f32 {
        let before = dividers.iter().filter(|divider| divider.at <= n).count();
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let room = n as f32 * ROW + before as f32 * DIVIDER;

        HEADER + PAD - self.scroll + room
    }

    /// The top of the `q`th divider of `dividers`.
    fn divider_top(&self, dividers: &[Divider], q: usize) -> f32 {
        #[allow(clippy::cast_precision_loss, reason = "rows are few")]
        let room = dividers[q].at as f32 * ROW + q as f32 * DIVIDER;

        HEADER + PAD - self.scroll + room
    }

    /// The place among the rows of the row a point `y` below the window's
    /// top falls on; none in a divider.
    #[must_use]
    pub fn index_at(&self, vault: &Vault, y: f32) -> Option<usize> {
        let dividers = self.dividers(vault);
        let count = self.rows(vault).len();
        let index = (0..count).find(|n| {
            let top = self.top_among(&dividers, *n);
            (top..top + ROW).contains(&y)
        });

        index.filter(|_| y >= HEADER)
    }

    /// The divider a point `y` falls in, by its place among `dividers`, and
    /// whether `y` is in its upper half.
    fn divider_at(&self, dividers: &[Divider], y: f32) -> Option<(usize, bool)> {
        let found = (0..dividers.len()).find_map(|q| {
            let top = self.divider_top(dividers, q);
            let is_in = (top..top + DIVIDER).contains(&y) && y >= HEADER;
            is_in.then_some((q, y < top + 0.5 * DIVIDER))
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

        // In a divider: the end of the run above it, or the start of the
        // run below it.
        let divided = self
            .divider_at(&self.dividers(vault), point.1)
            .filter(|_| landing.is_none() && point.0 < self.width())
            .map(|(q, is_upper)| {
                let divider = self.dividers(vault).swap_remove(q);
                if is_upper {
                    divider.upper
                } else {
                    divider.lower
                }
            });

        landing.or(divided).filter(|landing| {
            let onto = match landing {
                Landing::Into(path) | Landing::Beside { path, .. } => path,
                Landing::First { folder, .. } => folder,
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
        Button::in_bar(MORE, WIDTH - 9.0 - Button::SIZE.0, 0.0, HEADER)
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
        let dividers = self.dividers_of(&rows);
        for (n, row) in rows.iter().enumerate() {
            let top = self.top_among(&dividers, n);
            if top + ROW > HEADER && top < height {
                items.extend(self.row_items(ui, row, top, self.hovered == Some(n)));
            }
        }
        for (q, divider) in dividers.iter().enumerate() {
            let middle = self.divider_top(&dividers, q) + 0.5 * DIVIDER;
            if middle > HEADER && middle < height {
                let left = divider_left(divider.depth) + LEAD;
                items.push(ui::fill(
                    (left, middle - 0.5),
                    (WIDTH - PAD - 8.0 - left, 1.0),
                    BORDER,
                ));
            }
        }
        items.extend(self.dragging_items(ui, vault, &rows, &dividers));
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
    fn dragging_items(
        &self,
        ui: &mut Ui,
        vault: &Vault,
        rows: &[Row],
        dividers: &[Divider],
    ) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(dragging) = &self.dragging {
            let accent = crate::note::CARET;
            let index_of = |path: &Path| rows.iter().position(|row| row.node.path == path);
            let landing = self.landing(vault, &dragging.path, dragging.point);
            // Let go in a divider, the line is drawn in the half it is in.
            let in_divider = self
                .divider_at(dividers, dragging.point.1)
                .filter(|_| landing.is_some() && self.index_at(vault, dragging.point.1).is_none());
            match landing {
                _ if in_divider.is_some() => {
                    if let Some((q, is_upper)) = in_divider {
                        let top = self.divider_top(dividers, q);
                        let y = top + if is_upper { 2.0 } else { DIVIDER - 2.0 };
                        let left = divider_left(dividers[q].depth);
                        items.push(ui::fill((left, y - 1.0), (WIDTH - PAD - left, 2.0), accent));
                    }
                }
                Some(Landing::Into(folder)) => {
                    if let Some(n) = index_of(&folder) {
                        let top = self.top_among(dividers, n);
                        items.push(ui::fill((PAD, top), (WIDTH - 2.0 * PAD, ROW), ACTIVE));
                        items.extend(self.row_items(ui, &rows[n], top, false));
                    }
                }
                Some(Landing::Beside { path, is_below }) => {
                    if let Some(n) = index_of(&path) {
                        let top = self.top_among(dividers, n) + if is_below { ROW } else { 0.0 };
                        #[allow(clippy::cast_precision_loss, reason = "folders nest a few deep")]
                        let left = PAD + 8.0 + rows[n].depth as f32 * INDENT;
                        items.push(ui::fill(
                            (left, top - 1.0),
                            (WIDTH - PAD - left, 2.0),
                            accent,
                        ));
                    }
                }
                Some(Landing::First { .. }) | None => {}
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

/// Where a divider's rule begins, for siblings `depth` deep.
fn divider_left(depth: usize) -> f32 {
    #[allow(clippy::cast_precision_loss, reason = "folders nest a few deep")]
    let left = PAD + 8.0 + depth as f32 * INDENT;

    left
}

/// The dividers among `rows`: in every folder shown that holds a chapter or
/// a Part, one before its first, between the front matter and the body, and
/// one after its last, between the body and the appendices, each drawn
/// whether or not the run on its far side has a name yet.
fn dividers_among(rows: &[Row]) -> Vec<Divider> {
    use beresta::project::roles::{Division, Role};
    // The rows of each folder's names, in the order shown.
    let mut folders: Vec<(&Path, Vec<usize>)> = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let parent = row.node.path.parent().unwrap_or(Path::new(""));
        match folders.iter_mut().find(|(folder, _)| *folder == parent) {
            Some((_, siblings)) => siblings.push(n),
            None => folders.push((parent, vec![n])),
        }
    }
    let mut dividers = Vec::new();
    for (folder, siblings) in &folders {
        let names: Vec<&str> = siblings
            .iter()
            .map(|n| rows[*n].node.name.as_str())
            .collect();
        let role_of = |n: usize| {
            let name = rows[n].node.name.as_str();
            Division::of(name.strip_suffix(".md").unwrap_or(name), &names).role
        };
        let roles: Vec<Role> = siblings.iter().map(|n| role_of(*n)).collect();
        let of_role = |wanted: fn(Role) -> bool| {
            siblings
                .iter()
                .zip(&roles)
                .filter(move |(_, role)| wanted(**role))
                .map(|(n, _)| *n)
        };
        let body: Vec<usize> = of_role(|role| matches!(role, Role::Chapter | Role::Part)).collect();
        let first_body = body.first().copied();
        let last_body = body.last().copied();
        if let (Some(first), Some(last)) = (first_body, last_body) {
            let depth = rows[first].depth;
            let beside = |n: usize, is_below: bool| Landing::Beside {
                path: rows[n].node.path.clone(),
                is_below,
            };
            let lead = |role: Role| Landing::First {
                folder: folder.to_path_buf(),
                role,
            };
            let last_front = of_role(|role| role == Role::FrontMatter).next_back();
            let first_appendix = of_role(|role| role == Role::Appendix).next();
            dividers.push(Divider {
                at: first,
                depth,
                upper: last_front.map_or_else(|| lead(Role::FrontMatter), |n| beside(n, true)),
                lower: beside(first, false),
            });
            // After the last of the body and all it holds that is open.
            let end = (last + 1..rows.len())
                .find(|n| rows[*n].depth <= depth)
                .unwrap_or(rows.len());
            dividers.push(Divider {
                at: end,
                depth,
                upper: beside(last, true),
                lower: first_appendix.map_or_else(|| lead(Role::Appendix), |n| beside(n, false)),
            });
        }
    }
    // Where two stand before the same row, the deeper folder's is first.
    dividers.sort_by_key(|divider| (divider.at, std::cmp::Reverse(divider.depth)));

    dividers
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
        // Dragged, the forty chapters stand between two dividers.
        sidebar.dragging = Some(dragging());
        sidebar.scroll_by(&vault, 10_000.0, 400.0);
        let most = most + 2.0 * DIVIDER;
        assert!((sidebar.scroll - most).abs() < 1e-3);
        sidebar.scroll_by(&vault, -20_000.0, 400.0);
        assert!(sidebar.scroll.abs() < 1e-3);
    }

    /// A row dragged, as far as the rows' layout cares.
    fn dragging() -> Dragging {
        Dragging {
            path: PathBuf::new(),
            point: (0.0, 0.0),
            shown: String::new(),
        }
    }

    #[test]
    fn the_dividers_between_the_runs_show_only_while_a_row_is_dragged() {
        let root = vault_of(&["i. Preface.md", "1. One.md", "2. Two.md", "a. Notes.md"]);
        let vault = Vault::read(root.path());
        let mut sidebar = Sidebar::default();
        let mut ui = Ui::new();
        let lines = |sidebar: &Sidebar, ui: &mut Ui| {
            // A divider is drawn as a rule one point high across the rows.
            let items = sidebar.items(ui, &vault, 600.0, false);
            items
                .iter()
                .filter(|item| matches!(item, Item::Fill { size, .. } if (size.1 - 1.0).abs() < 1e-3 && size.0 < WIDTH - 1.0))
                .count()
        };

        assert_eq!(sidebar.dividers(&vault), []);
        let at_rest = lines(&sidebar, &mut ui);
        assert!((sidebar.row_top(&vault, 1) - (HEADER + PAD + ROW)).abs() < 1e-3);

        sidebar.dragging = Some(dragging());
        assert_eq!(sidebar.dividers(&vault).len(), 2);
        assert_eq!(lines(&sidebar, &mut ui), at_rest + 2);
        assert!((sidebar.row_top(&vault, 1) - (HEADER + PAD + ROW + DIVIDER)).abs() < 1e-3);
    }
}
