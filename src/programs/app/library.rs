//! The library, browsed: its works found by words, tags, shelf, and group,
//! listed on the desk, with the shelves, the groups, and the tags among
//! what is found in the sidebar beside them. A work opens to be read, or is
//! cited in the note the library was opened over.

use std::collections::{HashMap, HashSet};

use beresta::document::layout::pages::Item;
use beresta::document::layout::units::Color;
use beresta::document::render::screen::PAPER;
use beresta::library::{Library, LibraryError, Query, Shelf, Work};

use crate::sidebar::{HEADER, WIDTH};
use crate::ui::{self, ACTIVE, BORDER, FAINT, HOVER, LabelLook, MUTED, TEXT, Ui};
use crate::workspace::FieldChange;

/// The widest the list of works runs.
const COLUMN: f32 = 760.0;
/// The least room either side of the list.
const MARGIN: f32 = 36.0;
/// The room above the search field, below the desk's top.
const FIELD_TOP: f32 = 24.0;
/// The search field's height.
const FIELD: f32 = 32.0;
/// The height of the line of filters under the field.
const FILTERS: f32 = 34.0;
/// The height of a work's row.
const ROW: f32 = 50.0;
/// The room the year takes at the left of a row.
const YEAR: f32 = 52.0;
/// The height of a row of the sidebar.
const SIDE_ROW: f32 = 24.0;
/// The height of a heading of the sidebar.
const SIDE_HEADING: f32 = 30.0;
/// The room at the left and right of the sidebar's rows.
const SIDE_INSET: f32 = 14.0;
/// The most tags the sidebar lists.
const MOST_TAGS: usize = 40;
/// The size of small text: the year, the authors, the counts.
const SMALL: f32 = 12.0;
/// The color of what is quieter still: the tags, and a work whose file is
/// not on this device.
const QUIET: Color = ui::color(0xae, 0xa7, 0x9e);
/// The name a new group is given until it is named.
const NEW_GROUP: &str = "New Group";

/// A row of the sidebar that can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideRow {
    /// A shelf: every work, the books, or the articles.
    Shelf(Shelf),
    /// A group, by its name.
    Group(String),
    /// The row that makes a new group.
    NewGroup,
    /// A tag among the works found.
    Tag(String),
}

/// A filter shown under the field, which a press takes away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    /// The shelf, when it is not every work.
    Shelf,
    /// The group.
    Group,
    /// A tag.
    Tag(String),
}

/// What the pointer can be over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The search field.
    Field,
    /// A work found, by its place in the list.
    Work(usize),
    /// A filter under the field.
    Filter(Filter),
    /// A row of the sidebar.
    Side(SideRow),
}

/// What a library item of a context menu does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryOffer {
    /// Opens the work to read.
    Open(String),
    /// Cites the work in the note.
    Cite(String),
    /// Copies the work's citation, `[@handle]`.
    CopyKey(String),
    /// Puts the work in the group.
    AddTo(String, String),
    /// Makes a new group holding the work.
    NewGroupWith(String),
    /// Takes the work out of the group.
    RemoveFrom(String, String),
    /// Starts naming the group anew.
    RenameGroup(String),
    /// Deletes the group, keeping its works.
    DeleteGroup(String),
}

/// A group being named in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Naming {
    /// The group's name now.
    pub group: String,
    /// The name written so far.
    pub text: String,
}

/// A line of the sidebar.
enum SideLine {
    /// A heading over the rows below it.
    Heading(&'static str),
    /// A row, its text, and a count beside it.
    Row(SideRow, String, Option<usize>),
}

impl SideLine {
    const fn height(&self) -> f32 {
        match self {
            Self::Heading(_) => SIDE_HEADING,
            Self::Row(..) => SIDE_ROW,
        }
    }
}

/// The library as it is browsed.
pub struct LibraryView {
    /// The library.
    pub library: Library,
    /// The words sought.
    pub query: String,
    /// The shelf looked on.
    pub shelf: Shelf,
    /// The group looked in, if any.
    pub group: Option<String>,
    /// The tags every work found carries.
    pub tags: Vec<String>,
    /// The works found, by their places in the library.
    pub found: Vec<usize>,
    /// The work chosen by the arrow keys, by its place in `found`.
    pub selected: usize,
    /// How far down the list is scrolled.
    pub scroll: f32,
    /// How far down the sidebar is scrolled.
    pub side_scroll: f32,
    /// What the pointer is over.
    pub hovered: Option<Spot>,
    /// The group being named, if one is.
    pub naming: Option<Naming>,
    /// Whether the library is shown, in place of the note; kept while it is
    /// not, so that it comes back as it was left.
    pub is_shown: bool,
    /// The handles of the works whose files are on this device.
    here: HashSet<String>,
    /// Each work's place in the library, by its handle.
    places: HashMap<String, usize>,
    /// Where each filter under the field was drawn, from its left to its
    /// right.
    filter_spans: Vec<(Filter, f32, f32)>,
}

impl LibraryView {
    /// The library at `root`, every work found.
    ///
    /// # Errors
    ///
    /// The folder is not a library, or its files cannot be read.
    pub fn open(root: &std::path::Path) -> Result<Self, LibraryError> {
        let library = Library::open(root)?;
        let mut view = Self {
            library,
            query: String::new(),
            shelf: Shelf::All,
            group: None,
            tags: Vec::new(),
            found: Vec::new(),
            selected: 0,
            scroll: 0.0,
            side_scroll: 0.0,
            hovered: None,
            naming: None,
            is_shown: true,
            here: HashSet::new(),
            places: HashMap::new(),
            filter_spans: Vec::new(),
        };
        view.take_in();

        Ok(view)
    }

