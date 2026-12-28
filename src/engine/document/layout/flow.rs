//! The flow: the document's blocks set as slices, which `paginate` fills
//! into pages. A heading's slices keep with the slice after them, so no
//! heading ends a page; a figure and its caption are one float.
//!
//! Math is set by the math typesetter in the profile's math font; a
//! command it cannot read is shown as written and reported.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::document::layout::fonts::{FontBook, FontId};
use crate::document::layout::kept::{Kept, MathKey};
use crate::document::layout::pages::{GlyphRun, Item, Leads, Page, Written};
use crate::document::layout::paginate::{Area, Footnote, FootnoteRule, Heads, Slice, paginate};
use crate::document::layout::style::{
    Align, FontChoice, PageNumbers, RuleStyle, RunningHeads, Style,
};
use crate::document::layout::text::{Piece, SetLine, Setter, TextLook};
use crate::document::layout::typography::smart_punctuation;
use crate::document::layout::units::Color;
use crate::document::math::layout::{MathBox, MathItem, MathSettings, Typesetter};
use crate::document::model::{
    Block, BlockKind, CitationStyle, DocumentNote, Inline, InlineKind, Text, lone_image,
};
use crate::document::tex::parse::parse;
use crate::document::tex::passes::apply_row_gap;
use crate::issues::Issue;
use crate::project::images::Image;
use crate::project::roles::{Role, title_of};
use crate::project::{Author, Document, Entry, EntryKind};

/// The gap between a reference's label and its text, in ems: LaTeX's
/// `\labelsep`. The editor's list of references keeps the same gap.
pub(crate) const LABEL_GAP: f32 = 0.5;

/// The math font beresta carries, which sets the math when none a profile
/// names is on the device.
pub const CARRIED_MATH: &str = "NewComputerModern Math";

/// The math font `style` asks for, or else the one beresta carries, with
/// the issue of it missing: a font a profile names may be on one device and
/// not another, macOS carrying STIX Two Math and iPadOS not, and the math is
/// then set in the carried one rather than shown as written.
fn math_font(style: &Style, book: &mut FontBook) -> (Option<FontId>, Option<Issue>) {
    let asked = book.resolve(&style.math.font);
    let carried = FontChoice {
        families: vec![CARRIED_MATH.to_owned()],
        ..style.math.font.clone()
    };
    let found = asked.or_else(|| book.resolve(&carried));
    let said = if found.is_none() {
        "no math font in this stack is installed, so math is shown as written".to_owned()
    } else {
        format!("no math font in this stack is installed here, so math is set in {CARRIED_MATH}")
    };
    let missing = asked
        .is_none()
        .then(|| Issue::new(style.math.font.families.join(", "), said));

    (found, missing)
}

/// Where a block is set: its left edge and its width.
#[derive(Clone, Copy)]
struct Frame {
    left: f32,
    width: f32,
}

/// Lays out a document as pages.
pub struct Flow<'a> {
    style: &'a Style,
    setter: Setter<'a>,
    document: &'a Document,
    text: &'a Text,
    slices: Vec<Slice>,
    pending_space: f32,
    /// Footnotes no line carries to the foot of a page, set at the end.
    footnotes: Vec<(String, Vec<Inline>)>,
    /// Footnotes cited where the document's numbering does not look, which
    /// follow every footnote it numbered.
    unnumbered: Vec<String>,
    /// The works cited so far, in the order they were first cited, for
    /// the list of references.
    cited: Vec<String>,
    /// The footnote definitions of the note being set, by label.
    definitions: HashMap<String, Vec<Inline>>,
    /// The numbers of the footnotes set at the foot of a page.
    footnotes_set: HashSet<usize>,
    /// Whether a figure is being set: its caption's footnotes go to the end,
    /// since a figure may move away from the page that cites them.
    in_figure: bool,
    math_font: Option<FontId>,
    /// The note being set, as the writer knows it, for issues found in it.
    origin: String,
    /// Problems found while setting, such as a figure whose image is missing.
    pub issues: Vec<Issue>,
    /// The number the first page takes: 1, or a later one for part of a
    /// document set as it falls in the whole.
    first_page: usize,
    /// Whether the authors are still to be set under the first title, as
    /// they are when the document has no title page of its own.
    byline_pending: bool,
}

impl<'a> Flow<'a> {
    /// A flow of `document` in `style`, with fonts from `book`, and what
    /// was set from them before in `kept`.
    #[must_use]
    pub fn new(
        style: &'a Style,
        book: &'a mut FontBook,
        kept: &'a mut Kept,
        document: &'a Document,
        text: &'a Text,
    ) -> Self {
        let (math_font, missing) = math_font(style, book);
        let issues = missing.into_iter().collect();

        Self {
            style,
            setter: Setter {
                book,
                kept,
                hyphenates: style.text.hyphenates,
            },
            document,
            text,
            slices: Vec::new(),
            pending_space: 0.0,
            footnotes: Vec::new(),
            unnumbered: Vec::new(),
            cited: Vec::new(),
            definitions: HashMap::new(),
            footnotes_set: HashSet::new(),
            in_figure: false,
            math_font,
            origin: String::new(),
            issues,
            first_page: 1,
            byline_pending: false,
        }
    }

    /// Numbers the pages from `first_page`, as part of a document set as
    /// it falls in the whole begins on that page.
    #[must_use]
    pub fn starting_at(mut self, first_page: usize) -> Self {
        self.first_page = first_page.max(1);

        self
    }

    fn body(&self) -> Frame {
        let [_, _, left, right] = self.style.page.margins;

        Frame {
            left,
            width: self.style.page.size.0 - left - right,
        }
    }

    /// The first text column; the paginator moves slices into the others.
    fn column(&self) -> Frame {
        let page = &self.style.page;
        let body = self.body();
        #[allow(clippy::cast_precision_loss, reason = "a page has few columns")]
        let count = page.columns as f32;

        Frame {
            left: body.left,
            width: (body.width - (count - 1.0) * page.column_gap) / count,
        }
    }

    /// The pages of `entries`, the project's contents or a part of them,
    /// with the document's title when `has_title_page`: on a page of its own
    /// where the profile gives titles pages, else at the head of the first
    /// page, unless the first note opens with its own title. Without a title
    /// page, the authors are set under the first title.
    #[must_use]
    pub fn pages(mut self, entries: &[Entry], has_title_page: bool) -> (Vec<Page>, Vec<Issue>) {
        if let Some(cover) = self.document.info.cover.as_ref().filter(|_| has_title_page) {
            let page = self.cover_page(cover);
            self.slices.push(Slice::TitlePage(page));
        }
        if has_title_page && self.style.page.title_pages {
            self.title_page();
        } else {
            self.byline_pending = true;
            if has_title_page && !self.opens_with_title() {
                let title = self.document.title();
                self.heading_text(&title, 1);
                self.set_byline(self.column());
            }
        }
        self.entries(entries, false);
        self.footnote_section();
        self.references_section();
        let pages = self.paginate();

        (pages, self.issues)
    }

    // ========================================================================
    // Divisions
    // ========================================================================

    /// One block of `note` set alone, `width` wide, as the editor shows
    /// it: what it draws, placed from its top-left corner at the origin,
    /// and its height, which takes in the space the page would leave above
    /// and below it. A figure is set where it was written, not floated, and
    /// the footnotes the block cites are left for the reader to set.
    pub fn block_alone(
        &mut self,
        block: &Block,
        note: &DocumentNote,
        directory: &Path,
        width: f32,
    ) -> (Vec<Item>, f32) {
        self.origin = note.place.relative.display().to_string();
        let frame = Frame { left: 0.0, width };
        self.block(block, note, directory, frame, false);
        let mut items = Vec::new();
        let mut y = 0.0;
        for slice in self.slices.drain(..) {
            let (above, below, height, drawn) = match slice {
                Slice::Content {
                    space_before,
                    height,
                    items,
                    ..
                } => (space_before, 0.0, height, items),
                Slice::Float {
                    space,
                    height,
                    items,
                    ..
                } => (space, space, height, items),
                // Pages and sections mean nothing to a block shown alone.
                Slice::Section { .. } | Slice::Mark(_) | Slice::TitlePage(_) | Slice::PageBreak => {
                    (0.0, 0.0, 0.0, Vec::new())
                }
            };
            y += above;
            items.extend(drawn.into_iter().map(|item| item.moved_down(y)));
            y += height + below;
        }
        y += std::mem::take(&mut self.pending_space);
        self.footnotes.clear();
        self.unnumbered.clear();

        (items, y)
    }

    /// The cover's page: its art alone, or its design over its image.
    fn cover_page(&mut self, cover: &crate::project::Cover) -> Vec<Item> {
        let directory = self.document.project.root.join(&self.document.base);
        let root = self.document.project.root.clone();
        let mut found = |name: &str, key: &str| {
            let image =
                crate::project::images::find_image(name, &directory, &root).and_then(|path| {
                    crate::project::images::image_size(&path).map(|size| (path, size))
                });
            if image.is_none() {
                self.issues.push(Issue::new(
                    crate::files::DOCUMENT_FILE,
                    format!("cover.{key}: no image named {name} was found"),
                ));
            }
            image
        };
        let art = cover.art.as_deref().and_then(|name| found(name, "art"));
        let image = cover.image.as_deref().and_then(|name| found(name, "image"));
        let mut items: Vec<Item> = art
            .iter()
            .chain(image.iter().filter(|_| art.is_none()))
            .map(|(path, size)| self.filling(path, *size))
            .collect();
        if art.is_none() {
            let color = cover.color.as_deref().and_then(|written| {
                let color = Color::parse(written);
                if color.is_none() {
                    self.issues.push(Issue::new(
                        crate::files::DOCUMENT_FILE,
                        format!("cover.color: {written} is not a color such as \"#1a3a5c\""),
                    ));
                }
                color
            });
            let design = cover.design.as_deref().unwrap_or("classic");
            let designed = match design {
                "classic" => Some(self.centered_page(&self.title_lines(color), 0.3, None)),
                "band" => Some(self.band_cover(color)),
                "low" => Some(self.low_cover(color)),
                _ => None,
            };
            if designed.is_none() {
                self.issues.push(Issue::new(
                    crate::files::DOCUMENT_FILE,
                    format!(
                        "cover.design: {design} is not a design; there are classic, band, and low"
                    ),
                ));
            }
            items.extend(designed.unwrap_or_default());
        }

        items
    }

