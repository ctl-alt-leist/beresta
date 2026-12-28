//! The style: every profile value layout reads, typed and in points, read
//! once. The profile is the single source of these values and the default
//! profile holds each one, so a value missing here is a defect of the
//! defaults; a value that cannot be read is reported and its default used.

use crate::document::layout::units::{Color, Length, margin, paper_size};
use crate::issues::Issue;
use crate::project::Profile;

/// Where page numbers go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageNumbers {
    /// Not shown.
    None,
    /// Above or below the text, and at which side.
    At {
        /// Above the text rather than below.
        is_top: bool,
        /// Left, center, or right.
        align: Align,
    },
}

/// Horizontal alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// To the left.
    Left,
    /// Centered.
    Center,
    /// To the right.
    Right,
    /// Filling the line.
    Justify,
}

impl Align {
    fn parse(text: &str) -> Option<Self> {
        let align = match text {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            "justify" => Some(Self::Justify),
            _ => None,
        };

        align
    }
}

/// How far a figure that does not fit where it is written may move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatReach {
    /// Nowhere: it leaves a gap and opens the next column.
    Here,
    /// Within its own section.
    Section,
    /// Within its section, then within the one a level up.
    Parent,
}

/// The limits the profile sets on placing figures, within the placement
/// rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FigurePlacement {
    /// How far a figure may move.
    pub reach: FloatReach,
    /// Whether a figure may move earlier than where it is written.
    pub earlier: bool,
}

/// A rule: its width and color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuleStyle {
    /// Its thickness in points.
    pub width: f32,
    /// Its color.
    pub color: Color,
}

/// A font: the stack of families to try, the weight, and the slant.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontChoice {
    /// Families in order of preference.
    pub families: Vec<String>,
    /// 400 is regular, 700 bold.
    pub weight: u16,
    /// Whether italic.
    pub italic: bool,
}

impl FontChoice {
    /// This font, bold.
    #[must_use]
    pub fn bold(&self) -> Self {
        Self {
            weight: 700,
            ..self.clone()
        }
    }

    /// This font, italic.
    #[must_use]
    pub fn italic(&self) -> Self {
        Self {
            italic: true,
            ..self.clone()
        }
    }
}

/// The page.
#[derive(Clone, Debug, PartialEq)]
pub struct PageStyle {
    /// Width and height in points.
    pub size: (f32, f32),
    /// Top, bottom, left, and right margins.
    pub margins: [f32; 4],
    /// Whether the left and right margins are the inside and the outside,
    /// changing sides on a left-hand page, as a bound book's do.
    pub is_mirrored: bool,
    /// Where the page numbers go.
    pub numbers: PageNumbers,
    /// Their size.
    pub number_size: f32,
    /// Whether Parts and chapters open on a page of their own.
    pub title_pages: bool,
    /// What the running heads at the top of a page show.
    pub running_heads: RunningHeads,
    /// The number of text columns, at least one.
    pub columns: usize,
    /// The gap between columns.
    pub column_gap: f32,
}

/// What the running heads at the top of a numbered page show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunningHeads {
    /// None.
    None,
    /// The chapter's title, centered.
    Chapter,
    /// The section's title, centered.
    Section,
    /// The chapter's title at the left and the section's at the right.
    Both,
}

/// Body text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// The font of body text.
    pub font: FontChoice,
    /// The size.
    pub size: f32,
    /// Line height as a multiple of the size.
    pub line_height: f32,
    /// Space between paragraphs.
    pub paragraph_spacing: f32,
    /// First-line indent of a paragraph that follows a paragraph.
    pub paragraph_indent: f32,
    /// Justified or ragged.
    pub align: Align,
    /// Whether words break at hyphenation points, or only at written hyphens.
    pub hyphenates: bool,
    /// Whether text is set with its fonts' standard ligatures.
    pub has_ligatures: bool,
    /// Whether the first paragraph after a heading is indented too.
    pub indent_after_heading: bool,
    /// The fewest lines of a paragraph left at the foot of a page.
    pub orphans: usize,
    /// The fewest lines of a paragraph carried to the top of the next.
    pub widows: usize,
    /// The color.
    pub color: Color,
    /// The color of links, citations, references, and footnote marks.
    pub accent: Color,
}