    /// Reads the library again, as its files changed, keeping what is
    /// sought.
    ///
    /// # Errors
    ///
    /// Its files cannot be read.
    pub fn reload(&mut self) -> Result<(), LibraryError> {
        self.library = Library::open(&self.library.root)?;
        self.take_in();

        Ok(())
    }

    /// Notes which works are here and where each is, and finds again.
    fn take_in(&mut self) {
        self.places = self
            .library
            .works
            .iter()
            .enumerate()
            .map(|(n, work)| (work.handle.clone(), n))
            .collect();
        self.here = self
            .library
            .works
            .iter()
            .filter(|work| self.library.path_of(work).is_some())
            .map(|work| work.handle.clone())
            .collect();
        let is_known = self
            .group
            .as_ref()
            .is_none_or(|name| self.library.groups.iter().any(|group| &group.name == name));
        if !is_known {
            self.group = None;
        }
        self.find();
    }

    /// Finds the works again for what is sought.
    pub fn find(&mut self) {
        let query = Query {
            text: self.query.clone(),
            tags: self.tags.clone(),
            shelf: self.shelf,
            group: self.group.clone(),
        };
        self.found = self
            .library
            .find(&query)
            .into_iter()
            .filter_map(|work| self.places.get(&work.handle).copied())
            .collect();
        self.selected = 0;
        self.scroll = 0.0;
    }

    /// The works found.
    #[must_use]
    pub fn works(&self) -> Vec<&Work> {
        self.found
            .iter()
            .filter_map(|n| self.library.works.get(*n))
            .collect()
    }

    /// The work found at `n` in the list.
    #[must_use]
    pub fn work_at(&self, n: usize) -> Option<&Work> {
        self.found.get(n).and_then(|n| self.library.works.get(*n))
    }

    /// The work chosen.
    #[must_use]
    pub fn chosen(&self) -> Option<&Work> {
        self.work_at(self.selected)
    }

    /// Whether the file of `work` is on this device.
    #[must_use]
    pub fn is_here(&self, work: &Work) -> bool {
        self.here.contains(&work.handle)
    }

    /// Moves the chosen work by `step`, kept within those found, and
    /// scrolls it into a list `height` tall.
    pub fn step(&mut self, step: isize, height: f32) {
        let last = self.found.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(step).min(last);
        let room = (height - list_top(0.0)).max(ROW);
        #[allow(clippy::cast_precision_loss, reason = "a library has few works")]
        let top = self.selected as f32 * ROW;
        self.scroll = self.scroll.clamp((top + ROW - room).max(0.0), top);
    }

    /// Changes the words sought, or the name being written, by `change`.
    pub fn edit(&mut self, change: &FieldChange) {
        if let Some(naming) = self.naming.as_mut() {
            change.apply(&mut naming.text);
        } else {
            change.apply(&mut self.query);
            self.find();
        }
    }

    /// Looks on `shelf`, in no group.
    pub fn choose_shelf(&mut self, chosen: Shelf) {
        self.shelf = chosen;
        self.group = None;
        self.find();
    }

    /// Looks in the group `name`, on every shelf; choosing the group looked
    /// in already leaves it.
    pub fn choose_group(&mut self, name: &str) {
        self.group = if self.group.as_deref() == Some(name) {
            None
        } else {
            Some(name.to_owned())
        };
        self.shelf = Shelf::All;
        self.find();
    }

    /// Asks for `tag` too, or no longer when it is asked for.
    pub fn toggle_tag(&mut self, tag: &str) {
        if self.tags.iter().any(|each| each == tag) {
            self.tags.retain(|each| each != tag);
        } else {
            self.tags.push(tag.to_owned());
        }
        self.find();
    }

    /// Takes `filter` away.
    pub fn remove(&mut self, filter: &Filter) {
        match filter {
            Filter::Shelf => self.shelf = Shelf::All,
            Filter::Group => self.group = None,
            Filter::Tag(tag) => self.tags.retain(|each| each != tag),
        }
        self.find();
    }