    /// An image `size` big at `path`, as large as the page holds it, keeping
    /// its proportions, and centered: art drawn at the page's proportions
    /// fills it.
    fn filling(&self, path: &Path, size: (f32, f32)) -> Item {
        let page = self.style.page.size;
        let scale = (page.0 / size.0).min(page.1 / size.1);
        let drawn = (scale * size.0, scale * size.1);

        Item::Image {
            path: path.to_path_buf(),
            origin: (0.5 * (page.0 - drawn.0), 0.5 * (page.1 - drawn.1)),
            size: drawn,
        }
    }

    /// The title, the subtitle, and the authors, as lines each with the size
    /// it is spaced by, in the headings' color or `color`.
    fn title_lines(&self, color: Option<Color>) -> Vec<(Vec<Piece>, f32)> {
        let info = &self.document.info;
        let headings = &self.style.headings;
        let look = |size: f32, font: &FontChoice| TextLook {
            font: font.clone(),
            size,
            color: color.unwrap_or(headings.color),
            rise: 0.0,
            link: None,
        };
        let title = self.document.title();
        let mut lines = vec![(
            words(&title, &look(headings.title_size, &headings.font)),
            headings.title_size,
        )];
        if let Some(subtitle) = &info.subtitle {
            let size = 0.5 * headings.title_size;
            lines.push((words(subtitle, &look(size, &headings.font)), size));
        }
        let name_look = look(1.2 * self.style.text.size, &self.style.text.font);
        let affiliation_look = look(self.style.text.size, &self.style.text.font.italic());
        for line in byline(&info.authors, &name_look, &affiliation_look) {
            lines.push((line, name_look.size));
        }

        lines
    }

    /// The band design: a band of the headings' color across the page, a
    /// fifth of the way down, the title and subtitle set within it in the
    /// paper's color, or `color`, and the authors below it.
    fn band_cover(&mut self, color: Option<Color>) -> Vec<Item> {
        let page = self.style.page.size;
        let band_color = self.style.headings.color;
        let titles = 1 + usize::from(self.document.info.subtitle.is_some());
        let mut lines = self.title_lines(Some(color.unwrap_or(Color::WHITE)));
        lines.truncate(titles);
        let names: Vec<(Vec<Piece>, f32)> = self.title_lines(None).split_off(titles);
        let (top, height) = (0.2 * page.1, 0.28 * page.1);
        let mut items = vec![Item::Fill {
            origin: (0.0, top),
            size: (page.0, height),
            color: band_color,
        }];
        items.extend(self.centered_page(&lines, 0.29, None));
        items.extend(self.centered_page(&names, 0.56, None));

        items
    }

    /// The low design: the title flush left in the lower part of the page,
    /// a rule above it, the subtitle and the authors after it.
    fn low_cover(&mut self, color: Option<Color>) -> Vec<Item> {
        let frame = self.body();
        let lines = self.title_lines(color);
        let rule = RuleStyle {
            width: 1.5,
            color: color.unwrap_or(self.style.headings.color),
        };
        let mut y = 0.58 * self.style.page.size.1;
        let mut items = vec![Item::Rule {
            from: (frame.left, y),
            to: (frame.left + frame.width, y),
            style: rule,
        }];
        y += 0.5 * lines.first().map_or(0.0, |(_, size)| *size);
        for (pieces, size) in &lines {
            for line in self.setter.set(pieces, frame.width, 0.0, Align::Left) {
                y += line.ascent;
                items.extend(line_items(line, frame.left, y));
                y += 0.6 * size;
            }
            y += 0.6 * size;
        }

        items
    }

    fn title_page(&mut self) {
        let lines = self.title_lines(None);
        let page = self.centered_page(&lines, 0.3, None);
        self.slices.push(Slice::TitlePage(page));
    }

    /// Whether the first note opens with a title of its own, a heading of
    /// the first level, which the authors are set under.
    fn opens_with_title(&self) -> bool {
        self.text.notes.first().is_some_and(|note| {
            note.note.blocks.first().is_some_and(|block| {
                matches!(block.kind, BlockKind::Heading { level, .. }
                    if usize::from(level) + note.place.heading_offset == 1)
            })
        })
    }

    /// The authors and their affiliations, set in `frame` aligned as titles
    /// are, if they are still to be set.
    fn set_byline(&mut self, frame: Frame) {
        let document = self.document;
        if std::mem::take(&mut self.byline_pending) && !document.info.authors.is_empty() {
            let name_look = self.body_look();
            let affiliation_look = TextLook {
                font: name_look.font.italic(),
                size: 0.9 * name_look.size,
                ..name_look.clone()
            };
            let align = self.style.headings.levels[0].align;
            let line_height = self.style.text.line_height;
            for line in byline(&document.info.authors, &name_look, &affiliation_look) {
                self.lines(&line, frame, 0.0, align, line_height, true);
            }
            self.space(self.style.headings.space_after);
        }
    }

    /// Items of lines centered across the page, each with the size it is
    /// spaced by, the first `from_top` of the way down, with `rule` under
    /// the first, as wide as its last line.
    fn centered_page(
        &mut self,
        lines: &[(Vec<Piece>, f32)],
        from_top: f32,
        rule: Option<RuleStyle>,
    ) -> Vec<Item> {
        let frame = self.body();
        let mut y = from_top * self.style.page.size.1;
        let mut items = Vec::new();

        for (position, (pieces, size)) in lines.iter().enumerate() {
            for line in self.setter.set(pieces, frame.width, 0.0, Align::Center) {
                y += line.ascent;
                // A centered line's width runs to its right end, so its
                // text starts as far from the left as it ends from the right.
                let span = (frame.width - line.width, line.width);
                items.extend(line_items(line, frame.left, y));
                y += 0.6 * size;
                if let (0, Some(rule)) = (position, rule) {
                    let rule_y = y - 0.3 * size + 0.3 * self.style.headings.space_after;
                    items.push(Item::Rule {
                        from: (frame.left + span.0, rule_y),
                        to: (frame.left + span.1, rule_y),
                        style: rule,
                    });
                }
            }
            y += 0.6 * size;
        }

        items
    }

    fn entries(&mut self, entries: &[Entry], is_inside_chapter: bool) {
        for entry in entries {
            match &entry.kind {
                EntryKind::Directory(children) => {
                    let title = title_of(&entry.name);
                    let opens_page = match entry.division.role {
                        Role::Part => Some((title.to_owned(), self.style.headings.part_size)),
                        // The chapter's number is its place in the whole book;
                        // its page shows the title alone, as the reference does.
                        Role::Chapter if !is_inside_chapter => {
                            Some((title.to_owned(), self.style.headings.levels[0].size))
                        }
                        Role::Appendix => {
                            let letter = entry
                                .division
                                .letter
                                .map(|letter| letter.to_ascii_uppercase());
                            let label = letter.map_or_else(
                                || title.to_owned(),
                                |letter| format!("Appendix {letter}  {title}"),
                            );
                            Some((label, self.style.headings.levels[0].size))
                        }
                        _ => None,
                    };
                    match opens_page {
                        Some((label, size)) if self.style.page.title_pages => {
                            let look = TextLook {
                                font: self.style.headings.font.clone(),
                                size,
                                color: self.style.headings.color,
                                rise: 0.0,
                                link: None,
                            };
                            let rule = self.style.headings.rule;
                            let page =
                                self.centered_page(&[(words(&label, &look), size)], 0.4, rule);
                            self.slices.push(Slice::TitlePage(page));
                            // The chapter begins for the running heads.
                            if entry.division.role != Role::Part {
                                self.slices.push(Slice::Section {
                                    level: 1,
                                    heading: 0,
                                    title: label,
                                    written: None,
                                });
                            }
                        }
                        Some((label, _)) => self.heading_text(&label, 1),
                        None if entry.division.role == Role::Chapter => self.heading_text(title, 2),
                        None => {}
                    }
                    let inside = is_inside_chapter
                        || matches!(entry.division.role, Role::Chapter | Role::Appendix);
                    self.entries(children, inside);
                }
                EntryKind::Note => {
                    let found = self
                        .text
                        .notes
                        .iter()
                        .find(|note| note.place.relative == entry.relative);
                    if let Some(note) = found {
                        self.note(note);
                    }
                }
            }
        }
    }

    fn note(&mut self, note: &DocumentNote) {
        if note.place.appendix.is_some() && entry_is_appendix(&note.place.relative) {
            self.slices.push(Slice::PageBreak);
            self.pending_space = 0.0;
        }
        self.origin = note.place.relative.display().to_string();
        let directory = note.place.relative.parent().unwrap_or(Path::new(""));
        let note_directory = self.document.project.root.join(directory);
        let frame = self.column();
        let indents_after_heading = self.style.text.indent_after_heading;
        let mut indents_next = false;
        let definitions: Vec<(String, Vec<Inline>)> = note
            .note
            .blocks
            .iter()
            .filter_map(|block| match &block.kind {
                BlockKind::Footnote { label, content } => Some((label.clone(), content.clone())),
                _ => None,
            })
            .collect();
        self.definitions = definitions.iter().cloned().collect();

        for block in &note.note.blocks {
            // Where each block was written, so a place on the pages leads
            // back to its note.
            self.slices.push(Slice::Mark(Written {
                note: note.place.relative.clone(),
                offset: block.span.start,
            }));
            self.block(block, note, &note_directory, frame, indents_next);
            indents_next = match block.kind {
                BlockKind::Paragraph { .. } => true,
                BlockKind::Heading { .. } => indents_after_heading,
                _ => false,
            };
        }
        // Footnotes no line carried, cited in a caption or not at all, are
        // set at the end of the document.
        for (label, content) in definitions {
            let number = self.footnote_number(&label);
            if !self.footnotes_set.contains(&number) {
                self.footnotes.push((label, content));
            }
        }
    }