/// Headings.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadingStyle {
    /// Their font.
    pub font: FontChoice,
    /// Their color.
    pub color: Color,
    /// Line height as a multiple of the size.
    pub line_height: f32,
    /// The document title's size.
    pub title_size: f32,
    /// A Part's size.
    pub part_size: f32,
    /// Compiled levels 1 to 6: the chapter, the section, and below.
    pub levels: [HeadingLevel; 6],
    /// Space above a heading.
    pub space_before: f32,
    /// Space below a heading.
    pub space_after: f32,
    /// The rule beneath levels 1 and 2, if any.
    pub rule: Option<RuleStyle>,
}

/// One level of heading.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadingLevel {
    /// Its font, at the level's weight and slant.
    pub font: FontChoice,
    /// Its size.
    pub size: f32,
    /// How its lines are aligned.
    pub align: Align,
    /// Whether its words are set in capitals.
    pub is_uppercase: bool,
}

/// Code.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeStyle {
    /// The font of code.
    pub font: FontChoice,
    /// Inline code's size.
    pub inline_size: f32,
    /// A code block's size.
    pub block_size: f32,
    /// A code block's line height.
    pub block_line_height: f32,
    /// A code block's background.
    pub background: Color,
}

/// Math and display equations.
#[derive(Clone, Debug, PartialEq)]
pub struct MathStyle {
    /// The math font, which must carry an OpenType MATH table.
    pub font: FontChoice,
    /// The gap a doubled row break makes, as written; empty sets it as written.
    pub row_gap: String,
    /// Inline math's size.
    pub inline_size: f32,
    /// Display math's size.
    pub display_size: f32,
    /// Space above and below a display equation.
    pub spacing: f32,
    /// How far an equation's number sits in from the right edge.
    pub number_inset: f32,
    /// Whether display equations are centered or set at the left.
    pub display_align: Align,
}

/// Figures and their captions.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureStyle {
    /// A figure's width as a fraction of the text width.
    pub width: f32,
    /// Its caption's width as a fraction of the text width.
    pub caption_width: f32,
    /// Space above and below.
    pub spacing: f32,
    /// The caption's font.
    pub caption_font: FontChoice,
    /// The caption's size.
    pub caption_size: f32,
    /// The caption's line height.
    pub caption_line_height: f32,
    /// The caption's alignment.
    pub caption_align: Align,
    /// The caption's color.
    pub caption_color: Color,
    /// Whether the caption's label is bold.
    pub label_bold: bool,
    /// Whether a caption that fits on one line is centered.
    pub short_centered: bool,
    /// How far figures may move from where they are written.
    pub placement: FigurePlacement,
}

/// Tables.
#[derive(Clone, Debug, PartialEq)]
pub struct TableStyle {
    /// Space above and below.
    pub spacing: f32,
    /// The text size in cells.
    pub size: f32,
    /// Padding above and below, and beside, a cell's text.
    pub padding: (f32, f32),
    /// The rules above and below, and under the header.
    pub rule: RuleStyle,
    /// The rule between body rows.
    pub row_rule: RuleStyle,
}

/// Every value layout reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The page.
    pub page: PageStyle,
    /// Body text.
    pub text: TextStyle,
    /// Headings.
    pub headings: HeadingStyle,
    /// Code.
    pub code: CodeStyle,
    /// Math.
    pub math: MathStyle,
    /// Figures.
    pub figures: FigureStyle,
    /// Tables.
    pub tables: TableStyle,
    /// A list item's indent.
    pub list_indent: f32,
    /// Space between list items.
    pub list_spacing: f32,
    /// Footnote text's size.
    pub footnote_size: f32,
    /// Footnote text's line height, as a multiple of its size.
    pub footnote_line_height: f32,
    /// Quotations.
    pub quotes: QuoteStyle,
    /// The size of source the editor reveals, as a fraction of the size
    /// it stands in for: a monospaced face looks larger than the text at
    /// the same size.
    pub source_scale: f32,
    /// Whether the editor shows the empty line after a file's last line
    /// break, `[editor] final_empty_line`; by default the break is kept in
    /// the file and not shown.
    pub final_empty_line: bool,
    /// Whether the editor sets a note in the column the page prints, `[editor]
    /// printed_columns`; by default a page of several columns is edited as one
    /// column the page's full text width, too narrow otherwise to write in.
    pub printed_columns: bool,
    /// The colors the editor gives code, kind by kind.
    pub syntax: SyntaxColors,
}