    /// Makes a new group holding the works `handles`, its name to be
    /// written.
    ///
    /// # Errors
    ///
    /// The groups cannot be written.
    pub fn new_group(&mut self, handles: &[String]) -> Result<(), LibraryError> {
        let taken: HashSet<&str> = self
            .library
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        // One more name than there are groups is enough for one to be free.
        let name = (1..=taken.len() + 1)
            .map(|n| {
                if n == 1 {
                    NEW_GROUP.to_owned()
                } else {
                    format!("{NEW_GROUP} {n}")
                }
            })
            .find(|name| !taken.contains(name.as_str()))
            .unwrap_or_else(|| NEW_GROUP.to_owned());
        self.library.make_group(&name, handles)?;
        self.naming = Some(Naming {
            group: name.clone(),
            text: name,
        });

        Ok(())
    }

    /// Starts writing a new name for the group `name`.
    pub fn start_naming(&mut self, name: &str) {
        self.naming = Some(Naming {
            group: name.to_owned(),
            text: name.to_owned(),
        });
    }

    /// Gives the group being named the name written; an empty name, or the
    /// name it has, leaves it as it was.
    ///
    /// # Errors
    ///
    /// Another group has the name, or the groups cannot be written.
    pub fn commit_naming(&mut self) -> Result<(), LibraryError> {
        let renamed = match self.naming.take() {
            Some(naming) if !naming.text.trim().is_empty() && naming.text != naming.group => {
                let name = naming.text.trim();
                self.library.rename_group(&naming.group, name).map(|()| {
                    if self.group.as_deref() == Some(naming.group.as_str()) {
                        self.group = Some(name.to_owned());
                    }
                })
            }
            _ => Ok(()),
        };

        renamed
    }

    /// Does what `offer` asks of the groups; the others are the
    /// workspace's.
    ///
    /// # Errors
    ///
    /// The groups cannot be written, or name no such group.
    pub fn take_group_offer(&mut self, offer: &LibraryOffer) -> Result<(), LibraryError> {
        let taken = match offer {
            LibraryOffer::AddTo(group, handle) => self
                .library
                .add_to_group(group, std::slice::from_ref(handle)),
            LibraryOffer::NewGroupWith(handle) => self.new_group(std::slice::from_ref(handle)),
            LibraryOffer::RemoveFrom(group, handle) => self
                .library
                .remove_from_group(group, std::slice::from_ref(handle)),
            LibraryOffer::RenameGroup(group) => {
                self.start_naming(group);
                Ok(())
            }
            LibraryOffer::DeleteGroup(group) => {
                let deleted = self.library.delete_group(group);
                if self.group.as_deref() == Some(group.as_str()) {
                    self.group = None;
                }
                deleted
            }
            LibraryOffer::Open(_) | LibraryOffer::Cite(_) | LibraryOffer::CopyKey(_) => Ok(()),
        };
        self.find();

        taken
    }

    /// The menu a right press on the work `handle` offers, citing it when
    /// `can_cite`.
    #[must_use]
    pub fn work_offers(&self, handle: &str, can_cite: bool) -> Vec<(String, Option<LibraryOffer>)> {
        let mut offers = vec![(
            "Open".to_owned(),
            Some(LibraryOffer::Open(handle.to_owned())),
        )];
        if can_cite {
            offers.push((
                "Cite in Note".to_owned(),
                Some(LibraryOffer::Cite(handle.to_owned())),
            ));
        }
        offers.push((
            "Copy Citation".to_owned(),
            Some(LibraryOffer::CopyKey(handle.to_owned())),
        ));
        for group in &self.library.groups {
            let is_in = group.works.iter().any(|each| each == handle);
            let offer = if is_in {
                (
                    format!("Remove from {}", group.name),
                    LibraryOffer::RemoveFrom(group.name.clone(), handle.to_owned()),
                )
            } else {
                (
                    format!("Add to {}", group.name),
                    LibraryOffer::AddTo(group.name.clone(), handle.to_owned()),
                )
            };
            offers.push((offer.0, Some(offer.1)));
        }
        offers.push((
            "New Group with Work".to_owned(),
            Some(LibraryOffer::NewGroupWith(handle.to_owned())),
        ));

        offers
    }

    /// The menu a right press on the group `name` offers.
    #[must_use]
    pub fn group_offers(name: &str) -> Vec<(String, Option<LibraryOffer>)> {
        vec![
            (
                "Rename Group".to_owned(),
                Some(LibraryOffer::RenameGroup(name.to_owned())),
            ),
            (
                "Delete Group".to_owned(),
                Some(LibraryOffer::DeleteGroup(name.to_owned())),
            ),
        ]
    }