    // ========================================================================
    // Blocks
    // ========================================================================

    fn block(
        &mut self,
        block: &Block,
        note: &DocumentNote,
        directory: &Path,
        frame: Frame,
        indent_first: bool,
    ) {
        let style = self.style;
        match &block.kind {
            BlockKind::Heading { level, content } => {
                let level = (usize::from(*level) + note.place.heading_offset).min(6);
                let number = note.numbers.headings.get(&block.span.start);
                let written = (note, block.span.start);
                self.note_heading(content, number.map(String::as_str), level, frame, written);
                if level == 1 {
                    self.set_byline(frame);
                }
            }
            BlockKind::Paragraph { content } if lone_image(content).is_some() => {
                let source = lone_image(content).unwrap_or_default();
                self.space(style.text.paragraph_spacing);
                self.image(source, None, directory, frame);
                self.space(style.text.paragraph_spacing);
            }
            BlockKind::Paragraph { content } => {
                let look = self.body_look();
                let pieces = self.pieces(content, &look);
                let indent = if indent_first {
                    style.text.paragraph_indent
                } else {
                    0.0
                };
                self.space(style.text.paragraph_spacing);
                self.lines(
                    &pieces,
                    frame,
                    indent,
                    style.text.align,
                    style.text.line_height,
                    false,
                );
                self.space(style.text.paragraph_spacing);
            }
            BlockKind::Equation { equations, .. } => {
                let label = note.numbers.equations.get(&block.span.start).cloned();
                self.equation(equations, label.as_deref(), frame);
            }
            BlockKind::DisplayMath { equations } => self.equation(equations, None, frame),
            BlockKind::Figure {
                image,
                caption,
                settings,
                ..
            } => {
                let label = note
                    .numbers
                    .figures
                    .get(&block.span.start)
                    .cloned()
                    .flatten();
                let width = settings.values.get("width").and_then(toml::Value::as_float);
                // A figure spanning the page is set across every column.
                let spans = self.style.page.columns > 1
                    && settings.values.get("span").and_then(toml::Value::as_str) == Some("page");
                let frame = if spans { self.body() } else { frame };
                let before = self.slices.len();
                self.figure(image, caption, label.as_deref(), width, directory, frame);
                // Only the float this figure made, if it made one.
                if let (true, Some(Slice::Float { spans: last, .. })) = (
                    spans,
                    self.slices.get_mut(before..).and_then(<[Slice]>::last_mut),
                ) {
                    *last = true;
                }
            }
            BlockKind::Directive {
                argument,
                body,
                name,
                ..
            } => self.directive(name, argument, body, note, directory, frame),
            BlockKind::List {
                ordered,
                start,
                items,
            } => self.list(*ordered, *start, items, note, directory, frame),
            BlockKind::Quote { blocks } => self.quote(blocks, note, directory, frame),
            BlockKind::Code { text, .. } => self.code(text, frame),
            BlockKind::Table {
                alignments,
                header,
                rows,
            } => self.table(alignments, header, rows, frame),
            BlockKind::Rule => self.thematic_break(frame),
            // Footnotes are set where they are cited, or at the end.
            BlockKind::Html { .. } | BlockKind::Footnote { .. } => {}
            BlockKind::Unclosed { text } => {
                let look = self.body_look();
                self.lines(
                    &words(text, &look),
                    frame,
                    0.0,
                    Align::Left,
                    style.text.line_height,
                    false,
                );
            }
        }
    }

    /// A heading of a note, after its number when it has one.
    fn note_heading(
        &mut self,
        content: &[Inline],
        number: Option<&str>,
        level: usize,
        frame: Frame,
        (note, offset): (&DocumentNote, usize),
    ) {
        let written = Written {
            note: note.place.relative.clone(),
            offset,
        };
        let mut pieces = Vec::new();
        let look = self.heading_look(level);
        if let Some(number) = number {
            pieces.extend(words(number.trim_end(), &look));
            pieces.push(Piece::Space);
        }
        let words = self.pieces(content, &look);
        // A level set in capitals keeps its number as numbered.
        if self.style.headings.levels[level - 1].is_uppercase {
            pieces.extend(words.into_iter().map(uppercase));
        } else {
            pieces.extend(words);
        }
        self.heading(&pieces, level, frame, Some(written));
    }

    /// A quotation: its blocks set beyond a rule at its left.
    fn quote(&mut self, blocks: &[Block], note: &DocumentNote, directory: &Path, frame: Frame) {
        let quotes = self.style.quotes;
        let inset = quotes.rule.width + quotes.indent;
        let inner = Frame {
            left: frame.left + inset,
            width: frame.width - inset,
        };
        let first = self.slices.len();
        for inner_block in blocks {
            self.block(inner_block, note, directory, inner, false);
        }
        self.rule_beside(first, frame.left + 0.5 * quotes.rule.width, quotes.rule);
    }

    /// A thematic break: a short rule across the middle of the text.
    fn thematic_break(&mut self, frame: Frame) {
        let style = self.style;
        let rule = style.headings.rule.unwrap_or(RuleStyle {
            width: 0.4,
            color: style.text.color,
        });
        self.space(style.text.size);
        self.push(
            0.0,
            vec![Item::Rule {
                from: (frame.left + 0.3 * frame.width, 0.0),
                to: (frame.left + 0.7 * frame.width, 0.0),
                style: rule,
            }],
            false,
        );
        self.space(style.text.size);
    }