/// The colors the editor gives code, `[editor.syntax]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxColors {
    /// Words of the language.
    pub keyword: Color,
    /// Strings.
    pub string: Color,
    /// Numbers.
    pub number: Color,
    /// Comments.
    pub comment: Color,
    /// Names being defined or called: in TOML, keys.
    pub function: Color,
    /// Names of kinds: in TOML, table headers.
    pub type_name: Color,
    /// Operators.
    pub operator: Color,
}

/// Quotations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuoteStyle {
    /// The rule beside a quotation.
    pub rule: RuleStyle,
    /// The space between the rule and the quotation's text.
    pub indent: f32,
}

impl Style {
    /// The fonts the style sets text in, each with the role it plays, in
    /// the order a reader meets them; a font two roles share is listed for
    /// the first.
    #[must_use]
    pub fn fonts(&self) -> Vec<(&'static str, &FontChoice)> {
        let mut fonts: Vec<(&'static str, &FontChoice)> = Vec::new();
        let roles = [("text", &self.text.font), ("headings", &self.headings.font)]
            .into_iter()
            .chain(
                self.headings
                    .levels
                    .iter()
                    .map(|level| ("headings", &level.font)),
            )
            .chain([
                ("code", &self.code.font),
                ("captions", &self.figures.caption_font),
                ("math", &self.math.font),
            ]);
        for (role, font) in roles {
            if !fonts.iter().any(|(_, listed)| *listed == font) {
                fonts.push((role, font));
            }
        }

        fonts
    }

    /// The style a profile asks for, with the values it could not read.
    #[must_use]
    pub fn from_profile(profile: &Profile) -> (Self, Vec<Issue>) {
        let mut reader = Reader {
            profile,
            issues: Vec::new(),
        };
        let style = reader.style();

        (style, reader.issues)
    }
}

/// Reads typed values from a profile, reporting what it cannot read.
struct Reader<'a> {
    profile: &'a Profile,
    issues: Vec<Issue>,
}