    /// The lines of the sidebar: the shelves, the groups, and the tags
    /// among the works found.
    fn side_lines(&self) -> Vec<SideLine> {
        let books = self
            .library
            .works
            .iter()
            .filter(|work| work.is_book())
            .count();
        let all = self.library.works.len();
        let mut lines = vec![
            SideLine::Heading("Library"),
            SideLine::Row(
                SideRow::Shelf(Shelf::All),
                "All Works".to_owned(),
                Some(all),
            ),
            SideLine::Row(
                SideRow::Shelf(Shelf::Books),
                "Books".to_owned(),
                Some(books),
            ),
            SideLine::Row(
                SideRow::Shelf(Shelf::Articles),
                "Articles".to_owned(),
                Some(all - books),
            ),
            SideLine::Heading("Groups"),
        ];
        lines.extend(self.library.groups.iter().map(|group| {
            SideLine::Row(
                SideRow::Group(group.name.clone()),
                group.name.clone(),
                Some(group.works.len()),
            )
        }));
        lines.push(SideLine::Row(
            SideRow::NewGroup,
            "New Group".to_owned(),
            None,
        ));
        let tags = Library::tags_among(&self.works());
        if !tags.is_empty() {
            lines.push(SideLine::Heading("Tags"));
        }
        // The tags asked for stay listed, however few carry them.
        let asked = self.tags.iter().map(|tag| (tag.clone(), None));
        let among = tags
            .into_iter()
            .filter(|(tag, _)| !self.tags.contains(tag))
            .take(MOST_TAGS)
            .map(|(tag, count)| (tag, Some(count)));
        lines.extend(asked.chain(among).map(|(tag, count)| {
            let shown = count.or(Some(self.found.len()));
            SideLine::Row(SideRow::Tag(tag.clone()), tag, shown)
        }));

        lines
    }

    /// Whether `row` is what is looked in or asked for.
    fn is_chosen(&self, row: &SideRow) -> bool {
        match row {
            SideRow::Shelf(each) => self.group.is_none() && self.shelf == *each,
            SideRow::Group(name) => self.group.as_deref() == Some(name.as_str()),
            SideRow::NewGroup => false,
            SideRow::Tag(tag) => self.tags.contains(tag),
        }
    }

    /// The row of the sidebar at height `y` of the window.
    #[must_use]
    pub fn side_row_at(&self, y: f32) -> Option<SideRow> {
        let mut top = HEADER + 6.0 - self.side_scroll;
        let mut found = None;
        for line in self.side_lines() {
            let height = line.height();
            if let SideLine::Row(row, ..) = &line
                && y >= top
                && y < top + height
                && y >= HEADER
            {
                found = Some(row.clone());
            }
            top += height;
        }

        found
    }

    /// What is at `point` of the desk `desk`, its left, top, width, and
    /// height, or of the sidebar when `point` is left of the desk.
    #[must_use]
    pub fn spot_at(&self, point: (f32, f32), desk: (f32, f32, f32, f32)) -> Option<Spot> {
        let (left, top, _, height) = desk;
        let (column_left, column_width) = column(desk);
        let in_column = point.0 >= column_left && point.0 < column_left + column_width;
        let field_top = top + FIELD_TOP;
        let filters_top = field_top + FIELD;
        let rows_top = list_top(top);
        let spot = if point.0 < left {
            self.side_row_at(point.1).map(Spot::Side)
        } else if !in_column || point.1 < field_top || point.1 >= top + height {
            None
        } else if point.1 < filters_top {
            Some(Spot::Field)
        } else if point.1 < rows_top {
            self.filter_spans
                .iter()
                .find(|(_, from, to)| point.0 >= *from && point.0 < *to)
                .map(|(filter, ..)| Spot::Filter(filter.clone()))
        } else {
            let place = (point.1 - rows_top + self.scroll) / ROW;
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the point is below the top of the list"
            )]
            let n = place as usize;
            (n < self.found.len()).then_some(Spot::Work(n))
        };