    /// A directive of a kind layout has no setting for: its title in bold,
    /// its argument or else its name with a capital, "Abstract", then its
    /// body as blocks.
    fn directive(
        &mut self,
        name: &str,
        argument: &str,
        body: &str,
        note: &DocumentNote,
        directory: &Path,
        frame: Frame,
    ) {
        let style = self.style;
        let look = self.body_look();
        let title = if argument.is_empty() {
            let mut characters = name.chars();
            characters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(characters).collect()
            })
        } else {
            argument.to_owned()
        };
        let pieces = words(
            &title,
            &TextLook {
                font: look.font.bold(),
                ..look
            },
        );
        self.space(style.text.paragraph_spacing);
        self.lines(
            &pieces,
            frame,
            0.0,
            Align::Left,
            style.text.line_height,
            true,
        );
        for inner in crate::document::model::read_note(body).blocks {
            self.block(&inner, note, directory, frame, false);
        }
    }

    /// A list: each item's blocks indented, its marker hung to their left.
    fn list(
        &mut self,
        ordered: bool,
        start: u32,
        items: &[Vec<Block>],
        note: &DocumentNote,
        directory: &Path,
        frame: Frame,
    ) {
        let style = self.style;
        let indent = style.list_indent;
        let inner = Frame {
            left: frame.left + indent,
            width: frame.width - indent,
        };
        for (position, item) in items.iter().enumerate() {
            let marker = if ordered {
                format!("{}.", u32::try_from(position).unwrap_or(0) + start)
            } else {
                "•".to_owned()
            };
            self.space(style.list_spacing);
            let first_slice = self.slices.len();
            for inner_block in item {
                self.block(inner_block, note, directory, inner, false);
            }
            let look = self.body_look();
            self.mark(first_slice, &marker, frame.left, &look);
        }
    }

    fn heading_look(&self, level: usize) -> TextLook {
        let headings = &self.style.headings;

        let style = &headings.levels[level - 1];

        TextLook {
            font: style.font.clone(),
            size: style.size,
            color: headings.color,
            rise: 0.0,
            link: None,
        }
    }

    /// `look` in the accent color, as links and references are set.
    fn accent_look(&self, look: &TextLook) -> TextLook {
        TextLook {
            color: self.style.text.accent,
            ..look.clone()
        }
    }

    fn body_look(&self) -> TextLook {
        TextLook {
            font: self.style.text.font.clone(),
            size: self.style.text.size,
            color: self.style.text.color,
            rise: 0.0,
            link: None,
        }
    }

    fn heading_text(&mut self, text: &str, level: usize) {
        let look = self.heading_look(level);
        let frame = self.column();
        self.heading(&words(text, &look), level, frame, None);
    }

    fn heading(&mut self, pieces: &[Piece], level: usize, frame: Frame, written: Option<Written>) {
        let headings = &self.style.headings;
        self.space(headings.space_before);
        // The section's start lets the paginator keep its figures within it.
        let marker = self.slices.len();
        let title = pieces
            .iter()
            .filter_map(|piece| match piece {
                Piece::Text(text, _) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        self.slices.push(Slice::Section {
            level,
            heading: 0,
            title,
            written,
        });
        let align = headings.levels[level - 1].align;
        self.lines(pieces, frame, 0.0, align, headings.line_height, true);
        if let Some(rule) = headings.rule.filter(|_| level <= 2) {
            self.space(0.3 * headings.space_after);
            self.push(
                rule.width,
                vec![Item::Rule {
                    from: (frame.left, 0.5 * rule.width),
                    to: (frame.left + frame.width, 0.5 * rule.width),
                    style: rule,
                }],
                true,
            );
        }
        let count = self.slices.len() - marker - 1;
        if let Some(Slice::Section { heading, .. }) = self.slices.get_mut(marker) {
            *heading = count;
        }
        self.space(headings.space_after);
    }

    fn equation(&mut self, equations: &[String], label: Option<&str>, frame: Frame) {
        let style = self.style;
        let size = style.math.display_size;
        self.space(style.math.spacing);
        let number = label.map(|label| {
            let upright = TextLook {
                font: style.text.font.clone(),
                size: style.text.size,
                color: style.text.color,
                rise: 0.0,
                link: None,
            };
            self.setter
                .set(&words(label, &upright), frame.width, 0.0, Align::Left)
        });
        let number = number.and_then(|lines| lines.into_iter().next());
        let count = equations.len();

        for (position, tex) in equations.iter().enumerate() {
            let set = self.math(tex, size, true);
            let mut height = set.ascent + set.descent;
            let ascent = set.ascent;
            let axis = 0.25 * size;
            let x = match style.math.display_align {
                Align::Left => frame.left,
                _ => frame.left + 0.5 * (frame.width - set.width).max(0.0),
            };
            let right = x + set.width;
            let mut items = set.page_items(x, ascent);
            // The number goes beside the last equation, centered on its axis,
            // or on its own line below when the equation leaves it no room.
            if let (Some(line), true) = (number.as_ref(), position + 1 == count) {
                let number_x =
                    frame.left + frame.width - style.math.number_inset.max(0.0) - line.width;
                let baseline = if number_x - right >= size {
                    ascent - axis + 0.5 * (line.ascent - line.descent)
                } else {
                    height += line.ascent + line.descent;
                    height - line.descent
                };
                items.extend(line_items(line.clone(), number_x, baseline));
            }
            self.push(height, items, false);
            if position + 1 < count {
                self.space(0.5 * style.math.spacing);
            }
        }
        self.space(style.math.spacing);
    }

    /// TeX math set as a box at `size`, its errors reported against the note.
    fn math(&mut self, tex: &str, size: f32, is_display: bool) -> MathBox {
        let fonts = MathFonts {
            math: self.math_font,
        };
        let (set, errors) = set_math(&mut self.setter, self.style, fonts, tex, size, is_display);
        for error in errors {
            self.issues.push(Issue::new(self.origin.clone(), error));
        }

        set
    }

    /// Sets the image `image` names, found from `directory`, centered in
    /// `frame` at `width` of it, or the profile's figure width, and no
    /// taller than three quarters of the text.
    fn image(&mut self, image: &str, width: Option<f64>, directory: &Path, frame: Frame) {
        match self.text.images.get(image, directory).cloned() {
            Some(Image {
                path,
                size: dimensions,
            }) => {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "a figure's width is a small fraction"
                )]
                let fraction = width.map_or(self.style.figures.width, |width| width as f32);
                let text_height = self.style.page.size.1
                    - self.style.page.margins[0]
                    - self.style.page.margins[1];
                let aspect = dimensions.1 / dimensions.0;
                let mut figure_width = fraction * frame.width;
                if figure_width * aspect > 0.75 * text_height {
                    figure_width = 0.75 * text_height / aspect;
                }
                let height = figure_width * aspect;
                let left = frame.left + 0.5 * (frame.width - figure_width);
                self.push(
                    height,
                    vec![Item::Image {
                        path,
                        origin: (left, 0.0),
                        size: (figure_width, height),
                    }],
                    false,
                );
            }
            None => self
                .issues
                .push(Issue::new(image, "no image by this name was found")),
        }
    }

    fn figure(
        &mut self,
        image: &str,
        caption: &[Inline],
        label: Option<&str>,
        width: Option<f64>,
        directory: &Path,
        frame: Frame,
    ) {
        let style = &self.style.figures;
        // The figure is set as slices, then gathered into one float; the
        // space owed to what came before waits for the text after it.
        let owed = std::mem::take(&mut self.pending_space);
        self.in_figure = true;
        let first = self.slices.len();

        self.image(image, width, directory, frame);

        let look = TextLook {
            font: style.caption_font.clone(),
            size: style.caption_size,
            color: style.caption_color,
            rise: 0.0,
            link: None,
        };
        let mut pieces = Vec::new();
        if let Some(label) = label {
            let label_look = TextLook {
                font: if style.label_bold {
                    look.font.bold()
                } else {
                    look.font.clone()
                },
                ..look.clone()
            };
            pieces.extend(words(label.trim_end(), &label_look));
            pieces.push(Piece::Space);
        }
        pieces.extend(self.pieces(caption, &look));
        let caption_width = style.caption_width * frame.width;
        let caption_frame = Frame {
            left: frame.left + 0.5 * (frame.width - caption_width),
            width: caption_width,
        };
        let is_short = style.short_centered
            && self
                .setter
                .set(&pieces, caption_width, 0.0, Align::Left)
                .len()
                == 1;
        let caption_align = if is_short {
            Align::Center
        } else {
            style.caption_align
        };
        self.space(0.6 * look.size);
        self.lines(
            &pieces,
            caption_frame,
            0.0,
            caption_align,
            style.caption_line_height,
            false,
        );
        self.pending_space = owed;
        self.in_figure = false;
        self.gather_float(first, self.style.figures.spacing);
    }

    /// Gathers the slices from `first` on into one float, stacked as they
    /// would be set, with `space` above and below it.
    fn gather_float(&mut self, first: usize, space: f32) {
        let mut items = Vec::new();
        let mut height = 0.0;
        for (position, slice) in self.slices.drain(first..).enumerate() {
            if let Slice::Content {
                space_before,
                height: slice_height,
                items: slice_items,
                ..
            } = slice
            {
                if position > 0 {
                    height += space_before;
                }
                items.extend(slice_items.into_iter().map(|item| item.moved_down(height)));
                height += slice_height;
            }
        }
        if !items.is_empty() {
            self.slices.push(Slice::Float {
                space,
                height,
                items,
                spans: false,
            });
        }
    }

    fn code(&mut self, text: &str, frame: Frame) {
        let code = &self.style.code;
        let look = TextLook {
            font: code.font.clone(),
            size: code.block_size,
            color: self.style.text.color,
            rise: 0.0,
            link: None,
        };
        let line_height = code.block_line_height * look.size;
        let background = code.background;
        self.space(self.style.text.paragraph_spacing);
        for source_line in text.lines() {
            let runs = self.setter.shape(source_line, &look);
            let baseline = 0.75 * line_height;
            let mut items = vec![Item::Fill {
                origin: (frame.left, 0.0),
                size: (frame.width, line_height),
                color: background,
            }];
            let mut x = frame.left + 0.5 * look.size;
            for run in runs {
                let width = run.width();
                items.push(Item::Text {
                    origin: (x, baseline),
                    run,
                });
                x += width;
            }
            self.push(line_height, items, false);
        }
        self.space(self.style.text.paragraph_spacing);
    }

    fn table(
        &mut self,
        alignments: &[crate::document::model::Alignment],
        header: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        frame: Frame,
    ) {
        use crate::document::model::Alignment;

        let style = &self.style.tables;
        let columns = alignments.len().max(header.len()).max(1);
        let (pad_y, own_pad_x) = style.padding;
        let (rule, row_rule, spacing) = (style.rule, style.row_rule, style.spacing);
        let room_at = |pad_x: f32| (frame.width - 2.0 * pad_x * f32_of(columns)).max(0.0);
        // A table set at its own size whose columns cannot all hold their
        // longest word or formula is set again smaller, by as much as they
        // need, though never below the least size tables shrink to, its
        // cells' padding shrinking with it.
        let first = self.measure_table(header, rows, columns, style.size);
        let least: f32 = first.least.iter().sum();
        let measured = if least > room_at(own_pad_x) {
            let scale = (room_at(own_pad_x) / least).max(TABLE_LEAST_SCALE);
            self.measure_table(header, rows, columns, scale * style.size)
        } else {
            first
        };
        let pad_x = own_pad_x * measured.size / style.size;
        let widths = column_widths(&measured.least, &measured.most, room_at(pad_x));
        let widths: Vec<f32> = widths.iter().map(|width| width + 2.0 * pad_x).collect();
        let table_width: f32 = widths.iter().sum();
        let left = frame.left + 0.5 * (frame.width - table_width).max(0.0);

        self.space(spacing);
        self.push(rule.width, vec![horizontal(left, table_width, rule)], true);
        let count = measured.rows.len();
        for (position, (cells, is_header)) in measured.rows.into_iter().enumerate() {
            let mut items = Vec::new();
            let mut x = left;
            let mut set_cells = Vec::new();
            for (column, pieces) in cells.iter().enumerate().take(columns) {
                let align = match alignments.get(column) {
                    Some(Alignment::Center) => Align::Center,
                    Some(Alignment::Right) => Align::Right,
                    _ => Align::Left,
                };
                let inner = widths[column] - 2.0 * pad_x;
                let pieces = self.broken_words(pieces, inner);
                let lines = self.setter.set(&pieces, inner, 0.0, align);
                set_cells.push((x + pad_x, inner, lines));
                x += widths[column];
            }
            // Each line takes its height as a paragraph's line would, more
            // where its math stands taller, so no line reaches into the next
            // or the next row; and every cell's first baseline falls where
            // the row's lowest one does, so a row reads along one line.
            let line_height = self.style.text.line_height;
            let first_above = set_cells
                .iter()
                .filter_map(|(_, _, lines)| lines.first())
                .map(|line| line_box(line, line_height).1)
                .fold(0.0, f32::max);
            let mut height: f32 = 0.0;
            for (cell_x, inner, lines) in set_cells {
                let lead = lines
                    .first()
                    .map_or(0.0, |line| first_above - line_box(line, line_height).1);
                let mut y = pad_y + lead;
                for line in lines {
                    let (step, above) = line_box(&line, line_height);
                    // A line too long for its cell starts at its left, as the
                    // setter places it whatever its alignment, and is cut at
                    // its right.
                    let set = line_items(line, cell_x, y + above);
                    items.extend(cut_to(set, cell_x, cell_x + inner));
                    y += step;
                }
                height = height.max(y + pad_y);
            }
            let is_last = position + 1 == count;
            let under = if is_header || is_last { rule } else { row_rule };
            if under.width > 0.0 {
                items.push(horizontal(left, table_width, under).moved_down(height));
            }
            self.push(height, items, is_header);
        }
        self.space(spacing);
    }

    /// `pieces` with each word wider than `width` broken into parts that
    /// fit, a line apiece, after a hyphen where there is one, as a word too long for its table cell wraps
    /// rather than run past it.
    fn broken_words(&mut self, pieces: &[Piece], width: f32) -> Vec<Piece> {
        let mut broken = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Text(text, look) if self.text_width(text, look) > width => {
                    let mut part = String::new();
                    for character in text.chars() {
                        let longer = format!("{part}{character}");
                        if !part.is_empty() && self.text_width(&longer, look) > width {
                            // A part breaks after its last hyphen, when it
                            // has one, and otherwise where it is full.
                            let cut = part.rfind('-').map_or(part.len(), |at| at + 1);
                            let rest = part.split_off(cut);
                            broken.push(Piece::Text(
                                std::mem::replace(&mut part, rest),
                                look.clone(),
                            ));
                            broken.push(Piece::Break);
                        }
                        part.push(character);
                    }
                    broken.push(Piece::Text(part, look.clone()));
                }
                other => broken.push(other.clone()),
            }
        }

        broken
    }

    /// The least width a cell's `pieces` at `size` ask of their column:
    /// that of its widest run between spaces, a formula's whole, though a
    /// word asks no more than a few ems, as a longer one wraps.
    fn least_width(&mut self, pieces: &[Piece], size: f32) -> f32 {
        let mut widest: f32 = 0.0;
        let mut run = (0.0, false);
        for piece in pieces.iter().chain(std::iter::once(&Piece::Space)) {
            match piece {
                Piece::Text(text, look) => run.0 += self.text_width(text, look),
                Piece::Math(set, _) => run = (run.0 + set.width, true),
                Piece::Space | Piece::Break => {
                    let (width, has_math) = std::mem::take(&mut run);
                    let asked = if has_math {
                        width
                    } else {
                        width.min(TABLE_WORD_EMS * size)
                    };
                    widest = widest.max(asked);
                }
                Piece::Anchor(_) => {}
            }
        }

        widest
    }

    fn text_width(&mut self, text: &str, look: &TextLook) -> f32 {
        self.setter
            .shape(text, look)
            .iter()
            .map(GlyphRun::width)
            .sum()
    }

    /// The table's cells as pieces at `size`, the header's bold, with each
    /// column's least and most width: its longest formula or word, a word
    /// up to a few ems, and its longest cell set on one line, padding left
    /// out.
    fn measure_table(
        &mut self,
        header: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        columns: usize,
        size: f32,
    ) -> MeasuredTable {
        let look = TextLook {
            size,
            ..self.body_look()
        };
        let header_look = TextLook {
            font: look.font.bold(),
            ..look.clone()
        };
        let measured: Vec<(Vec<Vec<Piece>>, bool)> = std::iter::once((header, true))
            .chain(rows.iter().map(|row| (row.as_slice(), false)))
            .filter(|(cells, _)| !cells.is_empty())
            .map(|(cells, is_header)| {
                let cell_look = if is_header { &header_look } else { &look };
                let pieces = cells
                    .iter()
                    .map(|cell| self.pieces(cell, cell_look))
                    .collect();
                (pieces, is_header)
            })
            .collect();
        let mut least = vec![0.0_f32; columns];
        let mut most = vec![0.0_f32; columns];
        for (cells, _) in &measured {
            for (column, pieces) in cells.iter().enumerate().take(columns) {
                let widest =
                    |lines: Vec<SetLine>| lines.iter().map(|line| line.width).fold(0.0, f32::max);
                let narrowest = self.least_width(pieces, size);
                let one_line = widest(self.setter.set(pieces, f32::MAX, 0.0, Align::Left));
                least[column] = least[column].max(narrowest);
                most[column] = most[column].max(one_line);
            }
        }

        MeasuredTable {
            rows: measured,
            least,
            most,
            size,
        }
    }

    fn footnote_section(&mut self) {
        if !self.footnotes.is_empty() {
            self.heading_text("Notes", 2);
            let footnotes = std::mem::take(&mut self.footnotes);
            let look = TextLook {
                size: self.style.footnote_size,
                ..self.body_look()
            };
            let frame = self.column();
            for (label, content) in &footnotes {
                let number = self.footnote_number(label);
                let mut pieces = words(&format!("{number}."), &look);
                pieces.push(Piece::Space);
                pieces.extend(self.pieces(content, &look));
                self.space(0.3 * look.size);
                self.lines(
                    &pieces,
                    frame,
                    0.0,
                    self.style.text.align,
                    self.style.footnote_line_height,
                    false,
                );
            }
        }
    }

    /// The works the text cited, listed under the references heading: in
    /// the order of their numbers when citations are numbered, else by key.
    /// A key the bibliography does not hold is left out, as it was reported
    /// where it was cited.
    fn references_section(&mut self) {
        let mut cited = std::mem::take(&mut self.cited);
        match self.text.citation_style {
            CitationStyle::Numbered => cited.sort_by_key(|key| {
                self.text
                    .citation_numbers
                    .get(key)
                    .copied()
                    .unwrap_or(usize::MAX)
            }),
            CitationStyle::Key => cited.sort(),
        }
        let listed: Vec<(String, String)> =
            self.document
                .bibliography
                .as_ref()
                .map_or_else(Vec::new, |bibliography| {
                    cited
                        .iter()
                        .filter_map(|key| {
                            bibliography
                                .get(key)
                                .map(|work| (self.text.citation_label(key), work.describe()))
                        })
                        .collect()
                });

        if !listed.is_empty() {
            let heading = self
                .document
                .profile
                .setting("bibliography.references_heading_text")
                .and_then(toml::Value::as_str)
                .unwrap_or("References")
                .to_owned();
            self.heading_text(&heading, 2);
            let look = TextLook {
                size: self.style.footnote_size,
                ..self.body_look()
            };
            // As LaTeX sets a bibliography: each label right-aligned in a
            // column as wide as the widest, and every line of its entry
            // beginning beside that column, past a gap of half an em.
            let column = self.column();
            let widths: Vec<f32> = listed
                .iter()
                .map(|(label, _)| self.label_width(label, &look))
                .collect();
            let widest = widths.iter().copied().fold(0.0, f32::max);
            let hang = (widest + LABEL_GAP * look.size).min(column.width);
            let frame = Frame {
                left: column.left + hang,
                width: column.width - hang,
            };
            for ((label, description), width) in listed.iter().zip(widths) {
                self.space(0.3 * look.size);
                let first_slice = self.slices.len();
                self.lines(
                    &words(description, &look),
                    frame,
                    0.0,
                    self.style.text.align,
                    self.style.footnote_line_height,
                    false,
                );
                let at = column.left + (hang - LABEL_GAP * look.size - width).max(0.0);
                self.mark(first_slice, label, at, &look);
            }
        }
    }

    /// How wide `label` is set in `look`.
    fn label_width(&mut self, label: &str, look: &TextLook) -> f32 {
        let lines = self
            .setter
            .set(&words(label, look), f32::MAX, 0.0, Align::Left);

        lines.first().map_or(0.0, |line| line.width)
    }

    /// The number footnote `label` prints with, the document's.
    fn footnote_number(&mut self, label: &str) -> usize {
        let numbered = self.text.footnote_numbers.len();
        let known = self.text.footnote_numbers.get(label).copied();

        known.unwrap_or_else(|| {
            let position = self.unnumbered.iter().position(|mark| mark == label);
            let n = position.unwrap_or_else(|| {
                self.unnumbered.push(label.to_owned());
                self.unnumbered.len() - 1
            });
            numbered + n + 1
        })
    }

    /// The label of the footnote numbered `number`.
    fn footnote_label(&self, number: usize) -> Option<&String> {
        let numbered = self.text.footnote_numbers.len();
        let known = self
            .text
            .footnote_numbers
            .iter()
            .find(|(_, n)| **n == number)
            .map(|(label, _)| label);

        known.or_else(|| {
            number
                .checked_sub(numbered + 1)
                .and_then(|n| self.unnumbered.get(n))
        })
    }

    // ========================================================================
    // Inlines
    // ========================================================================

    /// The pieces of a citation of `keys`, each key's words leading to it.
    fn cite_pieces(&mut self, keys: &[String], look: &TextLook) -> Vec<Piece> {
        let accent = self.accent_look(look);
        let cited = words(&self.text.citation_text(keys), &accent);
        let n_words = cited
            .iter()
            .filter(|piece| matches!(piece, Piece::Text(..)))
            .count();
        // Each key's words lead to it when there are as many
        // words as keys, as in "[1, 2]"; otherwise all of them
        // lead to the first.
        let mut n = 0;
        let pieces: Vec<Piece> = cited
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text, look) => {
                    let key = if n_words == keys.len() {
                        keys.get(n)
                    } else {
                        keys.first()
                    };
                    n += 1;
                    Piece::Text(
                        text,
                        TextLook {
                            link: key.map(|key| Arc::new(Leads::Key(key.clone()))),
                            ..look
                        },
                    )
                }
                other => other,
            })
            .collect();
        for key in keys.iter().filter(|key| !key.contains(':')) {
            if !self.cited.contains(key) {
                self.cited.push(key.clone());
            }
        }

        pieces
    }

    fn pieces(&mut self, inlines: &[Inline], look: &TextLook) -> Vec<Piece> {
        let mut pieces = Vec::new();

        for inline in inlines {
            match &inline.kind {
                InlineKind::Text(text) => {
                    let before = match pieces.last() {
                        Some(Piece::Text(word, _)) => word.chars().last(),
                        Some(Piece::Math(..) | Piece::Anchor(_)) => Some('x'),
                        Some(Piece::Space | Piece::Break) => Some(' '),
                        None => None,
                    };
                    pieces.extend(words(&smart_punctuation(text, before), look));
                }
                InlineKind::Emphasis(content) => {
                    let inner = TextLook {
                        font: FontChoice {
                            italic: !look.font.italic,
                            ..look.font.clone()
                        },
                        ..look.clone()
                    };
                    pieces.extend(self.pieces(content, &inner));
                }
                InlineKind::Strong(content) => {
                    let inner = TextLook {
                        font: look.font.bold(),
                        ..look.clone()
                    };
                    pieces.extend(self.pieces(content, &inner));
                }
                InlineKind::Strike(content) => pieces.extend(self.pieces(content, look)),
                InlineKind::Link { url, content } => {
                    let accent = TextLook {
                        link: Some(Arc::new(Leads::Address(url.clone()))),
                        ..self.accent_look(look)
                    };
                    pieces.extend(self.pieces(content, &accent));
                }
                InlineKind::WikiLink { target, content } => {
                    let accent = TextLook {
                        link: Some(Arc::new(Leads::Note(target.clone()))),
                        ..self.accent_look(look)
                    };
                    pieces.extend(self.pieces(content, &accent));
                }
                InlineKind::Code(text) => {
                    let code = TextLook {
                        font: self.style.code.font.clone(),
                        size: self.style.code.inline_size,
                        ..look.clone()
                    };
                    pieces.push(Piece::Text(text.clone(), code));
                }
                InlineKind::Math { tex, .. } => {
                    let size = look.size * self.style.math.inline_size / self.style.text.size;
                    let set = self.math(tex, size, false);
                    pieces.push(Piece::Math(set, look.clone()));
                }
                InlineKind::Cite(keys) => pieces.extend(self.cite_pieces(keys, look)),
                InlineKind::FootnoteReference(label) => {
                    let number = self.footnote_number(label);
                    let mark = TextLook {
                        size: 0.7 * look.size,
                        rise: 0.35 * look.size,
                        ..self.accent_look(look)
                    };
                    pieces.push(Piece::Text(number.to_string(), mark));
                    pieces.push(Piece::Anchor(number));
                }
                InlineKind::Image { alt, .. } => pieces.extend(words(alt, look)),
                InlineKind::Break => pieces.push(Piece::Break),
                InlineKind::Html(_) => {}
            }
        }

        pieces
    }

    // ========================================================================
    // Slices
    // ========================================================================

    /// Asks for at least `amount` of space before the next slice.
    fn space(&mut self, amount: f32) {
        self.pending_space = self.pending_space.max(amount);
    }

    fn push(&mut self, height: f32, items: Vec<Item>, keep_with_next: bool) {
        self.push_citing(height, items, keep_with_next, Vec::new());
    }

    /// Pushes a slice carrying the footnotes it cites.
    fn push_citing(
        &mut self,
        height: f32,
        items: Vec<Item>,
        keep_with_next: bool,
        footnotes: Vec<Footnote>,
    ) {
        self.slices.push(Slice::Content {
            space_before: std::mem::take(&mut self.pending_space),
            height,
            items,
            keep_with_next,
            footnotes,
        });
    }

    /// The footnotes `anchors` cite that are not yet set, set at the
    /// column's width; each is set once, with its first citation.
    fn footnotes_for(&mut self, anchors: &[usize]) -> Vec<Footnote> {
        let mut footnotes = Vec::new();
        for &number in anchors {
            let content = self
                .footnote_label(number)
                .and_then(|label| self.definitions.get(label))
                .cloned();
            if let (Some(content), false) = (content, self.in_figure)
                && self.footnotes_set.insert(number)
            {
                footnotes.push(self.footnote(number, &content));
            }
        }

        footnotes
    }

    /// Footnote `number`, its mark raised before its text.
    fn footnote(&mut self, number: usize, content: &[Inline]) -> Footnote {
        let look = TextLook {
            size: self.style.footnote_size,
            ..self.body_look()
        };
        let mark = TextLook {
            size: 0.7 * look.size,
            rise: 0.35 * look.size,
            ..self.accent_look(&look)
        };
        let mut pieces = vec![Piece::Text(number.to_string(), mark), Piece::Space];
        pieces.extend(self.pieces(content, &look));
        let frame = self.column();
        let lines = self
            .setter
            .set(&pieces, frame.width, 0.0, self.style.text.align);
        let mut items = Vec::new();
        let mut height = 0.0;
        for line in lines {
            let (line_height, baseline) = line_box(&line, self.style.footnote_line_height);
            items.extend(line_items(line, frame.left, height + baseline));
            height += line_height;
        }

        Footnote { height, items }
    }

    /// Rules each content slice from `first` on at `x`, top to bottom. The
    /// space between slices stays unruled, so a rule never reaches above
    /// the top of a page.
    fn rule_beside(&mut self, first: usize, x: f32, rule: RuleStyle) {
        let start = if rule.width > 0.0 {
            first
        } else {
            self.slices.len()
        };
        for slice in &mut self.slices[start..] {
            if let Slice::Content { height, items, .. } = slice {
                items.push(Item::Rule {
                    from: (x, 0.0),
                    to: (x, *height),
                    style: rule,
                });
            }
        }
    }

    /// Sets `pieces` as lines, one slice each.
    fn lines(
        &mut self,
        pieces: &[Piece],
        frame: Frame,
        indent: f32,
        align: Align,
        line_height: f32,
        keep_with_next: bool,
    ) {
        let lines = self.setter.set(pieces, frame.width, indent, align);
        let count = lines.len();
        let (orphans, widows) = (self.style.text.orphans, self.style.text.widows);
        for (position, line) in lines.into_iter().enumerate() {
            let (height, baseline) = line_box(&line, line_height);
            let footnotes = self.footnotes_for(&line.anchors);
            let items = line_items(line, frame.left, baseline);
            let keeps = keeps_lines(position, count, orphans, widows);
            self.push_citing(height, items, keep_with_next || keeps, footnotes);
        }
    }

    /// Puts a list marker, or a reference's label, in `look` at `left` of
    /// the slice `at`.
    fn mark(&mut self, at: usize, marker: &str, left: f32, look: &TextLook) {
        let lines = self
            .setter
            .set(&words(marker, look), f32::MAX, 0.0, Align::Left);
        if let (Some(line), Some(Slice::Content { items, height, .. })) =
            (lines.into_iter().next(), self.slices.get_mut(at))
        {
            // The marker sits on the baseline of the item's first line.
            let centered = 0.5 * (*height + line.ascent - line.descent);
            let baseline = items
                .iter()
                .find_map(|item| match item {
                    Item::Text { origin, .. } => Some(origin.1),
                    _ => None,
                })
                .unwrap_or(centered);
            // Drawn first, so the page's text reads in order, mark and then
            // what it marks.
            items.splice(0..0, line_items(line, left, baseline));
        }
    }

    // ========================================================================
    // Pages
    // ========================================================================

    /// The rule over a column's footnotes: a third of the column, in the
    /// headings' rule, with a line of footnote text's space around it.
    fn footnote_rule(&self) -> FootnoteRule {
        let size = self.style.footnote_size;
        let column = self.column();
        let rule = self.style.headings.rule.unwrap_or(RuleStyle {
            width: 0.4,
            color: self.style.text.color,
        });

        FootnoteRule {
            gap: 1.4 * size,
            spacing: 0.3 * size,
            left: column.left,
            length: column.width / 3.0,
            rule,
        }
    }

    fn paginate(&mut self) -> Vec<Page> {
        let page = &self.style.page;
        let area = Area {
            top: page.margins[0],
            bottom: page.size.1 - page.margins[1],
            columns: page.columns,
            column_step: self.column().width + page.column_gap,
            footnotes: self.footnote_rule(),
            figures: self.style.figures.placement,
        };
        let pages = paginate(std::mem::take(&mut self.slices), area);

        self.number_pages(pages)
    }

    /// A page's running heads, in italic at the page numbers' size, halfway
    /// up the top margin; none on a page a chapter's heading opens.
    fn running_heads(&mut self, heads: &Heads) -> Vec<Item> {
        let page_style = &self.style.page;
        let look = TextLook {
            size: page_style.number_size,
            ..self.body_look()
        };
        let look = TextLook {
            font: look.font.italic(),
            ..look
        };
        let frame = self.body();
        let baseline = 0.5 * page_style.margins[0];
        let chapter = heads.chapter.clone();
        let section = heads.section.clone().or_else(|| chapter.clone());
        let shown: Vec<(Option<String>, Align)> = match page_style.running_heads {
            _ if heads.opens_chapter => Vec::new(),
            RunningHeads::None => Vec::new(),
            RunningHeads::Chapter => vec![(chapter, Align::Center)],
            RunningHeads::Section => vec![(section, Align::Center)],
            RunningHeads::Both => vec![
                (chapter, Align::Left),
                (heads.section.clone(), Align::Right),
            ],
        };
        let mut items = Vec::new();
        for (text, align) in shown {
            if let Some(text) = text {
                let lines = self
                    .setter
                    .set(&words(&text, &look), frame.width, 0.0, align);
                if let Some(line) = lines.into_iter().next() {
                    items.extend(line_items(line, frame.left, baseline));
                }
            }
        }

        items
    }

    fn number_pages(&mut self, pages: Vec<(Page, Option<Heads>)>) -> Vec<Page> {
        let page_style = &self.style.page;
        let look = TextLook {
            size: page_style.number_size,
            ..self.body_look()
        };
        let frame = self.body();

        pages
            .into_iter()
            .enumerate()
            .map(|(position, (mut page, heads))| {
                let is_numbered = heads.is_some();
                if let Some(heads) = heads {
                    page.items.extend(self.running_heads(&heads));
                }
                if let (true, PageNumbers::At { is_top, align }) = (is_numbered, page_style.numbers)
                {
                    let lines = self.setter.set(
                        &words(&(position + self.first_page).to_string(), &look),
                        frame.width,
                        0.0,
                        align,
                    );
                    let baseline = if is_top {
                        0.5 * page_style.margins[0]
                    } else {
                        page_style.size.1 - 0.5 * page_style.margins[1]
                    };
                    for line in lines {
                        page.items.extend(line_items(line, frame.left, baseline));
                    }
                }
                // A left-hand page, evenly numbered, takes the outside
                // margin at its left.
                let number = position + self.first_page;
                if page_style.is_mirrored && number.is_multiple_of(2) {
                    let [_, _, left, right] = page_style.margins;
                    page.items = std::mem::take(&mut page.items)
                        .into_iter()
                        .map(|item| item.moved(right - left, 0.0))
                        .collect();
                }
                page
            })
            .collect()
    }
}