impl Reader<'_> {
    /// Where a value read came from: the profile's file, or the name of a
    /// profile built into beresta.
    fn origin(&self) -> String {
        self.profile.file.as_ref().map_or_else(
            || self.profile.name.clone(),
            |file| file.display().to_string(),
        )
    }

    fn report(&mut self, key: &str, expected: &str) {
        let issue = Issue::new(
            self.origin(),
            format!("{key} is not {expected}; its default is used"),
        );
        self.issues.push(issue);
    }

    fn text(&self, key: &str) -> String {
        self.profile
            .setting(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    fn flag(&self, key: &str) -> bool {
        self.profile
            .setting(key)
            .and_then(toml::Value::as_bool)
            .unwrap_or(false)
    }

    /// A count of at least one, such as the lines widows keep together.
    fn count(&mut self, key: &str, fallback: usize) -> usize {
        let value = self.profile.setting(key);
        let count = value
            .and_then(toml::Value::as_integer)
            .and_then(|integer| usize::try_from(integer).ok())
            .filter(|count| *count >= 1);
        if count.is_none() {
            self.report(key, "a whole number of at least one");
        }

        count.unwrap_or(fallback)
    }

    fn number(&mut self, key: &str, fallback: f32) -> f32 {
        let value = self.profile.setting(key);
        #[allow(clippy::cast_possible_truncation, reason = "profile numbers are small")]
        let number = value
            .and_then(|value| {
                value.as_float().or_else(|| {
                    value
                        .as_integer()
                        .and_then(|integer| i32::try_from(integer).ok())
                        .map(f64::from)
                })
            })
            .map(|number| number as f32);
        if number.is_none() {
            self.report(key, "a number");
        }

        number.unwrap_or(fallback)
    }

    /// A length in points, ems taken of `em`.
    fn length(&mut self, key: &str, em: f32, fallback: f32) -> f32 {
        let length = Length::parse(&self.text(key)).map(|length| length.points(em));
        if length.is_none() {
            self.report(key, "a length");
        }

        length.unwrap_or(fallback)
    }

    fn color(&mut self, key: &str) -> Color {
        let color = Color::parse(&self.text(key));
        if color.is_none() {
            self.report(key, "a color");
        }

        color.unwrap_or(Color::BLACK)
    }

    fn figure_placement(&mut self) -> FigurePlacement {
        let key = "layout.figures.float_reach";
        let reach = match self.text(key).as_str() {
            "here" => Some(FloatReach::Here),
            "section" => Some(FloatReach::Section),
            "parent" => Some(FloatReach::Parent),
            _ => None,
        };
        if reach.is_none() {
            self.report(key, "here, section, or parent");
        }

        FigurePlacement {
            reach: reach.unwrap_or(FloatReach::Parent),
            earlier: self.flag("layout.figures.float_earlier"),
        }
    }

    fn running_heads(&mut self) -> RunningHeads {
        let key = "layout.design.running_heads";
        let heads = match self.text(key).as_str() {
            "none" => Some(RunningHeads::None),
            "chapter" => Some(RunningHeads::Chapter),
            "section" => Some(RunningHeads::Section),
            "both" => Some(RunningHeads::Both),
            _ => None,
        };
        if heads.is_none() {
            self.report(key, "none, chapter, section, or both");
        }

        heads.unwrap_or(RunningHeads::None)
    }

    /// "normal" and "common-ligatures" both set the standard ligatures.
    fn ligatures(&mut self) -> bool {
        let key = "typography.ligatures";
        let text = self.text(key);
        if !matches!(text.as_str(), "normal" | "common-ligatures" | "none") {
            self.report(key, "normal, common-ligatures, or none");
        }

        text != "none"
    }

    fn align(&mut self, key: &str, fallback: Align) -> Align {
        let align = Align::parse(&self.text(key));
        if align.is_none() {
            self.report(key, "left, center, right, or justify");
        }

        align.unwrap_or(fallback)
    }

    /// A font role's stack, named by a key such as `typography.body_font`.
    fn font(&mut self, role_key: &str, weight: u16, italic: bool) -> FontChoice {
        let stack_name = self.text(role_key);
        let families: Vec<String> = self
            .profile
            .setting(&format!("typography.fonts.{stack_name}"))
            .and_then(toml::Value::as_array)
            .map_or_default(|families| {
                families
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
        if families.is_empty() {
            self.report(role_key, "a stack named in [typography.fonts]");
        }

        FontChoice {
            families,
            weight,
            italic,
        }
    }

    /// A rule written `"1.5px solid #1a3a5c"`.
    /// A rule written as CSS writes a border; "none" is a rule of no width,
    /// which is not drawn.
    fn rule(&mut self, key: &str) -> RuleStyle {
        let text = self.text(key);
        let mut parts = text.split_whitespace();
        let is_none = text.trim() == "none";
        let width = parts
            .next()
            .and_then(Length::parse)
            .map(|length| length.points(0.0))
            .or(is_none.then_some(0.0));
        let color = parts
            .last()
            .and_then(Color::parse)
            .or(is_none.then_some(Color::BLACK));
        if width.is_none() || color.is_none() {
            self.report(key, "a rule such as \"1px solid #1a3a5c\"");
        }

        RuleStyle {
            width: width.unwrap_or(0.5),
            color: color.unwrap_or(Color::BLACK),
        }
    }

    fn style(&mut self) -> Style {
        let base = self.length("typography.base_size", 12.0, 11.0);
        let text = self.text_style(base);
        let headings = self.heading_style(base);

        Style {
            page: self.page_style(),
            code: self.code_style(base),
            math: MathStyle {
                font: self.font("math.math_font", 400, false),
                row_gap: self.text("math.row_gap"),
                inline_size: base * self.number("math.inline_scale", 1.0),
                display_size: base * self.number("math.display_scale", 1.0),
                spacing: self.length("layout.spacing.equation_spacing", base, base),
                number_inset: self.length("equations.number_inset", base, 0.0),
                display_align: self.align("math.display_align", Align::Center),
            },
            figures: self.figure_style(base, &text.font),
            tables: TableStyle {
                spacing: self.length("layout.tables.spacing", base, base),
                size: self.length("layout.tables.font_size", base, base),
                padding: {
                    let padding = self.text("layout.tables.cell_padding");
                    let mut lengths = padding.split_whitespace().filter_map(Length::parse);
                    let vertical = lengths
                        .next()
                        .map_or(0.3 * base, |length| length.points(base));
                    let horizontal = lengths
                        .next()
                        .map_or(vertical, |length| length.points(base));
                    (vertical, horizontal)
                },
                rule: self.rule("layout.tables.rule"),
                row_rule: self.rule("layout.tables.row_rule"),
            },
            list_indent: self.length("layout.lists.indent", base, 1.5 * base),
            list_spacing: self.length("layout.lists.item_spacing", base, 0.0),
            footnote_size: self.length("layout.footnotes.font_size", base, base),
            footnote_line_height: self.number("layout.footnotes.line_height", 1.4),
            source_scale: self.number("editor.source_scale", 0.85),
            final_empty_line: self.flag("editor.final_empty_line"),
            printed_columns: self.flag("editor.printed_columns"),
            syntax: SyntaxColors {
                keyword: self.color("editor.syntax.keyword"),
                string: self.color("editor.syntax.string"),
                number: self.color("editor.syntax.number"),
                comment: self.color("editor.syntax.comment"),
                function: self.color("editor.syntax.function"),
                type_name: self.color("editor.syntax.type"),
                operator: self.color("editor.syntax.operator"),
            },
            quotes: QuoteStyle {
                rule: self.rule("layout.quotes.rule"),
                indent: self.length("layout.quotes.indent", base, base),
            },
            text,
            headings,
        }
    }

    fn page_style(&mut self) -> PageStyle {
        let paper = self.text("layout.paper_size");
        let portrait = paper_size(&paper).unwrap_or_else(|| {
            self.report("layout.paper_size", "a paper size");
            (595.28, 841.89)
        });
        let size = if self.text("layout.orientation") == "landscape" {
            (portrait.1, portrait.0)
        } else {
            portrait
        };
        let placement = self.text("layout.design.page_numbers");
        let numbers = match placement.split_once('-') {
            Some((vertical @ ("top" | "bottom"), horizontal)) => PageNumbers::At {
                is_top: vertical == "top",
                align: Align::parse(horizontal).unwrap_or(Align::Center),
            },
            _ => PageNumbers::None,
        };

        let margins = [
            ("top", size.1),
            ("bottom", size.1),
            ("left", size.0),
            ("right", size.0),
        ]
        .map(|(side, across)| {
            let key = format!("layout.margins.{side}");
            let found = margin(&self.text(&key), across);
            if found.is_none() {
                self.report(&key, "a length, or a share of the paper such as \"10%\"");
            }
            found.unwrap_or(72.0)
        });

        PageStyle {
            size,
            margins,
            is_mirrored: self.flag("layout.margins.mirrored"),
            numbers,
            number_size: self.length("layout.design.page_number_size", 12.0, 9.0),
            title_pages: self.flag("layout.design.title_pages"),
            running_heads: self.running_heads(),
            columns: self.count("layout.columns", 1),
            column_gap: self.length("layout.column_gap", 12.0, 18.0),
        }
    }

    fn text_style(&mut self, base: f32) -> TextStyle {
        TextStyle {
            font: self.font("typography.body_font", 400, false),
            size: base,
            line_height: self.number("typography.line_height", 1.4),
            paragraph_spacing: self.length("typography.paragraph_spacing", base, 0.0),
            paragraph_indent: self.length("typography.paragraph_indent", base, 0.0),
            align: self.align("typography.text_align", Align::Justify),
            hyphenates: self.text("typography.hyphens") != "manual",
            orphans: self.count("typography.orphans", 2),
            widows: self.count("typography.widows", 2),
            indent_after_heading: self.flag("typography.indent_after_heading"),
            has_ligatures: self.ligatures(),
            color: self.color("styling.text_color"),
            accent: self.color("styling.accent_color"),
        }
    }

    fn heading_style(&mut self, base: f32) -> HeadingStyle {
        let weight = self
            .text("typography.headings.heading_weight")
            .parse()
            .unwrap_or(700);
        let font = self.font("typography.headings.heading_font", weight, false);
        let size = |reader: &mut Self, name: &str| {
            reader.length(&format!("typography.headings.{name}_size"), base, base)
        };
        let rule = self.flag("layout.design.section_rule").then(|| RuleStyle {
            width: self.length("layout.design.section_rule_width", base, 0.4),
            color: self.color("layout.design.section_rule_color"),
        });
        let section_align = self.align("typography.headings.section_align", Align::Left);
        let chapter = HeadingLevel {
            size: size(self, "chapter"),
            align: self.align("typography.headings.chapter_align", Align::Left),
            font: font.clone(),
            is_uppercase: false,
        };
        let level = |reader: &mut Self, name: &str| {
            let key = |field: &str| format!("typography.headings.{name}_{field}");
            let align_text = reader.text(&key("align"));
            let align = if align_text.is_empty() {
                section_align
            } else {
                reader.align(&key("align"), section_align)
            };
            let level_weight = reader.text(&key("weight")).parse().unwrap_or(weight);

            HeadingLevel {
                size: size(reader, name),
                align,
                font: FontChoice {
                    weight: level_weight,
                    italic: reader.text(&key("style")) == "italic",
                    ..font.clone()
                },
                is_uppercase: reader.text(&key("case")) == "uppercase",
            }
        };
        let section = level(self, "section");
        let subsection = level(self, "subsection");
        let subsubsection = level(self, "subsubsection");
        let minor = HeadingLevel {
            size: size(self, "minor"),
            align: section_align,
            font: font.clone(),
            is_uppercase: false,
        };

        HeadingStyle {
            color: self.color("typography.headings.heading_color"),
            line_height: self.number("typography.headings.heading_line_height", 1.3),
            title_size: size(self, "title"),
            part_size: size(self, "part"),
            levels: [
                chapter,
                section,
                subsection,
                subsubsection,
                minor.clone(),
                minor,
            ],
            space_before: self.length("layout.spacing.section_spacing", base, base),
            space_after: self.length("typography.headings.space_after", base, 0.5 * base),
            rule,
            font,
        }
    }

    fn code_style(&mut self, base: f32) -> CodeStyle {
        CodeStyle {
            font: self.font("typography.code.code_font", 400, false),
            inline_size: self.length("typography.code.inline_size", base, base),
            block_size: self.length("typography.code.block_size", base, base),
            block_line_height: self.number("typography.code.block_line_height", 1.4),
            background: self.color("styling.code_background"),
        }
    }

    fn figure_style(&mut self, base: f32, body_font: &FontChoice) -> FigureStyle {
        let caption_size = self.length("layout.figures.caption_size", base, base);

        FigureStyle {
            width: self.number("layout.figures.width", 0.8),
            caption_width: self.number("layout.figures.caption_width", 0.9),
            spacing: self.length("layout.figures.spacing", base, base),
            caption_font: FontChoice {
                italic: self.text("layout.figures.caption_style") == "italic",
                ..body_font.clone()
            },
            caption_size,
            caption_line_height: self.number("layout.figures.caption_line_height", 1.4),
            caption_align: self.align("layout.figures.caption_align", Align::Justify),
            caption_color: self.color("styling.caption_color"),
            label_bold: self.text("layout.figures.caption_label_weight") == "bold",
            short_centered: self.flag("layout.figures.caption_short_centered"),
            placement: self.figure_placement(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::profile::Profile;

    /// The style of a project whose profile is `settings`, over the defaults.
    fn style_with(settings: &str) -> Style {
        let root = tempfile::tempdir().expect("a temporary directory");
        let anchor = root.path().join(".beresta/profiles");
        std::fs::create_dir_all(&anchor).expect("the anchor is made");
        std::fs::write(anchor.join("article.toml"), settings).expect("the profile is written");
        let mut issues = Vec::new();
        let profile = Profile::resolve(root.path(), None, &mut issues).expect("it resolves");
        let (style, style_issues) = Style::from_profile(&profile);
        issues.extend(style_issues);
        assert!(issues.is_empty(), "{issues:?}");

        style
    }

    #[test]
    fn a_value_read_wrongly_is_reported_by_the_name_of_the_profile_built_in() {
        let mut profile = Profile::defaults();
        crate::project::profile::merge(
            &mut profile.settings,
            "[typography]\nbase_size = \"3.5ex\"\n"
                .parse()
                .expect("valid"),
        );
        let (_, issues) = Style::from_profile(&profile);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].origin, "beresta:article");
    }

    #[test]
    fn heading_levels_take_their_own_look() {
        let style = style_with(
            "[typography.headings]\n\
             heading_weight = \"600\"\n\
             chapter_align = \"center\"\n\
             section_align = \"right\"\n\
             subsection_align = \"left\"\n\
             section_style = \"italic\"\n\
             subsection_weight = \"400\"\n\
             subsubsection_case = \"uppercase\"\n",
        );
        let [chapter, section, subsection, subsubsection, minor, _] = &style.headings.levels;

        assert_eq!(chapter.align, Align::Center);
        assert_eq!((section.align, section.font.italic), (Align::Right, true));
        assert_eq!(
            (subsection.align, subsection.font.weight),
            (Align::Left, 400)
        );
        // An empty alignment follows the section's.
        assert_eq!(subsubsection.align, Align::Right);
        assert!(subsubsection.is_uppercase);
        assert_eq!((minor.font.weight, minor.font.italic), (600, false));
    }
}