        spot
    }

    /// Scrolls the list by `amount` on a desk `height` tall.
    pub fn scroll_by(&mut self, amount: f32, height: f32) {
        #[allow(clippy::cast_precision_loss, reason = "a library has few works")]
        let total = self.found.len() as f32 * ROW;
        let most = (total - (height - list_top(0.0)) + ROW).max(0.0);
        self.scroll = (self.scroll + amount).clamp(0.0, most);
    }

    /// Scrolls the sidebar by `amount` in a window `height` tall.
    pub fn scroll_side_by(&mut self, amount: f32, height: f32) {
        let total: f32 = self.side_lines().iter().map(SideLine::height).sum();
        let most = (HEADER + 6.0 + total - height + SIDE_ROW).max(0.0);
        self.side_scroll = (self.side_scroll + amount).clamp(0.0, most);
    }

    /// What is drawn on the desk `desk`, with the caret in the field while
    /// `is_focused`.
    pub fn desk_items(
        &mut self,
        ui: &mut Ui,
        desk: (f32, f32, f32, f32),
        is_focused: bool,
    ) -> Vec<Item> {
        let (left, top, width, height) = desk;
        let (column_left, column_width) = column(desk);
        let mut items = vec![ui::fill((left, top), (width, height), PAPER)];
        let list_begins = list_top(top);
        let first = (self.scroll / ROW).floor().max(0.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the scroll is not negative"
        )]
        let first_shown = first as usize;
        for n in first_shown..self.found.len() {
            #[allow(clippy::cast_precision_loss, reason = "a library has few works")]
            let row_top = list_begins + n as f32 * ROW - self.scroll;
            if let Some(work) = self.work_at(n).filter(|_| row_top < top + height) {
                items.extend(self.row_items(ui, (n, work), row_top, (column_left, column_width)));
            }
        }
        if self.found.is_empty() {
            let look = LabelLook::PLAIN.in_color(MUTED);
            let text = "No works match";
            let shown = ui.width(text, look);
            let at = (
                column_left + 0.5 * (column_width - shown),
                list_begins + 40.0,
            );
            items.extend(ui.label(text, look, at, column_width));
        }
        // The field and the filters are drawn over the rows scrolled under
        // them.
        items.push(ui::fill((left, top), (width, list_begins - top), PAPER));
        items.extend(self.field_items(ui, (column_left, column_width), top, is_focused));
        items.extend(self.filter_items(ui, (column_left, column_width), top + FIELD_TOP + FIELD));

        items
    }

    fn field_items(
        &self,
        ui: &mut Ui,
        (column_left, column_width): (f32, f32),
        top: f32,
        is_focused: bool,
    ) -> Vec<Item> {
        let field_top = top + FIELD_TOP;
        let look = LabelLook {
            size: 14.0,
            ..LabelLook::PLAIN
        };
        let mut items = vec![
            ui::fill(
                (column_left - 1.0, field_top - 1.0),
                (column_width + 2.0, FIELD + 2.0),
                BORDER,
            ),
            ui::fill((column_left, field_top), (column_width, FIELD), FAINT),
        ];
        let baseline = ui::baseline_in(field_top, FIELD, look);
        let room = column_width - 24.0;
        if self.query.is_empty() {
            items.extend(ui.label(
                "Search the library",
                look.in_color(MUTED),
                (column_left + 12.0, baseline),
                room,
            ));
        } else {
            items.extend(ui.label(&self.query, look, (column_left + 12.0, baseline), room));
        }
        if is_focused && self.naming.is_none() {
            let typed = ui.width(&self.query, look).min(room);
            items.push(ui::fill(
                (column_left + 12.0 + typed + 1.0, field_top + 7.0),
                (1.5, FIELD - 14.0),
                crate::note::CARET,
            ));
        }

        items
    }

    /// The filters under the field, each with a mark that takes it away,
    /// and the count of works found at the right.
    fn filter_items(
        &mut self,
        ui: &mut Ui,
        (column_left, column_width): (f32, f32),
        top: f32,
    ) -> Vec<Item> {
        let look = LabelLook {
            size: SMALL,
            ..LabelLook::PLAIN
        };
        let mut filters = Vec::new();
        match self.shelf {
            Shelf::All => {}
            Shelf::Books => filters.push((Filter::Shelf, "Books".to_owned())),
            Shelf::Articles => filters.push((Filter::Shelf, "Articles".to_owned())),
        }
        if let Some(group) = &self.group {
            filters.push((Filter::Group, group.clone()));
        }
        filters.extend(
            self.tags
                .iter()
                .map(|tag| (Filter::Tag(tag.clone()), tag.clone())),
        );
        let mut items = Vec::new();
        let mut x = column_left;
        let chip_top = top + 7.0;
        let chip_height = FILTERS - 12.0;
        self.filter_spans.clear();
        for (filter, text) in filters {
            let shown = format!("{text}  ×");
            let chip_width = ui.width(&shown, look) + 16.0;
            let is_hovered = self.hovered == Some(Spot::Filter(filter.clone()));
            let ground = if is_hovered { ACTIVE } else { HOVER };
            items.push(ui::fill((x, chip_top), (chip_width, chip_height), ground));
            let baseline = ui::baseline_in(chip_top, chip_height, look);
            items.extend(ui.label(&shown, look, (x + 8.0, baseline), chip_width));
            self.filter_spans.push((filter, x, x + chip_width));
            x += chip_width + 6.0;
        }
        let count = match self.found.len() {
            1 => "1 work".to_owned(),
            n => format!("{n} works"),
        };
        let quiet = look.in_color(MUTED);
        let count_width = ui.width(&count, quiet);
        let baseline = ui::baseline_in(chip_top, chip_height, quiet);
        items.extend(ui.label(
            &count,
            quiet,
            (column_left + column_width - count_width, baseline),
            count_width + 1.0,
        ));

        items
    }

    /// A work's row: the year in the margin, the title, and under it the
    /// authors and where it appeared, with its tags at the right.
    fn row_items(
        &self,
        ui: &mut Ui,
        (n, work): (usize, &Work),
        top: f32,
        (column_left, column_width): (f32, f32),
    ) -> Vec<Item> {
        let mut items = Vec::new();
        let ground = if n == self.selected {
            Some(ACTIVE)
        } else if self.hovered == Some(Spot::Work(n)) {
            Some(HOVER)
        } else {
            None
        };
        if let Some(ground) = ground {
            items.push(ui::fill(
                (column_left - 8.0, top + 2.0),
                (column_width + 16.0, ROW - 4.0),
                ground,
            ));
        }
        let is_here = self.is_here(work);
        let title_look = LabelLook {
            size: 13.5,
            ..LabelLook::PLAIN.in_color(if is_here { TEXT } else { QUIET })
        };
        let small = LabelLook {
            size: SMALL,
            ..LabelLook::PLAIN.in_color(if is_here { MUTED } else { QUIET })
        };
        let line_1 = top + 20.0;
        let line_2 = top + 37.0;
        let text_left = column_left + YEAR;
        let room = column_width - YEAR;
        if let Some(year) = &work.year {
            items.extend(ui.label(year, small, (column_left, line_1), YEAR - 8.0));
        }
        items.extend(ui.label(&work.title, title_look, (text_left, line_1), room));
        let tags = work.tags.join("  ");
        let tag_look = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(QUIET)
        };
        let tags_width = ui.width(&tags, tag_look).min(0.4 * room);
        let mut byline = work.authors.clone();
        if let Some(publication) = &work.publication {
            byline.push_str(" · ");
            byline.push_str(publication);
        }
        let byline_room = (room - tags_width - 16.0).max(0.0);
        items.extend(ui.label(&byline, small, (text_left, line_2), byline_room));
        items.extend(ui.label(
            &tags,
            tag_look,
            (text_left + room - tags_width, line_2),
            tags_width,
        ));

        items
    }

    /// What is drawn in the sidebar below its header, in a window `height`
    /// tall, with the caret in a name being written while `is_focused`.
    pub fn side_items(&self, ui: &mut Ui, height: f32, is_focused: bool) -> Vec<Item> {
        let mut items = vec![ui::fill(
            (0.0, HEADER),
            (WIDTH - 1.0, height - HEADER),
            ui::CHROME,
        )];
        let mut top = HEADER + 6.0 - self.side_scroll;
        let row_width = WIDTH - 1.0 - 2.0 * SIDE_INSET;
        for line in self.side_lines() {
            let line_height = line.height();
            if top + line_height > HEADER && top < height {
                match &line {
                    SideLine::Heading(text) => {
                        let look = LabelLook {
                            size: 11.0,
                            ..LabelLook::PLAIN.in_color(MUTED).at_weight(600)
                        };
                        let baseline = top + line_height - 8.0;
                        items.extend(ui.label(text, look, (SIDE_INSET, baseline), row_width));
                    }
                    SideLine::Row(row, text, count) => {
                        items.extend(self.side_row_items(ui, (row, text, *count), top, is_focused));
                    }
                }
            }
            top += line_height;
        }

        items
    }

    fn side_row_items(
        &self,
        ui: &mut Ui,
        (row, text, count): (&SideRow, &str, Option<usize>),
        top: f32,
        is_focused: bool,
    ) -> Vec<Item> {
        let mut items = Vec::new();
        let row_width = WIDTH - 1.0 - 2.0 * SIDE_INSET;
        let fill_left = SIDE_INSET - 6.0;
        let fill_width = row_width + 12.0;
        let is_hovered = self.hovered.as_ref() == Some(&Spot::Side(row.clone()));
        if self.is_chosen(row) {
            items.push(ui::fill((fill_left, top), (fill_width, SIDE_ROW), ACTIVE));
        } else if is_hovered {
            items.push(ui::fill((fill_left, top), (fill_width, SIDE_ROW), HOVER));
        }
        let naming = self
            .naming
            .as_ref()
            .filter(|naming| *row == SideRow::Group(naming.group.clone()));
        let look = if *row == SideRow::NewGroup {
            LabelLook::PLAIN.in_color(MUTED)
        } else {
            LabelLook::PLAIN
        };
        let baseline = ui::baseline_in(top, SIDE_ROW, look);
        if let Some(naming) = naming {
            items.push(ui::fill(
                (fill_left - 1.0, top - 1.0),
                (fill_width + 2.0, SIDE_ROW + 2.0),
                BORDER,
            ));
            items.push(ui::fill((fill_left, top), (fill_width, SIDE_ROW), PAPER));
            items.extend(ui.label(&naming.text, look, (SIDE_INSET, baseline), row_width));
            if is_focused {
                let typed = ui.width(&naming.text, look).min(row_width);
                items.push(ui::fill(
                    (SIDE_INSET + typed + 1.0, top + 5.0),
                    (1.5, SIDE_ROW - 10.0),
                    crate::note::CARET,
                ));
            }
        } else {
            let shown = if *row == SideRow::NewGroup {
                format!("+  {text}")
            } else {
                text.to_owned()
            };
            let count_text = count.map_or_else(String::new, |count| count.to_string());
            let small = LabelLook {
                size: SMALL,
                ..LabelLook::PLAIN.in_color(MUTED)
            };
            let count_width = ui.width(&count_text, small);
            items.extend(ui.label(
                &shown,
                look,
                (SIDE_INSET, baseline),
                row_width - count_width - 8.0,
            ));
            items.extend(ui.label(
                &count_text,
                small,
                (SIDE_INSET + row_width - count_width, baseline),
                count_width + 1.0,
            ));
        }

        items
    }
}