/// A piece of a heading set in capitals; math stays as written.
fn uppercase(piece: Piece) -> Piece {
    match piece {
        Piece::Text(text, look) => Piece::Text(text.to_uppercase(), look),
        other => other,
    }
}

/// Whether a note's own name marks it an appendix, as `a. Name.md` does.
fn entry_is_appendix(relative: &Path) -> bool {
    relative
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| crate::project::roles::Division::of(name, &[]).role == Role::Appendix)
}

/// Text as pieces: its words, with a breakable space wherever it has
/// whitespace, its edges included, since text beside it may join it.
fn words(text: &str, look: &TextLook) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut word = String::new();

    for character in text.chars() {
        if character.is_whitespace() {
            if !word.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut word), look.clone()));
            }
            if !matches!(pieces.last(), Some(Piece::Space)) {
                pieces.push(Piece::Space);
            }
        } else {
            word.push(character);
        }
    }
    if !word.is_empty() {
        pieces.push(Piece::Text(word, look.clone()));
    }

    pieces
}

/// A line's height and its baseline from the top. Lines are spaced by
/// their text, the line height times its size as CSS spaces them, whatever
/// height the font reports, so baselines fall on an even grid; math or a raised mark
/// that would reach past the line's share of the leading opens the line
/// by only as much as it reaches, as TeX opens a line at its line-skip limit.
/// The faces math is set in, when installed.
#[derive(Clone, Copy)]
pub(crate) struct MathFonts {
    /// The math font.
    pub math: Option<FontId>,
}

