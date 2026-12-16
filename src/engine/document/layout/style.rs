//! The style: every profile value layout reads, typed and in points, read
//! once. The profile is the single source of these values and the default
//! profile holds each one, so a value missing here is a defect of the
//! defaults; a value that cannot be read is reported and its default used.

use crate::document::layout::units::{Color, Length, paper_size};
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
    /// Where the page numbers go.
    pub numbers: PageNumbers,
    /// Their size.
    pub number_size: f32,
    /// Whether Parts and chapters open on a page of their own.
    pub title_pages: bool,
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
    /// The fewest lines of a paragraph left at the foot of a page.
    pub orphans: usize,
    /// The fewest lines of a paragraph carried to the top of the next.
    pub widows: usize,
    /// The color.
    pub color: Color,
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
    /// Sizes of compiled levels 1 to 6.
    pub sizes: [f32; 6],
    /// Space above a heading.
    pub space_before: f32,
    /// Space below a heading.
    pub space_after: f32,
    /// The rule beneath levels 1 and 2, if any.
    pub rule: Option<RuleStyle>,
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
    /// The font of display integrals, when one is named; otherwise the
    /// math font draws them.
    pub integral_font: Option<FontChoice>,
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
}

impl Style {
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
    fn origin(&self) -> String {
        self.profile.file.as_ref().map_or_else(
            || "the default profile".to_owned(),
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
    fn rule(&mut self, key: &str) -> RuleStyle {
        let text = self.text(key);
        let mut parts = text.split_whitespace();
        let width = parts
            .next()
            .and_then(Length::parse)
            .map(|length| length.points(0.0));
        let color = parts.last().and_then(Color::parse);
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
                integral_font: (!self.text("math.integral_font").is_empty())
                    .then(|| self.font("math.integral_font", 400, false)),
                row_gap: self.text("math.row_gap"),
                inline_size: base * self.number("math.inline_scale", 1.0),
                display_size: base * self.number("math.display_scale", 1.0),
                spacing: self.length("layout.spacing.equation_spacing", base, base),
                number_inset: self.length("equations.number_inset", base, 0.0),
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

        PageStyle {
            size,
            margins: ["top", "bottom", "left", "right"]
                .map(|side| self.length(&format!("layout.margins.{side}"), 12.0, 72.0)),
            numbers,
            number_size: self.length("layout.design.page_number_size", 12.0, 9.0),
            title_pages: self.flag("layout.design.title_pages"),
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
            color: self.color("styling.text_color"),
        }
    }

    fn heading_style(&mut self, base: f32) -> HeadingStyle {
        let weight = self
            .text("typography.headings.heading_weight")
            .parse()
            .unwrap_or(700);
        let size = |reader: &mut Self, name: &str| {
            reader.length(&format!("typography.headings.{name}_size"), base, base)
        };
        let minor = size(self, "minor");
        let rule = self.flag("layout.design.section_rule").then(|| RuleStyle {
            width: self.length("layout.design.section_rule_width", base, 0.4),
            color: self.color("layout.design.section_rule_color"),
        });

        HeadingStyle {
            font: self.font("typography.headings.heading_font", weight, false),
            color: self.color("typography.headings.heading_color"),
            line_height: self.number("typography.headings.heading_line_height", 1.3),
            title_size: size(self, "title"),
            part_size: size(self, "part"),
            sizes: [
                size(self, "chapter"),
                size(self, "section"),
                size(self, "subsection"),
                size(self, "subsubsection"),
                minor,
                minor,
            ],
            space_before: self.length("layout.spacing.section_spacing", base, base),
            space_after: self.length("typography.headings.space_after", base, 0.5 * base),
            rule,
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
        }
    }
}