/// The list's left edge and width on the desk `desk`.
fn column((left, _, width, _): (f32, f32, f32, f32)) -> (f32, f32) {
    let column_width = (width - 2.0 * MARGIN).clamp(0.0, COLUMN);

    (left + 0.5 * (width - column_width), column_width)
}

/// Where the list of works begins on a desk whose top is `top`.
fn list_top(top: f32) -> f32 {
    top + FIELD_TOP + FIELD + FILTERS
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A library of three works, two of them books, in a folder of its own.
    pub fn library_of_three() -> tempfile::TempDir {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let root = folder.path();
        std::fs::create_dir_all(root.join(".beresta")).expect("made");
        std::fs::write(
            root.join(".beresta/library.toml"),
            "[names]\npattern = \"{year}_{authors}_{title}\"\n",
        )
        .expect("written");
        std::fs::write(
            root.join("+library.toml"),
            "[[papers]]\nhandle = \"page-1993\"\nfile = \"page.pdf\"\nyear = 1993\n\
             title = \"Information in Black Hole Radiation\"\nauthors = \"Don N. Page\"\n\
             kind = \"article\"\ntags = [\"page-curve\", \"entropy\"]\n\n\
             [[papers]]\nhandle = \"dirac-1930\"\nyear = 1930\n\
             title = \"The Principles of Quantum Mechanics\"\nauthors = \"P. A. M. Dirac\"\n\
             kind = \"book\"\ntags = [\"quantum\"]\n\n\
             [[papers]]\nhandle = \"zee-2010\"\nyear = 2010\n\
             title = \"Quantum Field Theory in a Nutshell\"\nauthors = \"A. Zee\"\n\
             kind = \"book\"\ntags = [\"quantum\", \"entropy\"]\n",
        )
        .expect("written");
        std::fs::write(
            root.join("+vocabulary.toml"),
            "[kinds]\narticle = \"a paper\"\nbook = \"a book\"\n\n[tags]\n\
             page-curve = \"x\"\nentropy = \"x\"\nquantum = \"x\"\n",
        )
        .expect("written");
        std::fs::write(root.join("page.pdf"), "%PDF").expect("written");

        folder
    }

    fn handles(view: &LibraryView) -> Vec<&str> {
        view.works()
            .iter()
            .map(|work| work.handle.as_str())
            .collect()
    }

    #[test]
    fn works_are_found_by_words_shelf_and_tags_and_each_filter_comes_away() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        assert_eq!(handles(&view), ["dirac-1930", "page-1993", "zee-2010"]);
        view.edit(&FieldChange::Type("quantum".to_owned()));
        assert_eq!(handles(&view), ["dirac-1930", "zee-2010"]);
        view.choose_shelf(Shelf::Books);
        view.toggle_tag("entropy");
        assert_eq!(handles(&view), ["zee-2010"]);
        view.remove(&Filter::Tag("entropy".to_owned()));
        assert_eq!(handles(&view), ["dirac-1930", "zee-2010"]);
        view.remove(&Filter::Shelf);
        view.edit(&FieldChange::Backspace);
        assert_eq!(view.query, "quantu");
        assert!(!view.is_here(view.work_at(1).expect("zee")));
        let page = view.library.work("page-1993").expect("page");
        assert!(view.is_here(page));
    }

    #[test]
    fn a_group_is_made_named_chosen_and_deleted_and_its_works_stay() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        view.new_group(&["zee-2010".to_owned()]).expect("made");
        assert_eq!(
            view.naming.as_ref().map(|naming| naming.text.as_str()),
            Some(NEW_GROUP)
        );
        view.naming.as_mut().expect("naming").text = "Reading now".to_owned();
        view.commit_naming().expect("named");
        view.choose_group("Reading now");
        assert_eq!(handles(&view), ["zee-2010"]);
        view.choose_group("Reading now");
        assert_eq!((view.group.as_deref(), view.found.len()), (None, 3));
        view.choose_group("Reading now");
        view.take_group_offer(&LibraryOffer::AddTo(
            "Reading now".to_owned(),
            "page-1993".to_owned(),
        ))
        .expect("added");
        assert_eq!(handles(&view), ["page-1993", "zee-2010"]);
        view.new_group(&[]).expect("made");
        assert_eq!(
            view.naming.as_ref().map(|naming| naming.group.as_str()),
            Some(NEW_GROUP)
        );
        view.commit_naming().expect("kept");
        view.new_group(&[]).expect("made");
        assert_eq!(
            view.naming.as_ref().map(|naming| naming.group.as_str()),
            Some("New Group 2")
        );
        view.take_group_offer(&LibraryOffer::DeleteGroup("Reading now".to_owned()))
            .expect("deleted");
        assert_eq!(view.group, None);
        assert_eq!(view.found.len(), 3);
        let again = LibraryView::open(folder.path()).expect("opens again");
        let names: Vec<&str> = again
            .library
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        assert_eq!(names, [NEW_GROUP, "New Group 2"]);
        assert!(folder.path().join("page.pdf").is_file());
    }

    #[test]
    fn the_sidebar_lists_shelves_groups_and_the_tags_among_what_is_found() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        view.toggle_tag("page-curve");
        let rows: Vec<String> = view
            .side_lines()
            .into_iter()
            .filter_map(|line| match line {
                SideLine::Row(_, text, count) => Some(format!("{text} {count:?}")),
                SideLine::Heading(_) => None,
            })
            .collect();
        assert_eq!(
            rows,
            [
                "All Works Some(3)",
                "Books Some(2)",
                "Articles Some(1)",
                "New Group None",
                "page-curve Some(1)",
                "entropy Some(1)",
            ]
        );
        // The heading over the shelves, then the first shelf.
        assert_eq!(
            view.side_row_at(HEADER + 6.0 + SIDE_HEADING + 1.0),
            Some(SideRow::Shelf(Shelf::All))
        );
        assert_eq!(view.side_row_at(HEADER + 7.0), None);
        assert!(view.is_chosen(&SideRow::Shelf(Shelf::All)));
        assert!(view.is_chosen(&SideRow::Tag("page-curve".to_owned())));
    }

    #[test]
    fn a_press_finds_the_field_a_filter_or_a_work() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        view.choose_shelf(Shelf::Books);
        let desk = (270.0, 40.0, 900.0, 700.0);
        let mut ui = Ui::new();
        let _ = view.desk_items(&mut ui, desk, true);
        let (column_left, _) = column(desk);
        let rows_top = list_top(40.0);
        assert_eq!(
            view.spot_at((column_left + 5.0, 40.0 + FIELD_TOP + 2.0), desk),
            Some(Spot::Field)
        );
        assert_eq!(
            view.spot_at((column_left + 5.0, rows_top - 10.0), desk),
            Some(Spot::Filter(Filter::Shelf))
        );
        assert_eq!(
            view.spot_at((column_left + 5.0, rows_top + ROW + 1.0), desk),
            Some(Spot::Work(1))
        );
        assert_eq!(
            view.spot_at((column_left + 5.0, rows_top + 2.0 * ROW + 1.0), desk),
            None
        );
        assert_eq!(
            view.spot_at((column_left - 20.0, rows_top + 1.0), desk),
            None
        );
        view.scroll = ROW;
        assert_eq!(
            view.spot_at((column_left + 5.0, rows_top + 1.0), desk),
            Some(Spot::Work(1))
        );
    }

    /// The texts of `items`, in the order they are drawn.
    fn texts(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Text { run, .. } => Some(run.text.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_group_being_named_shows_its_name_as_written() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        view.new_group(&[]).expect("made");
        view.edit(&FieldChange::Type(" of Note".to_owned()));
        let mut ui = Ui::new();
        let shown = texts(&view.side_items(&mut ui, 800.0, true));
        assert!(shown.contains(&"New Group of Note".to_owned()), "{shown:?}");
        assert!(!shown.contains(&NEW_GROUP.to_owned()), "{shown:?}");
        let listed = texts(&view.desk_items(&mut ui, (270.0, 40.0, 900.0, 700.0), true));
        assert!(listed.contains(&"Quantum Field Theory in a Nutshell".to_owned()));
        assert!(listed.contains(&"3 works".to_owned()));
    }

    #[test]
    fn the_arrows_keep_the_chosen_work_in_sight() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        let height = list_top(0.0) + ROW;
        view.step(1, height);
        assert_eq!(view.selected, 1);
        assert!((view.scroll - ROW).abs() < 0.01);
        view.step(5, height);
        assert_eq!(view.selected, 2);
        view.step(-2, height);
        assert_eq!(view.selected, 0);
        assert!(view.scroll.abs() < 0.01);
    }

    #[test]
    fn a_work_offers_its_groups_and_citing_only_over_a_note() {
        let folder = library_of_three();
        let mut view = LibraryView::open(folder.path()).expect("opens");
        view.library
            .make_group("Reading", &["page-1993".to_owned()])
            .expect("made");
        let texts = |offers: Vec<(String, Option<LibraryOffer>)>| -> Vec<String> {
            offers.into_iter().map(|(text, _)| text).collect()
        };
        assert_eq!(
            texts(view.work_offers("page-1993", true)),
            [
                "Open",
                "Cite in Note",
                "Copy Citation",
                "Remove from Reading",
                "New Group with Work"
            ]
        );
        assert_eq!(
            texts(view.work_offers("zee-2010", false)),
            [
                "Open",
                "Copy Citation",
                "Add to Reading",
                "New Group with Work"
            ]
        );
    }
}