impl MathFonts {
    /// The faces `style` names, as installed in `book`.
    pub(crate) fn of(style: &Style, book: &mut FontBook) -> Self {
        Self {
            math: math_font(style, book).0,
        }
    }
}

/// TeX math set as a box at `size`, with the errors found in it. Without a
/// math font the TeX is shown as written, in italics.
pub(crate) fn set_math(
    setter: &mut Setter<'_>,
    style: &Style,
    fonts: MathFonts,
    tex: &str,
    size: f32,
    is_display: bool,
) -> (MathBox, Vec<String>) {
    let tex = apply_row_gap(tex, &style.math.row_gap);
    let key = MathKey {
        tex: tex.clone(),
        size: size.to_bits(),
        is_display,
        math_font: fonts.math,
        text_font: style.text.font.clone(),
        color: (
            style.text.color.red,
            style.text.color.green,
            style.text.color.blue,
        ),
    };
    let kept = setter.kept.typeset(setter.book, &key).cloned();
    let result = kept.unwrap_or_else(|| {
        let set = typeset_math(setter, style, fonts, &tex, size, is_display);
        setter.kept.keep_typeset(setter.book, key, set.clone());
        set
    });

    result
}

/// Sets `tex` afresh, as [`set_math`] does when it has not set it before.
fn typeset_math(
    setter: &mut Setter<'_>,
    style: &Style,
    fonts: MathFonts,
    tex: &str,
    size: f32,
    is_display: bool,
) -> (MathBox, Vec<String>) {
    let tex = tex.to_owned();
    let mut errors = Vec::new();
    let set = if let Some(math_font) = fonts.math {
        let settings = MathSettings {
            math_font,
            text_font: style.text.font.clone(),
            size,
            color: style.text.color,
        };
        let mut typesetter = Typesetter::new(&mut *setter.book, &settings);
        let set = typesetter.set(&parse(&tex), is_display);
        errors = typesetter.errors;
        set
    } else {
        let look = TextLook {
            font: style.text.font.italic(),
            size,
            color: style.text.color,
            rise: 0.0,
            link: None,
        };
        let lines = setter.set(
            &[Piece::Text(tex.clone(), look)],
            f32::MAX,
            0.0,
            Align::Left,
        );
        let mut set = MathBox::default();
        for line in lines {
            set.width = set.width.max(line.width);
            set.ascent = set.ascent.max(line.ascent);
            set.descent = set.descent.max(line.descent);
            set.items
                .extend(line.runs.into_iter().map(|placed| MathItem::Run {
                    x: placed.x,
                    y: placed.rise,
                    run: placed.run,
                }));
        }
        set
    };

    (set, errors)
}

/// A set line's height and where its baseline falls within it.
pub(crate) fn line_box(line: &SetLine, line_height: f32) -> (f32, f32) {
    // A line with no plain text, such as one of math alone, is spaced by what it holds.
    let (text_ascent, text_descent) = if line.text_ascent + line.text_descent > 0.0 {
        (line.text_ascent, line.text_descent)
    } else {
        (line.ascent, line.descent)
    };
    let text = text_ascent + text_descent;
    // A line of math alone has no text size; its own extent stands in.
    let size = if line.text_size > 0.0 {
        line.text_size
    } else {
        text / 1.15
    };
    let natural = (line_height * size).max(text);
    let room_above = 0.5 * (natural + text_ascent - text_descent);
    let room_below = natural - room_above;
    // Beyond the line's own share, ink may reach into the empty half of the
    // leading its neighbor keeps beside its own text, short of a clearance.
    let half_leading = 0.5 * (natural - text);
    let reach = half_leading - 0.05 * text;
    let extra_above = (line.ascent - room_above - reach).max(0.0);
    let extra_below = (line.descent - room_below - reach).max(0.0);

    (
        natural + extra_above + extra_below,
        room_above + extra_above,
    )
}

/// Whether line `position` of `count` keeps with the next: the first
/// `orphans` lines stay together, and so do the last `widows`, so a page
/// break leaves neither alone.
fn keeps_lines(position: usize, count: usize, orphans: usize, widows: usize) -> bool {
    let is_inner = position + 1 < count;

    is_inner && (position + 1 < orphans || position + widows >= count)
}

/// A set line's items, its left edge at `left`, its baseline at `baseline`.
pub(crate) fn line_items(line: SetLine, left: f32, baseline: f32) -> Vec<Item> {
    let mut items: Vec<Item> = line
        .runs
        .into_iter()
        .flat_map(|placed| {
            let origin = (left + placed.x, baseline - placed.rise);
            // A link's text is pressed over its whole height, from a little
            // above its capitals to a little below its baseline.
            let pressed = placed.link.map(|leads| Item::Link {
                origin: (origin.0, origin.1 - placed.run.size),
                size: (placed.run.width(), 1.3 * placed.run.size),
                leads,
            });
            std::iter::once(Item::Text {
                origin,
                run: placed.run,
            })
            .chain(pressed)
        })
        .collect();
    for (x, set) in line.boxes {
        items.extend(set.page_items(left + x, baseline));
    }

    items
}

fn horizontal(left: f32, width: f32, style: RuleStyle) -> Item {
    Item::Rule {
        from: (left, 0.0),
        to: (left + width, 0.0),
        style,
    }
}

/// The byline of `authors`: their names on one line, joined as a journal
/// joins them, and under it each of their affiliations on a line of its own.
/// When the authors have more than one affiliation among them, a raised
/// number ties each name to its own.
fn byline(
    authors: &[Author],
    name_look: &TextLook,
    affiliation_look: &TextLook,
) -> Vec<Vec<Piece>> {
    let mut affiliations: Vec<&str> = Vec::new();
    for affiliation in authors
        .iter()
        .filter_map(|author| author.affiliation.as_deref())
    {
        if !affiliations.contains(&affiliation) {
            affiliations.push(affiliation);
        }
    }
    let is_marked = affiliations.len() > 1;
    let mark = |number: usize, look: &TextLook| {
        Piece::Text(
            number.to_string(),
            TextLook {
                size: 0.7 * look.size,
                rise: 0.35 * look.size,
                ..look.clone()
            },
        )
    };
    let count = authors.len();
    let mut names = Vec::new();
    for (k, author) in authors.iter().enumerate() {
        let comma = if count > 2 && k + 1 < count { "," } else { "" };
        names.extend(words(&format!("{}{comma}", author.name), name_look));
        let number = author
            .affiliation
            .as_deref()
            .and_then(|affiliation| affiliations.iter().position(|known| *known == affiliation));
        if let Some(number) = number.filter(|_| is_marked) {
            names.push(mark(number + 1, name_look));
        }
        if k + 1 < count {
            names.push(Piece::Space);
        }
        if k + 2 == count {
            names.extend(words("and", name_look));
            names.push(Piece::Space);
        }
    }
    let mut lines = vec![names];
    for (k, affiliation) in affiliations.iter().enumerate() {
        let mut line = Vec::new();
        if is_marked {
            line.push(mark(k + 1, affiliation_look));
        }
        line.extend(words(affiliation, affiliation_look));
        lines.push(line);
    }

    lines
}

/// The least a table's type shrinks to, as a share of its own size, to fit
/// its columns' longest words and formulas into the column it is set in.
const TABLE_LEAST_SCALE: f32 = 0.75;

/// The most a word asks of its table column, in ems of the table's size,
/// when the columns are too narrow for every word: a longer one wraps.
const TABLE_WORD_EMS: f32 = 8.0;

/// A table's cells as pieces, and what its columns need.
struct MeasuredTable {
    /// Each row's cells, and whether it is the header.
    rows: Vec<(Vec<Vec<Piece>>, bool)>,
    /// Each column's least width: its longest formula, or word up to a few
    /// ems.
    least: Vec<f32>,
    /// Each column's most width: its longest cell on one line.
    most: Vec<f32>,
    /// The size the cells are set at.
    size: f32,
}

fn f32_of(count: usize) -> f32 {
    #[allow(clippy::cast_precision_loss, reason = "a table has few columns")]
    let value = count as f32;

    value
}

/// The widths of a table's columns within `room`, from each one's `least`
/// and `most`: the most when they all fit; else each its least and a share
/// of what is left as large as what it would take beyond its least, so the
/// columns with the most text take the room; and when even their least is
/// too wide, the narrow columns their least and the widest one width
/// between them, their words wrapped and their formulas cut at the cell.
pub(crate) fn column_widths(least: &[f32], most: &[f32], room: f32) -> Vec<f32> {
    let most: Vec<f32> = most
        .iter()
        .zip(least)
        .map(|(most, least)| most.max(*least))
        .collect();
    let least_total: f32 = least.iter().sum();
    let most_total: f32 = most.iter().sum();
    let widths = if most_total <= room {
        most
    } else if least_total <= room {
        let share = (room - least_total) / (most_total - least_total);
        least
            .iter()
            .zip(&most)
            .map(|(least, most)| least + share * (most - least))
            .collect()
    } else {
        // The narrow columns keep their least, and the widest are narrowed
        // to one width, as much as the room leaves them.
        let mut sorted = least.to_vec();
        sorted.sort_by(f32::total_cmp);
        let mut cap = 0.0;
        let mut below = 0.0;
        for (n, width) in sorted.iter().enumerate() {
            let level = (room - below) / f32_of(sorted.len() - n);
            cap = level;
            if *width > level {
                break;
            }
            below += width;
            cap = *width;
        }
        least.iter().map(|least| least.min(cap)).collect()
    };

    widths
}

/// `items` cut to what lies between `left` and `right`: a glyph that
/// would cross either edge is left out, and a rule or fill is shortened.
pub(crate) fn cut_to(items: Vec<Item>, left: f32, right: f32) -> Vec<Item> {
    let tolerance = 0.01;
    let within = |from: f32, to: f32| from >= left - tolerance && to <= right + tolerance;
    items
        .into_iter()
        .filter_map(|item| match item {
            Item::Text { origin, run } => {
                let mut pen = origin.0;
                let mut start = None;
                let mut kept = Vec::new();
                for glyph in run.glyphs.iter() {
                    let end = pen + glyph.advance * run.size;
                    if within(pen, end) {
                        start.get_or_insert(pen);
                        kept.push(glyph.clone());
                    }
                    pen = end;
                }
                start.map(|start| Item::Text {
                    origin: (start, origin.1),
                    run: GlyphRun {
                        glyphs: kept.into(),
                        ..run
                    },
                })
            }
            Item::Rule { from, to, style } => {
                let (low, high) = (from.0.min(to.0).max(left), from.0.max(to.0).min(right));
                let is_vertical = (from.0 - to.0).abs() < tolerance;
                if is_vertical {
                    within(from.0, from.0).then_some(Item::Rule { from, to, style })
                } else {
                    (high > low).then_some(Item::Rule {
                        from: (low, from.1),
                        to: (high, to.1),
                        style,
                    })
                }
            }
            Item::Fill {
                origin,
                size,
                color,
            } => {
                let (low, high) = (origin.0.max(left), (origin.0 + size.0).min(right));
                (high > low).then_some(Item::Fill {
                    origin: (low, origin.1),
                    size: (high - low, size.1),
                    color,
                })
            }
            Item::Link {
                origin,
                size,
                leads,
            } => {
                let (low, high) = (origin.0.max(left), (origin.0 + size.0).min(right));
                (high > low).then_some(Item::Link {
                    origin: (low, origin.1),
                    size: (high - low, size.1),
                    leads,
                })
            }
            image @ Item::Image { origin, size, .. } => {
                within(origin.0, origin.0 + size.0).then_some(image)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: (f32, f32), ink: (f32, f32)) -> SetLine {
        SetLine {
            text_ascent: text.0,
            text_descent: text.1,
            ascent: ink.0,
            descent: ink.1,
            ..SetLine::default()
        }
    }

    #[test]
    fn a_tables_columns_take_their_most_then_share_the_room_then_cut_the_widest() {
        let close = |widths: Vec<f32>, wanted: &[f32]| {
            widths.len() == wanted.len()
                && widths
                    .iter()
                    .zip(wanted)
                    .all(|(width, wanted)| (width - wanted).abs() < 1e-3)
        };
        assert!(close(
            column_widths(&[10.0, 20.0], &[30.0, 40.0], 100.0),
            &[30.0, 40.0]
        ));
        assert!(
            close(
                column_widths(&[10.0, 10.0], &[30.0, 90.0], 60.0),
                &[18.0, 42.0]
            ),
            "the room beyond the least goes to the longer text"
        );
        assert!(
            close(
                column_widths(&[10.0, 20.0, 200.0], &[10.0, 20.0, 200.0], 100.0),
                &[10.0, 20.0, 70.0]
            ),
            "the narrow columns keep their least, the widest takes what is left"
        );
        assert!(close(
            column_widths(&[60.0, 60.0], &[60.0, 60.0], 100.0),
            &[50.0, 50.0]
        ));
    }

    #[test]
    fn math_set_again_is_set_as_before_and_each_size_and_style_on_its_own() {
        let style = Style::from_profile(&crate::project::Profile::defaults()).0;
        let fresh = |tex: &str, size: f32, is_display: bool| {
            let mut book = FontBook::new();
            let fonts = MathFonts::of(&style, &mut book);
            let mut setter = Setter {
                book: &mut book,
                kept: &mut Kept::default(),
                hyphenates: false,
            };
            set_math(&mut setter, &style, fonts, tex, size, is_display)
        };
        let mut book = FontBook::new();
        let mut kept = Kept::default();
        let fonts = MathFonts::of(&style, &mut book);
        let mut setter = Setter {
            book: &mut book,
            kept: &mut kept,
            hyphenates: false,
        };
        let tex = "\\sum_{a} x_a";
        for (size, is_display) in [(11.0, true), (11.0, false), (14.0, true), (11.0, true)] {
            let kept = set_math(&mut setter, &style, fonts, tex, size, is_display);
            assert_eq!(kept, fresh(tex, size, is_display), "{size} {is_display}");
        }
        let inline = set_math(&mut setter, &style, fonts, tex, 11.0, false).0;
        let display = set_math(&mut setter, &style, fonts, tex, 11.0, true).0;
        assert!(display.ascent + display.descent > inline.ascent + inline.descent);
    }

    #[test]
    fn math_whose_fonts_are_missing_is_set_in_the_carried_font_and_said() {
        let mut style = Style::from_profile(&crate::project::Profile::defaults()).0;
        style.math.font.families = vec!["A Math Font Nowhere".to_owned()];
        let mut book = FontBook::new();
        let (found, missing) = math_font(&style, &mut book);
        let carried = book.resolve(&FontChoice {
            families: vec![CARRIED_MATH.to_owned()],
            ..style.math.font.clone()
        });
        assert_eq!(found, carried, "set in the carried font");
        assert!(found.is_some());
        let issue = missing.expect("the missing font is said");
        assert!(issue.message.contains(CARRIED_MATH), "{}", issue.message);

        let style = Style::from_profile(&crate::project::Profile::defaults()).0;
        assert!(
            math_font(&style, &mut book).1.is_none(),
            "nothing said when it is there"
        );
    }

    #[test]
    fn a_small_superscript_keeps_the_line_on_the_grid() {
        let plain = line_box(&line((9.0, 2.0), (9.0, 2.0)), 1.4);
        let raised = line_box(&line((9.0, 2.0), (10.0, 2.0)), 1.4);

        assert_eq!(plain, raised);
    }

    #[test]
    fn tall_math_opens_the_line_by_its_excess() {
        let (plain, plain_baseline) = line_box(&line((9.0, 2.0), (9.0, 2.0)), 1.4);
        let (tall, tall_baseline) = line_box(&line((9.0, 2.0), (16.0, 2.0)), 1.4);
        let excess = tall_baseline - plain_baseline;

        assert!(excess > 0.0);
        assert!((tall - plain - excess).abs() < 1.0e-4, "only the top opens");
    }

    #[test]
    fn neither_two_first_nor_two_last_lines_are_parted() {
        let keeps: Vec<bool> = (0..5)
            .map(|position| keeps_lines(position, 5, 2, 2))
            .collect();

        assert_eq!(keeps, [true, false, false, true, false]);
    }

    #[test]
    fn a_short_paragraph_stays_whole() {
        let keeps: Vec<bool> = (0..3)
            .map(|position| keeps_lines(position, 3, 2, 2))
            .collect();

        assert_eq!(keeps, [true, true, false]);
    }
}
