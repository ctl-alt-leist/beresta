//! Setting a math tree as a box, from an OpenType math font: TeX's rules
//! for scripts, fractions, radicals, delimiters, accents, and operators,
//! with every distance read from the font's MATH table.

use std::sync::Arc;

use rustybuzz::ttf_parser::{Face, GlyphId, OutlineBuilder, math};

use crate::document::layout::fonts::{FontBook, FontId};
use crate::document::layout::pages::{Glyph, GlyphRun, Item};
use crate::document::layout::style::{FontChoice, RuleStyle};
use crate::document::layout::text::{Setter, TextLook};
use crate::document::layout::units::{Color, Length};
use crate::document::math::symbols::{Class, plain_letter, takes_limits};
use crate::document::math::tree::{Node, StyleChoice, TableKind};

/// The space between a large operator's ink and a script beside it, in
/// ems of the operator's size.
const OPERATOR_SCRIPT_GAP: f32 = 0.08;

/// The color an unreadable command is shown in.
const ERROR_COLOR: Color = Color {
    red: 0xb0,
    green: 0x00,
    blue: 0x20,
};

/// Something drawn in a math box, placed from the box's origin on its
/// baseline, y growing up.
#[derive(Clone, Debug, PartialEq)]
pub enum MathItem {
    /// Glyphs with their baseline's left end at `(x, y)`.
    Run {
        /// Across.
        x: f32,
        /// Up.
        y: f32,
        /// The glyphs.
        run: GlyphRun,
    },
    /// A filled rectangle with its bottom-left corner at `(x, y)`.
    Rule {
        /// Across.
        x: f32,
        /// Up.
        y: f32,
        /// Its width.
        width: f32,
        /// Its height.
        height: f32,
        /// Its color.
        color: Color,
    },
    /// The outline of a box, drawn only when outlines are asked for, to
    /// show where the typesetter put things: its left end on the baseline
    /// at `(x, y)`.
    Outline {
        /// Across.
        x: f32,
        /// Up.
        y: f32,
        /// Its width.
        width: f32,
        /// How far it rises above its baseline.
        ascent: f32,
        /// How far it falls below.
        descent: f32,
        /// Its color.
        color: Color,
    },
}

impl MathItem {
    /// The item moved right by `dx` and up by `dy`.
    fn moved(self, dx: f32, dy: f32) -> Self {
        match self {
            Self::Run { x, y, run } => Self::Run {
                x: x + dx,
                y: y + dy,
                run,
            },
            Self::Rule {
                x,
                y,
                width,
                height,
                color,
            } => Self::Rule {
                x: x + dx,
                y: y + dy,
                width,
                height,
                color,
            },
            Self::Outline {
                x,
                y,
                width,
                ascent,
                descent,
                color,
            } => Self::Outline {
                x: x + dx,
                y: y + dy,
                width,
                ascent,
                descent,
                color,
            },
        }
    }
}

/// Set math: its extent around its baseline and what it draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MathBox {
    /// Its width.
    pub width: f32,
    /// How far it rises above the baseline.
    pub ascent: f32,
    /// How far it falls below.
    pub descent: f32,
    /// How far its last glyph leans past its width.
    pub italic: f32,
    /// What it draws.
    pub items: Vec<MathItem>,
    /// Where a single glyph's strokes are, kept for a large operator so its
    /// scripts can stand beside the stroke rather than beside the box.
    ink: Option<Ink>,
}

/// The edges of a glyph's ink as straight segments, in points from its
/// box's origin, y up.
#[derive(Clone, Debug, Default, PartialEq)]
struct Ink {
    segments: Vec<((f32, f32), (f32, f32))>,
}

impl Ink {
    /// How far right the ink reaches between the heights `low` and `high`,
    /// or `None` when no stroke crosses that band.
    fn right(&self, low: f32, high: f32) -> Option<f32> {
        let inside = |y: f32| (low..=high).contains(&y);

        self.segments
            .iter()
            .flat_map(|&((x1, y1), (x2, y2))| {
                // A segment is straight, so its rightmost point within the
                // band is an end, or where it crosses the band's edge.
                let crossing = |y: f32| {
                    let is_crossed =
                        (y1.min(y2)..=y1.max(y2)).contains(&y) && (y2 - y1).abs() > f32::EPSILON;
                    is_crossed.then(|| x1 + (x2 - x1) * (y - y1) / (y2 - y1))
                };
                [
                    inside(y1).then_some(x1),
                    inside(y2).then_some(x2),
                    crossing(low),
                    crossing(high),
                ]
            })
            .flatten()
            .reduce(f32::max)
    }
}

/// Collects a glyph's outline as straight segments, curves cut into short
/// chords, scaled to points and moved to where the glyph is set.
struct InkPen {
    segments: Vec<((f32, f32), (f32, f32))>,
    start: (f32, f32),
    last: (f32, f32),
    scale: f32,
    origin: (f32, f32),
}

impl InkPen {
    /// Chords a curve is cut into: enough that the ink's edge is within a
    /// small fraction of a stroke.
    const CHORDS: u16 = 12;

    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.origin.0 + x * self.scale,
            self.origin.1 + y * self.scale,
        )
    }

    fn to(&mut self, point: (f32, f32)) {
        self.segments.push((self.last, point));
        self.last = point;
    }

    fn curve(&mut self, at: impl Fn(f32) -> (f32, f32)) {
        for step in 1..=Self::CHORDS {
            self.to(at(f32::from(step) / f32::from(Self::CHORDS)));
        }
    }
}

impl OutlineBuilder for InkPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.point(x, y);
        self.last = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let point = self.point(x, y);
        self.to(point);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.last, self.point(x1, y1), self.point(x, y));
        self.curve(|t| {
            let u = 1.0 - t;
            (
                u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
            )
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (
            self.last,
            self.point(x1, y1),
            self.point(x2, y2),
            self.point(x, y),
        );
        // The cubic's Bernstein weights at t.
        self.curve(|t| {
            let rest = 1.0 - t;
            let weights = [
                rest * rest * rest,
                3.0 * rest * rest * t,
                3.0 * rest * t * t,
                t * t * t,
            ];
            let points = [p0, p1, p2, p3];
            weights
                .iter()
                .zip(points)
                .fold((0.0, 0.0), |(x, y), (weight, point)| {
                    (x + weight * point.0, y + weight * point.1)
                })
        });
    }

    fn close(&mut self) {
        let start = self.start;
        self.to(start);
    }
}

impl MathBox {
    /// The page items of this box with its baseline's left end at `(x, baseline)`,
    /// in page coordinates, y down.
    #[must_use]
    pub fn page_items(self, x: f32, baseline: f32) -> Vec<Item> {
        let mut items = Vec::with_capacity(self.items.len());

        for item in self.items {
            match item {
                MathItem::Run { x: run_x, y, run } => items.push(Item::Text {
                    origin: (x + run_x, baseline - y),
                    run,
                }),
                MathItem::Rule {
                    x: rule_x,
                    y,
                    width,
                    height,
                    color,
                } => items.push(Item::Fill {
                    origin: (x + rule_x, baseline - y - height),
                    size: (width, height),
                    color,
                }),
                MathItem::Outline {
                    x: box_x,
                    y,
                    width,
                    ascent,
                    descent,
                    color,
                } => {
                    let style = RuleStyle { width: 0.2, color };
                    let (left, right) = (x + box_x, x + box_x + width);
                    let (top, base, bottom) =
                        (baseline - y - ascent, baseline - y, baseline - y + descent);
                    for (from, to) in [
                        ((left, top), (right, top)),
                        ((left, bottom), (right, bottom)),
                        ((left, top), (left, bottom)),
                        ((right, top), (right, bottom)),
                        ((left, base), (right, base)),
                    ] {
                        items.push(Item::Rule { from, to, style });
                    }
                }
            }
        }

        items
    }

    /// Puts `other` in this box with its origin at `(x, y)`.
    fn place(&mut self, other: Self, x: f32, y: f32) {
        self.ascent = self.ascent.max(other.ascent + y);
        self.descent = self.descent.max(other.descent - y);
        self.width = self.width.max(x + other.width);
        self.items
            .extend(other.items.into_iter().map(|item| item.moved(x, y)));
    }

    /// Appends `other` after this box's width, on the same baseline.
    fn append(&mut self, other: Self) {
        let x = self.width;
        self.italic = other.italic;
        self.place(other, x, 0.0);
    }

    fn rule(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        self.items.push(MathItem::Rule {
            x,
            y,
            width,
            height,
            color,
        });
        self.ascent = self.ascent.max(y + height);
        self.descent = self.descent.max(-y);
        self.width = self.width.max(x + width);
    }
}

/// TeX's four styles, each cramped or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mode {
    level: u8,
    is_cramped: bool,
}

impl Mode {
    const DISPLAY: Self = Self {
        level: 0,
        is_cramped: false,
    };
    const TEXT: Self = Self {
        level: 1,
        is_cramped: false,
    };

    fn is_display(self) -> bool {
        self.level == 0
    }

    fn superscript(self) -> Self {
        Self {
            level: if self.level < 2 { 2 } else { 3 },
            ..self
        }
    }

    fn subscript(self) -> Self {
        Self {
            is_cramped: true,
            ..self.superscript()
        }
    }

    fn numerator(self) -> Self {
        Self {
            level: (self.level + 1).clamp(1, 3),
            ..self
        }
    }

    fn denominator(self) -> Self {
        Self {
            is_cramped: true,
            ..self.numerator()
        }
    }

    fn cramped(self) -> Self {
        Self {
            is_cramped: true,
            ..self
        }
    }

    fn chosen(self, choice: StyleChoice) -> Self {
        let level = match choice {
            StyleChoice::Display => 0,
            StyleChoice::Text => 1,
            StyleChoice::Script => 2,
        };

        Self { level, ..self }
    }
}

/// The least room between a base and the accent over it, as a fraction
/// of the size: what the books set, a little more than STIX Two Math's own.
const ACCENT_CLEARANCE: f32 = 0.09;

/// A letter as the letter font draws it, its measures in points.
struct Letter {
    /// The letter font's face, italic or upright.
    font: FontId,
    /// The glyph.
    glyph: u16,
    /// The letter itself, as text.
    plain: char,
    /// Whether it is the italic.
    is_italic: bool,
    /// How far it advances.
    advance: f32,
    /// How high its ink rises.
    ascent: f32,
    /// How deep its ink falls.
    descent: f32,
    /// Where its ink ends on the right.
    right: f32,
    /// Where an accent over it centers.
    accent_at: f32,
}

/// What a typesetter needs from the document: its fonts, the math font,
/// the text font for `\text`, the size, and the color.
pub struct MathSettings {
    /// The math font.
    pub math_font: FontId,
    /// The font of display integrals, when one is wanted slimmer than the
    /// math font's own.
    pub integral_font: Option<FontId>,
    /// The font of `\text`.
    pub text_font: FontChoice,
    /// The font the letters are drawn from, the italic Latin and Greek
    /// letters in its italic and the Greek capitals upright, so they match
    /// the text; none draws them from the math font.
    pub letter_font: Option<FontChoice>,
    /// The size of text-style math, in points.
    pub size: f32,
    /// The color.
    pub color: Color,
}

/// Sets TeX math in a box.
pub struct Typesetter<'a> {
    book: &'a mut FontBook,
    settings: &'a MathSettings,
    data: Arc<Vec<u8>>,
    index: u32,
    /// What went wrong while setting, each a sentence, such as a command
    /// that is not known.
    pub errors: Vec<String>,
    /// Whether to outline every atom's box and every glyph's ink, to see
    /// where things were put.
    pub outlines: bool,
}

/// The color of an atom's outline.
const ATOM_OUTLINE: Color = Color {
    red: 0x20,
    green: 0x60,
    blue: 0xd0,
};

/// The color of a glyph's ink outline.
const INK_OUTLINE: Color = Color {
    red: 0xe0,
    green: 0x40,
    blue: 0x40,
};

/// The font's face and math table, read from its data for one equation.
struct MathFace<'f> {
    face: Face<'f>,
    math: math::Table<'f>,
    constants: math::Constants<'f>,
    units: f32,
}

impl<'a> Typesetter<'a> {
    /// A typesetter with the document's fonts.
    pub fn new(book: &'a mut FontBook, settings: &'a MathSettings) -> Self {
        let loaded = book.get(settings.math_font);
        let data = Arc::clone(&loaded.data);
        let index = loaded.index;

        Self {
            book,
            settings,
            data,
            index,
            errors: Vec::new(),
            outlines: false,
        }
    }

    /// The height of the math axis above the baseline, in points, at the
    /// settings' size: where fraction rules and centered symbols sit.
    #[must_use]
    pub fn axis(&self) -> f32 {
        let axis = Face::parse(&self.data, self.index)
            .ok()
            .and_then(|face| face.tables().math)
            .and_then(|math| math.constants)
            .map_or(0.0, |constants| {
                let units = Face::parse(&self.data, self.index)
                    .map_or(1000.0, |face| f32::from(face.units_per_em()));
                f32::from(constants.axis_height().value) / units * self.settings.size
            });

        axis
    }

    /// `nodes` set in display style when `is_display`, else in text style.
    pub fn set(&mut self, nodes: &[Node], is_display: bool) -> MathBox {
        let data = Arc::clone(&self.data);
        let face = Face::parse(&data, self.index).ok();
        let math_face = face.and_then(|face| {
            let math = face.tables().math?;
            let constants = math.constants?;
            let units = f32::from(face.units_per_em());
            Some(MathFace {
                face,
                math,
                constants,
                units,
            })
        });
        let mode = if is_display {
            Mode::DISPLAY
        } else {
            Mode::TEXT
        };

        if let Some(font) = math_face {
            Setting {
                typesetter: self,
                font: &font,
            }
            .list(nodes, mode)
        } else {
            self.errors
                .push("the math font has no MATH table, so math is not set".to_owned());
            MathBox::default()
        }
    }
}

/// One equation being set.
struct Setting<'s, 'a, 'f> {
    typesetter: &'s mut Typesetter<'a>,
    font: &'s MathFace<'f>,
}

impl Setting<'_, '_, '_> {
    // ========================================================================
    // Measures
    // ========================================================================

    fn size(&self, mode: Mode) -> f32 {
        let constants = &self.font.constants;
        let scale = match mode.level {
            0 | 1 => 1.0,
            2 => f32::from(constants.script_percent_scale_down()) / 100.0,
            _ => f32::from(constants.script_script_percent_scale_down()) / 100.0,
        };

        self.typesetter.settings.size * scale
    }

    /// A font distance in points at `mode`'s size.
    fn points(&self, value: impl Into<f32>, mode: Mode) -> f32 {
        value.into() / self.font.units * self.size(mode)
    }

    fn constant(&self, value: math::MathValue<'_>, mode: Mode) -> f32 {
        self.points(value.value, mode)
    }

    fn axis(&self, mode: Mode) -> f32 {
        self.constant(self.font.constants.axis_height(), mode)
    }

    // ========================================================================
    // Glyphs
    // ========================================================================

    fn glyph_run(&self, id: GlyphId, text: String, mode: Mode, advance: f32) -> GlyphRun {
        let size = self.size(mode);
        let length = text.len();

        GlyphRun {
            font: self.typesetter.settings.math_font,
            size,
            color: self.typesetter.settings.color,
            text,
            glyphs: vec![Glyph {
                id: id.0,
                advance: advance / size,
                x_offset: 0.0,
                y_offset: 0.0,
                text_range: 0..length,
            }],
        }
    }

    /// A glyph of the math font as a box.
    fn glyph_box(&self, id: GlyphId, text: String, mode: Mode) -> MathBox {
        let face = &self.font.face;
        let advance = self.points(face.glyph_hor_advance(id).unwrap_or(0), mode);
        let (ascent, descent) = face.glyph_bounding_box(id).map_or((0.0, 0.0), |bounds| {
            (
                self.points(bounds.y_max, mode),
                -self.points(bounds.y_min, mode),
            )
        });
        let italic = self
            .font
            .math
            .glyph_info
            .and_then(|info| info.italic_corrections)
            .and_then(|corrections| corrections.get(id))
            .map_or(0.0, |correction| self.points(correction.value, mode));
        let run = self.glyph_run(id, text, mode, advance);
        let mut items = vec![MathItem::Run {
            x: 0.0,
            y: 0.0,
            run,
        }];
        if self.typesetter.outlines
            && let Some(bounds) = face.glyph_bounding_box(id)
        {
            let left = self.points(bounds.x_min, mode);
            items.push(MathItem::Outline {
                x: left,
                y: 0.0,
                width: self.points(bounds.x_max, mode) - left,
                ascent,
                descent,
                color: INK_OUTLINE,
            });
        }

        MathBox {
            width: advance,
            ascent,
            descent,
            italic,
            items,
            ink: None,
        }
    }

    /// A character as a box: a letter from the letter font when one is set
    /// and has it, anything else from the math font, or from the text font
    /// when the math font lacks it.
    fn character(&mut self, character: char, mode: Mode) -> MathBox {
        let letter = self.letter(character, mode);
        match (letter, self.font.face.glyph_index(character)) {
            (Some(letter), _) => letter,
            (None, Some(id)) => self.glyph_box(id, character.to_string(), mode),
            (None, None) => self.text(&character.to_string(), mode, self.typesetter.settings.color),
        }
    }

    /// A math letter drawn from the letter font, its height and depth from
    /// its ink, and its italic correction how far its ink leans past its
    /// advance, since a text font carries no such table. None when no letter
    /// font is set, the character is not a letter it draws, or it lacks it.
    fn letter(&mut self, character: char, mode: Mode) -> Option<MathBox> {
        let letter = self.letter_glyph(character, mode)?;
        let size = self.size(mode);
        let text = letter.plain.to_string();
        let run = GlyphRun {
            font: letter.font,
            size,
            color: self.typesetter.settings.color,
            glyphs: vec![Glyph {
                id: letter.glyph,
                advance: letter.advance / size,
                x_offset: 0.0,
                y_offset: 0.0,
                text_range: 0..text.len(),
            }],
            text,
        };

        Some(MathBox {
            width: letter.advance,
            ascent: letter.ascent,
            descent: letter.descent,
            italic: if letter.is_italic {
                (letter.right - letter.advance).max(0.0)
            } else {
                0.0
            },
            items: vec![MathItem::Run {
                x: 0.0,
                y: 0.0,
                run,
            }],
            ink: None,
        })
    }

    /// The glyph the letter font draws `character` with, and its measures
    /// in points, when it draws it.
    fn letter_glyph(&mut self, character: char, mode: Mode) -> Option<Letter> {
        let choice = self.typesetter.settings.letter_font.as_ref()?;
        let (plain, is_italic) = plain_letter(character)?;
        let choice = if is_italic {
            choice.italic()
        } else {
            choice.clone()
        };
        let font = self.typesetter.book.resolve(&choice)?;
        let loaded = self.typesetter.book.get(font);
        let face = Face::parse(&loaded.data, loaded.index).ok()?;
        let glyph = face.glyph_index(plain)?;
        let scale = self.size(mode) / f32::from(face.units_per_em());
        let advance = f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale;
        let bounds = face.glyph_bounding_box(glyph);
        let (left, right, ascent, descent) = bounds.map_or((0.0, advance, 0.0, 0.0), |bounds| {
            (
                f32::from(bounds.x_min) * scale,
                f32::from(bounds.x_max) * scale,
                f32::from(bounds.y_max) * scale,
                -f32::from(bounds.y_min) * scale,
            )
        });
        // The middle of the ink is the middle at half its height; the top of
        // a slanted letter, where an accent sits, is further along the slant.
        let slant = (-face.italic_angle()).to_radians().tan();
        let accent_at = f32::midpoint(left, right) + slant * 0.5 * (ascent + descent);

        Some(Letter {
            font,
            glyph: glyph.0,
            plain,
            is_italic,
            advance,
            ascent,
            descent,
            right,
            accent_at,
        })
    }

    /// A script letter in its round-hand form: the font's first stylistic
    /// set, where STIX Two Math and fonts like it keep those forms, or the
    /// script letter itself when the font has no such alternate.
    fn round_hand(&mut self, character: char, mode: Mode) -> MathBox {
        let alternate = rustybuzz::Face::from_slice(&self.typesetter.data, self.typesetter.index)
            .and_then(|face| {
                let mut buffer = rustybuzz::UnicodeBuffer::new();
                buffer.push_str(&character.to_string());
                let feature =
                    rustybuzz::Feature::new(rustybuzz::ttf_parser::Tag::from_bytes(b"ss01"), 1, ..);
                let shaped = rustybuzz::shape(&face, &[feature], buffer);
                let id = shaped.glyph_infos().first().map(|info| info.glyph_id)?;
                let plain = self.font.face.glyph_index(character)?;
                u16::try_from(id)
                    .ok()
                    .map(GlyphId)
                    .filter(|id| *id != plain)
            });

        match alternate {
            Some(id) => self.glyph_box(id, character.to_string(), mode),
            None => self.character(character, mode),
        }
    }

    /// Text in the text font, upright.
    fn text(&mut self, text: &str, mode: Mode, color: Color) -> MathBox {
        let look = TextLook {
            font: self.typesetter.settings.text_font.clone(),
            size: self.size(mode),
            color,
            rise: 0.0,
        };
        let runs = Setter {
            book: &mut *self.typesetter.book,
            hyphenates: false,
        }
        .shape(text, &look);
        let mut set = MathBox::default();
        for run in runs {
            let loaded = self.typesetter.book.get(run.font);
            let width = run.width();
            let item = MathBox {
                width,
                ascent: loaded.ascent * run.size * 0.8,
                descent: loaded.descent * run.size * 0.8,
                italic: 0.0,
                items: vec![MathItem::Run {
                    x: 0.0,
                    y: 0.0,
                    run,
                }],
                ink: None,
            };
            set.append(item);
        }

        set
    }

    /// A glyph grown to at least `target` along one axis: the first variant
    /// long enough, else an assembly of the glyph's parts, else its largest variant.
    fn stretched(
        &mut self,
        character: char,
        target: f32,
        is_horizontal: bool,
        mode: Mode,
    ) -> MathBox {
        let base = self.font.face.glyph_index(character);
        let constructions = self.font.math.variants.and_then(|variants| {
            let table = if is_horizontal {
                variants.horizontal_constructions
            } else {
                variants.vertical_constructions
            };
            base.and_then(|id| table.get(id))
                .map(|construction| (construction, variants.min_connector_overlap))
        });

        match (base, constructions) {
            (Some(_), Some((construction, overlap))) => {
                let variant = construction
                    .variants
                    .into_iter()
                    .find(|variant| self.points(variant.advance_measurement, mode) >= target);
                match (variant, construction.assembly) {
                    (Some(variant), _) => {
                        self.glyph_box(variant.variant_glyph, character.to_string(), mode)
                    }
                    (None, Some(assembly)) => {
                        self.assemble(&assembly, overlap, target, is_horizontal, character, mode)
                    }
                    (None, None) => match construction.variants.into_iter().last() {
                        Some(variant) => {
                            self.glyph_box(variant.variant_glyph, character.to_string(), mode)
                        }
                        None => self.character(character, mode),
                    },
                }
            }
            _ => self.character(character, mode),
        }
    }

    /// Parts laid end to end, the extenders repeated until the whole reaches `target`.
    fn assemble(
        &mut self,
        assembly: &math::GlyphAssembly<'_>,
        overlap: u16,
        target: f32,
        is_horizontal: bool,
        character: char,
        mode: Mode,
    ) -> MathBox {
        let parts: Vec<math::GlyphPart> = assembly.parts.into_iter().collect();
        let least_overlap = self.points(overlap, mode);
        // Neighboring parts may overlap by as much as the shorter of the two
        // connectors that meet, so the joins can absorb the excess length.
        let most_overlap = parts
            .windows(2)
            .map(|pair| {
                self.points(
                    pair[0]
                        .end_connector_length
                        .min(pair[1].start_connector_length),
                    mode,
                )
            })
            .fold(f32::MAX, f32::min);
        let measure = |repeats: usize| -> (f32, f32) {
            let mut advances = 0.0;
            let mut count = 0_u16;
            for part in &parts {
                let times = if part.part_flags.extender() {
                    repeats
                } else {
                    1
                };
                for _ in 0..times {
                    advances += self.points(part.full_advance, mode);
                    count += 1;
                }
            }
            (advances, f32::from(count.saturating_sub(1)))
        };
        // The fewest extenders that reach the target with the joins as tight
        // as they may be.
        let mut repeats = 0;
        while repeats < 64 && {
            let (advances, joins) = measure(repeats);
            advances - joins * least_overlap < target
        } {
            repeats += 1;
        }
        // Then the overlap that makes the assembly exactly as long as the target.
        let (advances, joins) = measure(repeats);
        let overlap = if joins > 0.0 {
            ((advances - target) / joins).clamp(least_overlap, most_overlap.max(least_overlap))
        } else {
            0.0
        };
        let mut set = MathBox::default();
        let mut position = 0.0;
        let mut first = true;
        // Vertical parts run from the bottom up, horizontal ones from the left.
        for part in &parts {
            let times = if part.part_flags.extender() {
                repeats
            } else {
                1
            };
            for _ in 0..times {
                if !first {
                    position -= overlap;
                }
                first = false;
                let piece = self.glyph_box(part.glyph_id, character.to_string(), mode);
                let advance = self.points(part.full_advance, mode);
                if is_horizontal {
                    set.place(piece, position, 0.0);
                } else {
                    let bottom_offset = piece.descent;
                    set.place(piece, 0.0, position + bottom_offset);
                }
                position += advance;
            }
        }
        if !is_horizontal {
            // The assembly stands on the baseline; its callers center it.
            set.descent = 0.0;
            set.ascent = position;
        }

        set
    }

    /// A delimiter grown around a content with `ascent` and `descent`,
    /// centered on the axis, as TeX sizes `\left` and `\right`.
    fn delimiter(
        &mut self,
        delimiter: Option<char>,
        ascent: f32,
        descent: f32,
        mode: Mode,
    ) -> MathBox {
        let size = self.size(mode);
        let axis = self.axis(mode);
        let extent = (ascent - axis).max(descent + axis);
        let target = (2.0 * extent * 0.901).max(2.0 * extent - 0.5 * size);
        let null_space = 0.12 * size;

        match delimiter {
            Some(character) => {
                let glyph = self.stretched(character, target, false, mode);
                self.centered_on_axis(glyph, mode)
            }
            None => MathBox {
                width: null_space,
                ..MathBox::default()
            },
        }
    }

    fn centered_on_axis(&self, glyph: MathBox, mode: Mode) -> MathBox {
        let shift = self.axis(mode) - 0.5 * (glyph.ascent - glyph.descent);
        let mut centered = MathBox::default();
        centered.place(glyph, 0.0, shift);

        centered
    }

    // ========================================================================
    // Lists
    // ========================================================================

    fn list(&mut self, nodes: &[Node], mode: Mode) -> MathBox {
        let mut mode = mode;
        let mut atoms: Vec<(MathBox, Option<Class>)> = Vec::new();

        for node in nodes {
            match node {
                Node::Style(choice) => mode = mode.chosen(*choice),
                Node::Space(ems) => atoms.push((
                    MathBox {
                        width: ems * self.size(mode),
                        ..MathBox::default()
                    },
                    None,
                )),
                _ => {
                    let mut set = self.node(node, mode);
                    if self.typesetter.outlines {
                        set.items.push(MathItem::Outline {
                            x: 0.0,
                            y: 0.0,
                            width: set.width,
                            ascent: set.ascent,
                            descent: set.descent,
                            color: ATOM_OUTLINE,
                        });
                    }
                    atoms.push((set, Some(class_of_node(node))));
                }
            }
        }
        reclassify_binaries(&mut atoms);

        let mut set = MathBox::default();
        let mut previous: Option<Class> = None;
        for (atom, class) in atoms {
            if let (Some(left), Some(right)) = (previous, class) {
                let mu = spacing(left, right, mode.level <= 1);
                set.width += mu / 18.0 * self.size(mode);
            }
            if class.is_some() {
                previous = class;
            }
            set.append(atom);
        }

        set
    }

    #[allow(clippy::too_many_lines, reason = "one arm per kind of node")]
    fn node(&mut self, node: &Node, mode: Mode) -> MathBox {
        match node {
            Node::Atom(character, class) => {
                if *class == Class::Operator {
                    self.large_operator(*character, mode)
                } else {
                    self.character(*character, mode)
                }
            }
            Node::RoundHand(character) => self.round_hand(*character, mode),
            Node::Text(text) => self.text(text, mode, self.typesetter.settings.color),
            Node::Operator(name, _) => {
                let mut set = MathBox::default();
                for character in name.chars() {
                    let glyph = if character == ' ' {
                        MathBox {
                            width: 3.0 / 18.0 * self.size(mode),
                            ..MathBox::default()
                        }
                    } else {
                        self.character(character, mode)
                    };
                    set.append(glyph);
                }
                set.italic = 0.0;
                set
            }
            Node::Group(nodes) => {
                let mut set = self.list(nodes, mode);
                // A group is one atom: what leans out of it stays its own.
                if nodes.len() != 1 {
                    set.italic = 0.0;
                }
                set
            }
            Node::Scripts {
                base,
                sub,
                sup,
                primes,
                limits,
            } => self.scripts(base, sub.as_deref(), sup.as_deref(), *primes, *limits, mode),
            Node::Fraction {
                numerator,
                denominator,
                style,
                has_rule,
                delimiters,
            } => {
                let fraction = self.fraction(numerator, denominator, *style, *has_rule, mode);
                match delimiters {
                    Some((left, right)) => self.wrap(fraction, Some(*left), Some(*right), mode),
                    None => fraction,
                }
            }
            Node::Radical { index, radicand } => self.radical(index.as_deref(), radicand, mode),
            Node::Delimited {
                left,
                parts,
                middles,
                right,
            } => self.delimited(*left, parts, middles, *right, mode),
            Node::Sized(character, size, _) => {
                let target = [1.2, 1.8, 2.4, 3.0][usize::from(size.saturating_sub(1)).min(3)]
                    * self.size(mode);
                let glyph = self.stretched(*character, target, false, mode);
                self.centered_on_axis(glyph, mode)
            }
            Node::Accent {
                accent,
                is_wide,
                base,
            } => self.accent(*accent, *is_wide, base, mode),
            Node::Stack {
                base,
                over,
                under,
                brace,
            } => self.stack(base, over.as_deref(), under.as_deref(), *brace, mode),
            Node::Table {
                kind,
                rows,
                gaps,
                delimiters,
            } => {
                let table = self.table(*kind, rows, gaps, mode);
                match delimiters {
                    (None, None) => table,
                    (left, right) => self.wrap(table, *left, *right, mode),
                }
            }
            Node::Phantom(inner) => {
                let set = self.node(inner, mode);
                MathBox {
                    items: Vec::new(),
                    ..set
                }
            }
            Node::Error(text) => {
                self.typesetter
                    .errors
                    .push(format!("the math command {text} is not known"));
                self.text(text, mode, ERROR_COLOR)
            }
            Node::Space(ems) => MathBox {
                width: ems * self.size(mode),
                ..MathBox::default()
            },
            Node::Style(_) => MathBox::default(),
        }
    }

    // ========================================================================
    // Constructions
    // ========================================================================

    fn large_operator(&mut self, character: char, mode: Mode) -> MathBox {
        let integral = mode
            .is_display()
            .then(|| self.display_integral(character, mode))
            .flatten();
        let glyph = if let Some(integral) = integral {
            integral
        } else if mode.is_display() {
            let minimum = self.points(self.font.constants.display_operator_min_height(), mode);
            self.stretched(character, minimum, false, mode)
        } else {
            self.character(character, mode)
        };

        let mut centered = self.centered_on_axis_keeping_italic(glyph, mode);
        centered.ink = self.ink_of(&centered);

        centered
    }

    /// The ink of a box that draws one glyph, from whichever font draws it.
    fn ink_of(&self, set: &MathBox) -> Option<Ink> {
        let mut runs = set.items.iter().filter_map(|item| match item {
            MathItem::Run { x, y, run } => Some((*x, *y, run)),
            _ => None,
        });
        let only = match (runs.next(), runs.next()) {
            (Some(run), None) => Some(run),
            _ => None,
        };

        only.filter(|(_, _, run)| run.glyphs.len() == 1)
            .and_then(|(x, y, run)| {
                let loaded = self.typesetter.book.get(run.font);
                let face = Face::parse(&loaded.data, loaded.index).ok()?;
                let mut pen = InkPen {
                    segments: Vec::new(),
                    start: (0.0, 0.0),
                    last: (0.0, 0.0),
                    scale: run.size / f32::from(face.units_per_em()),
                    origin: (x, y),
                };
                face.outline_glyph(GlyphId(run.glyphs[0].id), &mut pen)
                    .map(|_| Ink {
                        segments: pen.segments,
                    })
            })
    }

    /// A display integral from the integral font, when the settings name
    /// one that draws `character`. Such a font has no math table, so the
    /// box is its ink with even side bearings, and no italic correction:
    /// its scripts are placed by the ink.
    fn display_integral(&self, character: char, mode: Mode) -> Option<MathBox> {
        let font = self
            .typesetter
            .settings
            .integral_font
            .filter(|_| is_integral(character))?;
        let loaded = self.typesetter.book.get(font);
        let face = Face::parse(&loaded.data, loaded.index).ok()?;
        let id = face.glyph_index(character)?;
        let bounds = face.glyph_bounding_box(id)?;
        let size = self.size(mode);
        let scale = size / f32::from(face.units_per_em());
        let bearing = f32::from(bounds.x_min).max(0.0);
        let width = (f32::from(bounds.x_max) + bearing) * scale;
        let run = GlyphRun {
            font,
            size,
            color: self.typesetter.settings.color,
            text: character.to_string(),
            glyphs: vec![Glyph {
                id: id.0,
                advance: width / size,
                x_offset: 0.0,
                y_offset: 0.0,
                text_range: 0..character.len_utf8(),
            }],
        };

        Some(MathBox {
            width,
            ascent: f32::from(bounds.y_max) * scale,
            descent: -f32::from(bounds.y_min) * scale,
            italic: 0.0,
            items: vec![MathItem::Run {
                x: 0.0,
                y: 0.0,
                run,
            }],
            ink: None,
        })
    }

    fn centered_on_axis_keeping_italic(&self, glyph: MathBox, mode: Mode) -> MathBox {
        let italic = glyph.italic;
        let mut centered = self.centered_on_axis(glyph, mode);
        centered.italic = italic;

        centered
    }

    fn scripts(
        &mut self,
        base: &Node,
        sub: Option<&Node>,
        sup: Option<&Node>,
        primes: usize,
        limits: Option<bool>,
        mode: Mode,
    ) -> MathBox {
        let base_box = self.node(base, mode);
        // A math font draws its primes raised and small already, so they are
        // set at the base's own size: shrunk and lifted again as a
        // superscript, they would float above the letter.
        let prime_box = (primes > 0).then(|| {
            let atoms: Vec<Node> = prime_characters(primes)
                .map(|prime| Node::Atom(prime, Class::Ordinary))
                .collect();
            self.list(&atoms, mode)
        });
        let is_operator = matches!(class_of_node(base), Class::Operator);
        let default_limits = match base {
            Node::Atom(character, Class::Operator) => takes_limits(*character) && mode.is_display(),
            Node::Operator(_, takes) => *takes && mode.is_display(),
            Node::Stack { brace: Some(_), .. } => true,
            _ => false,
        };
        let superscript = sup.map(|node| self.node(node, mode.superscript()));
        let subscript = sub.map(|node| self.node(node, mode.subscript()));

        let takes_limits = limits.unwrap_or(default_limits)
            && (is_operator || matches!(base, Node::Stack { .. }))
            && prime_box.is_none();
        if takes_limits {
            self.limits(base_box, subscript, superscript, mode)
        } else {
            self.attach(
                base_box,
                Scripts {
                    sub: subscript,
                    sup: superscript,
                    primes: prime_box,
                },
                // An operator is a box to TeX, enlarged or named, so its
                // scripts follow its top and bottom, not a letter's shifts.
                is_single_glyph(base) && !is_operator,
                is_operator,
                mode,
            )
        }
    }

    fn attach(
        &mut self,
        base: MathBox,
        scripts: Scripts,
        is_glyph: bool,
        is_operator: bool,
        mode: Mode,
    ) -> MathBox {
        let Scripts { sub, sup, primes } = scripts;
        let mut base = base;
        let ink = base.ink.take();
        let constants = self.font.constants;
        let script_mode = mode.superscript();
        let italic = base.italic;
        let base_width = base.width;
        let base_ascent = base.ascent;
        let base_descent = base.descent;
        let mut set = MathBox::default();
        set.place(base, 0.0, 0.0);

        let shift_up = |this: &Self, sup: &MathBox| {
            let standard = if mode.is_cramped {
                this.constant(constants.superscript_shift_up_cramped(), mode)
            } else {
                this.constant(constants.superscript_shift_up(), mode)
            };
            let drop = if is_glyph {
                0.0
            } else {
                base_ascent - this.constant(constants.superscript_baseline_drop_max(), script_mode)
            };
            standard
                .max(drop)
                .max(sup.descent + this.constant(constants.superscript_bottom_min(), mode))
        };
        let shift_down = |this: &Self, sub: &MathBox| {
            let drop = if is_glyph {
                0.0
            } else {
                base_descent + this.constant(constants.subscript_baseline_drop_min(), script_mode)
            };
            this.constant(constants.subscript_shift_down(), mode)
                .max(drop)
                .max(sub.ascent - this.constant(constants.subscript_top_max(), mode))
        };

        let mut up = sup.as_ref().map(|sup| shift_up(self, sup));
        let mut down = sub.as_ref().map(|sub| shift_down(self, sub));
        if let (Some(sup), Some(sub), Some(up_shift), Some(down_shift)) = (&sup, &sub, up, down) {
            let gap = (up_shift - sup.descent) - (sub.ascent - down_shift);
            let minimum = self.constant(constants.sub_superscript_gap_min(), mode);
            if gap < minimum {
                let missing = minimum - gap;
                let bottom_max =
                    self.constant(constants.superscript_bottom_max_with_subscript(), mode);
                let raise = (bottom_max - (up_shift - sup.descent)).clamp(0.0, missing);
                up = Some(up_shift + raise);
                down = Some(down_shift + missing - raise);
            }
        }
        let space_after = self.constant(constants.space_after_script(), mode);
        let mut width = base_width;
        // Beside an operator's stroke, a script stands clear of the ink at
        // the heights it spans: a slanted integral's superscript clears its
        // top hook, and its subscript tucks in by the tail.
        let clearance = OPERATOR_SCRIPT_GAP * self.size(mode);
        let beside_ink = |low: f32, high: f32| {
            ink.as_ref()
                .filter(|_| is_operator)
                .and_then(|ink| ink.right(low, high))
                .map(|right| right + clearance)
        };
        let mut sup_x = match (&sup, up) {
            (Some(sup), Some(up)) => beside_ink(up - sup.descent, up + sup.ascent),
            _ => None,
        }
        .unwrap_or(base_width + if is_operator { 0.0 } else { italic });
        if let Some(primes) = primes {
            // On a letter the primes stand on its baseline, as the font
            // draws them; on a taller box they ride up to its top.
            let rise = if is_glyph {
                0.0
            } else {
                (base_ascent - primes.ascent).max(0.0)
            };
            let x = sup_x;
            sup_x += primes.width;
            width = width.max(sup_x);
            set.place(primes, x, rise);
        }
        if let (Some(sup), Some(up)) = (sup, up) {
            let x = sup_x;
            width = width.max(x + sup.width);
            set.place(sup, x, up);
        }
        if let (Some(sub), Some(down)) = (sub, down) {
            let x = beside_ink(-down - sub.descent, -down + sub.ascent)
                .unwrap_or(base_width - if is_operator { italic } else { 0.0 });
            width = width.max(x + sub.width);
            set.place(sub, x, -down);
        }
        set.width = width + space_after;
        set.italic = 0.0;

        set
    }

    fn limits(
        &mut self,
        base: MathBox,
        sub: Option<MathBox>,
        sup: Option<MathBox>,
        mode: Mode,
    ) -> MathBox {
        let constants = self.font.constants;
        let italic = base.italic;
        let width = base
            .width
            .max(sup.as_ref().map_or(0.0, |sup| sup.width))
            .max(sub.as_ref().map_or(0.0, |sub| sub.width));
        let base_ascent = base.ascent;
        let base_descent = base.descent;
        let base_x = 0.5 * (width - base.width);
        let mut set = MathBox::default();
        set.place(base, base_x, 0.0);

        if let Some(sup) = sup {
            let rise = (self.constant(constants.upper_limit_gap_min(), mode) + sup.descent)
                .max(self.constant(constants.upper_limit_baseline_rise_min(), mode));
            let x = 0.5 * (width - sup.width) + 0.5 * italic;
            set.place(sup, x, base_ascent + rise);
        }
        if let Some(sub) = sub {
            let drop = (self.constant(constants.lower_limit_gap_min(), mode) + sub.ascent)
                .max(self.constant(constants.lower_limit_baseline_drop_min(), mode));
            let x = 0.5 * (width - sub.width) - 0.5 * italic;
            set.place(sub, x, -(base_descent + drop));
        }
        set.width = width;

        set
    }

    fn fraction(
        &mut self,
        numerator: &Node,
        denominator: &Node,
        style: Option<StyleChoice>,
        has_rule: bool,
        mode: Mode,
    ) -> MathBox {
        let constants = self.font.constants;
        let mode = style.map_or(mode, |choice| mode.chosen(choice));
        let display = mode.is_display();
        let top = self.node(numerator, mode.numerator());
        let bottom = self.node(denominator, mode.denominator());
        let axis = self.axis(mode);
        let padding = 0.12 * self.size(mode);
        let inner_width = top.width.max(bottom.width);

        let (up, down, thickness) = if has_rule {
            let thickness = self.constant(constants.fraction_rule_thickness(), mode);
            let (up, down, gap_up, gap_down) = if display {
                (
                    constants.fraction_numerator_display_style_shift_up(),
                    constants.fraction_denominator_display_style_shift_down(),
                    constants.fraction_num_display_style_gap_min(),
                    constants.fraction_denom_display_style_gap_min(),
                )
            } else {
                (
                    constants.fraction_numerator_shift_up(),
                    constants.fraction_denominator_shift_down(),
                    constants.fraction_numerator_gap_min(),
                    constants.fraction_denominator_gap_min(),
                )
            };
            let up = self
                .constant(up, mode)
                .max(axis + 0.5 * thickness + self.constant(gap_up, mode) + top.descent);
            let down = self
                .constant(down, mode)
                .max(bottom.ascent + self.constant(gap_down, mode) + 0.5 * thickness - axis);
            (up, down, thickness)
        } else {
            let (up, down, gap) = if display {
                (
                    constants.stack_top_display_style_shift_up(),
                    constants.stack_bottom_display_style_shift_down(),
                    constants.stack_display_style_gap_min(),
                )
            } else {
                (
                    constants.stack_top_shift_up(),
                    constants.stack_bottom_shift_down(),
                    constants.stack_gap_min(),
                )
            };
            let mut up = self.constant(up, mode);
            let mut down = self.constant(down, mode);
            let space = (up - top.descent) - (bottom.ascent - down);
            let minimum = self.constant(gap, mode);
            if space < minimum {
                up += 0.5 * (minimum - space);
                down += 0.5 * (minimum - space);
            }
            (up, down, 0.0)
        };

        let mut set = MathBox::default();
        let top_x = padding + 0.5 * (inner_width - top.width);
        let bottom_x = padding + 0.5 * (inner_width - bottom.width);
        set.place(top, top_x, up);
        set.place(bottom, bottom_x, -down);
        if has_rule {
            set.rule(
                padding,
                axis - 0.5 * thickness,
                inner_width,
                thickness,
                self.typesetter.settings.color,
            );
        }
        set.width = inner_width + 2.0 * padding;

        set
    }

    fn radical(&mut self, index: Option<&Node>, radicand: &Node, mode: Mode) -> MathBox {
        let constants = self.font.constants;
        let inner = self.node(radicand, mode.cramped());
        let thickness = self.constant(constants.radical_rule_thickness(), mode);
        let mut gap = if mode.is_display() {
            self.constant(constants.radical_display_style_vertical_gap(), mode)
        } else {
            self.constant(constants.radical_vertical_gap(), mode)
        };
        let extra = self.constant(constants.radical_extra_ascender(), mode);
        let needed = inner.ascent + inner.descent + gap + thickness;
        let sign = self.stretched('√', needed, false, mode);
        let sign_height = sign.ascent + sign.descent;
        if sign_height > needed {
            gap += 0.5 * (sign_height - needed);
        }
        let top = inner.ascent + gap + thickness;
        let sign_y = top - sign.ascent;
        let sign_width = sign.width;
        let inner_width = inner.width;

        let mut set = MathBox::default();
        let mut x = 0.0;
        if let Some(index) = index {
            let degree = self.node(
                index,
                Mode {
                    level: 3,
                    is_cramped: true,
                },
            );
            let before = self.constant(constants.radical_kern_before_degree(), mode);
            let after = self.constant(constants.radical_kern_after_degree(), mode);
            let raise =
                f32::from(constants.radical_degree_bottom_raise_percent()) / 100.0 * sign_height;
            let degree_width = degree.width;
            set.place(degree, before.max(0.0), sign_y - sign.descent + raise);
            x = (before + degree_width + after).max(0.0);
        }
        set.place(sign, x, sign_y);
        set.rule(
            x + sign_width,
            top - thickness,
            inner_width,
            thickness,
            self.typesetter.settings.color,
        );
        set.place(inner, x + sign_width, 0.0);
        set.ascent = set.ascent.max(top + extra);

        set
    }

    fn wrap(
        &mut self,
        inner: MathBox,
        left: Option<char>,
        right: Option<char>,
        mode: Mode,
    ) -> MathBox {
        let left_box = self.delimiter(left, inner.ascent, inner.descent, mode);
        let right_box = self.delimiter(right, inner.ascent, inner.descent, mode);
        let mut set = left_box;
        set.append(inner);
        set.append(right_box);

        set
    }

    fn delimited(
        &mut self,
        left: Option<char>,
        parts: &[Vec<Node>],
        middles: &[char],
        right: Option<char>,
        mode: Mode,
    ) -> MathBox {
        let set_parts: Vec<MathBox> = parts.iter().map(|part| self.list(part, mode)).collect();
        let ascent = set_parts.iter().map(|part| part.ascent).fold(0.0, f32::max);
        let descent = set_parts
            .iter()
            .map(|part| part.descent)
            .fold(0.0, f32::max);
        let thin = 3.0 / 18.0 * self.size(mode);

        let mut set = self.delimiter(left, ascent, descent, mode);
        for (position, part) in set_parts.into_iter().enumerate() {
            set.append(part);
            if let Some(middle) = middles.get(position) {
                set.width += thin;
                let bar = self.delimiter(Some(*middle), ascent, descent, mode);
                set.append(bar);
                set.width += thin;
            }
        }
        let closing = self.delimiter(right, ascent, descent, mode);
        set.append(closing);

        set
    }

    fn accent(&mut self, accent: char, is_wide: bool, base: &Node, mode: Mode) -> MathBox {
        let constants = self.font.constants;
        let inner = self.node(base, mode.cramped());
        let color = self.typesetter.settings.color;

        match accent {
            // An overline and an underline are rules, not glyphs.
            '\u{305}' | '\u{332}' => {
                let is_over = accent == '\u{305}';
                let (gap, thickness, extra) = if is_over {
                    (
                        constants.overbar_vertical_gap(),
                        constants.overbar_rule_thickness(),
                        constants.overbar_extra_ascender(),
                    )
                } else {
                    (
                        constants.underbar_vertical_gap(),
                        constants.underbar_rule_thickness(),
                        constants.underbar_extra_descender(),
                    )
                };
                let (gap, thickness, extra) = (
                    self.constant(gap, mode),
                    self.constant(thickness, mode),
                    self.constant(extra, mode),
                );
                let width = inner.width;
                let y = if is_over {
                    inner.ascent + gap
                } else {
                    -(inner.descent + gap + thickness)
                };
                let mut set = MathBox::default();
                set.place(inner, 0.0, 0.0);
                set.rule(0.0, y, width, thickness, color);
                if is_over {
                    set.ascent += extra;
                } else {
                    set.descent += extra;
                }
                set
            }
            _ => {
                let base_center = match base {
                    Node::Atom(character, _) => self
                        .letter_glyph(*character, mode)
                        .map(|letter| letter.accent_at)
                        .or_else(|| self.attachment(*character, mode)),
                    _ => None,
                }
                .unwrap_or(0.5 * inner.width);
                let mark = if is_wide {
                    self.stretched(accent, inner.width, true, mode)
                } else {
                    self.character(accent, mode)
                };
                let mark_center = self.attachment(accent, mode).unwrap_or(0.5 * mark.width);
                let base_height = self.constant(constants.accent_base_height(), mode);
                // Raised by as much as the base stands above the height the
                // accent is drawn for, and further if that leaves it closer
                // to the base than a book sets it: some math fonts draw
                // their accents tight on the x-height.
                let clearance = ACCENT_CLEARANCE * self.size(mode);
                let raise = (inner.ascent - base_height)
                    .max(0.0)
                    .max(inner.ascent + clearance + mark.descent);
                let width = inner.width;
                let italic = inner.italic;
                let mut set = MathBox::default();
                set.place(inner, 0.0, 0.0);
                set.place(mark, base_center - mark_center, raise);
                set.width = width;
                set.italic = italic;
                set
            }
        }
    }

    /// Where an accent attaches to a character: the font's top accent
    /// attachment, or the middle of its ink.
    fn attachment(&self, character: char, mode: Mode) -> Option<f32> {
        let id = self.font.face.glyph_index(character)?;
        let declared = self
            .font
            .math
            .glyph_info
            .and_then(|info| info.top_accent_attachments)
            .and_then(|attachments| attachments.get(id))
            .map(|value| self.points(value.value, mode));
        let ink = self.font.face.glyph_bounding_box(id).map(|bounds| {
            0.5 * self.points(f32::from(bounds.x_min) + f32::from(bounds.x_max), mode)
        });

        declared.or(ink)
    }

    fn stack(
        &mut self,
        base: &Node,
        over: Option<&Node>,
        under: Option<&Node>,
        brace: Option<char>,
        mode: Mode,
    ) -> MathBox {
        let constants = self.font.constants;
        let inner = self.node(base, mode);
        let mut set = MathBox::default();
        let width = inner.width;
        let mut top = inner.ascent;
        let mut bottom = inner.descent;
        set.place(inner, 0.0, 0.0);

        if let Some(brace) = brace {
            let glyph = self.stretched(brace, width, true, mode);
            let gap = self.constant(constants.overbar_vertical_gap(), mode);
            let x = 0.5 * (width - glyph.width);
            if brace == '⏞' {
                let y = top + gap + glyph.descent;
                top = y + glyph.ascent;
                set.place(glyph, x, y);
            } else {
                let y = -(bottom + gap + glyph.ascent);
                bottom = -y + glyph.descent;
                set.place(glyph, x, y);
            }
        }
        if let Some(over) = over {
            let script = self.node(over, mode.superscript());
            let gap = self.constant(constants.upper_limit_gap_min(), mode);
            let x = 0.5 * (width - script.width);
            let y = top + gap + script.descent;
            set.place(script, x, y);
        }
        if let Some(under) = under {
            let script = self.node(under, mode.subscript());
            let gap = self.constant(constants.lower_limit_gap_min(), mode);
            let x = 0.5 * (width - script.width);
            let y = -(bottom + gap + script.ascent);
            set.place(script, x, y);
        }
        set.width = set.width.max(width);

        set
    }

    fn table(
        &mut self,
        kind: TableKind,
        rows: &[Vec<Vec<Node>>],
        gaps: &[Option<Length>],
        mode: Mode,
    ) -> MathBox {
        let size = self.size(mode);
        let cell_mode = match kind {
            TableKind::Aligned | TableKind::Gathered => Mode::DISPLAY,
            TableKind::Cases | TableKind::Matrix => Mode::TEXT,
        };
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut set_rows: Vec<Vec<MathBox>> = Vec::new();
        for row in rows {
            let mut cells = Vec::new();
            for (column, cell) in row.iter().enumerate() {
                // In an aligned pair the right cell opens with an empty atom,
                // so a relation that begins it is spaced as a relation.
                let cell_box = if kind == TableKind::Aligned && column % 2 == 1 {
                    let mut nodes = vec![Node::Group(Vec::new())];
                    nodes.extend(cell.iter().cloned());
                    self.list(&nodes, cell_mode)
                } else {
                    self.list(cell, cell_mode)
                };
                cells.push(cell_box);
            }
            set_rows.push(cells);
        }

        let mut widths = vec![0.0_f32; columns];
        for row in &set_rows {
            for (column, cell) in row.iter().enumerate() {
                widths[column] = widths[column].max(cell.width);
            }
        }
        let column_gap = |column: usize| -> f32 {
            match kind {
                // The two halves of a pair meet; pairs stand apart.
                TableKind::Aligned if column % 2 == 1 => 0.0,
                TableKind::Aligned => 2.0 * size,
                _ => size,
            }
        };
        let mut lefts = Vec::with_capacity(columns);
        let mut x = 0.0;
        for (column, width) in widths.iter().enumerate() {
            if column > 0 {
                x += column_gap(column);
            }
            lefts.push(x);
            x += width;
        }
        let total_width = x;

        // Rows stand on struts, as TeX's do, so an empty row keeps its height.
        let (strut_ascent, strut_descent, row_gap) = match kind {
            TableKind::Aligned | TableKind::Gathered => (0.85 * size, 0.35 * size, 0.3 * size),
            TableKind::Cases | TableKind::Matrix => (0.85 * size, 0.35 * size, 0.2 * size),
        };
        let mut set = MathBox::default();
        let mut y = 0.0;
        let count = set_rows.len();
        for (position, row) in set_rows.into_iter().enumerate() {
            let ascent = row
                .iter()
                .map(|cell| cell.ascent)
                .fold(strut_ascent, f32::max);
            let descent = row
                .iter()
                .map(|cell| cell.descent)
                .fold(strut_descent, f32::max);
            y -= ascent;
            for (column, cell) in row.into_iter().enumerate() {
                let free = widths[column] - cell.width;
                let offset = match kind {
                    TableKind::Aligned if column % 2 == 0 => free,
                    TableKind::Aligned | TableKind::Cases => 0.0,
                    TableKind::Gathered | TableKind::Matrix => 0.5 * free,
                };
                set.place(cell, lefts[column] + offset, y);
            }
            y -= descent;
            if position + 1 < count {
                y -= row_gap;
                let extra = gaps
                    .get(position)
                    .copied()
                    .flatten()
                    .map_or(0.0, |gap| gap.points(size));
                y -= extra;
            }
        }
        // The table is centered on the axis.
        let height = -y;
        let shift = self.axis(mode) + 0.5 * height;
        let mut centered = MathBox::default();
        let mut inner = set;
        inner.ascent = 0.0;
        inner.descent = height;
        inner.width = total_width;
        centered.place(inner, 0.0, shift);

        centered
    }
}

/// Whether `character` is one of the integral signs, single to triple,
/// closed, and oriented.
fn is_integral(character: char) -> bool {
    ('∫'..='∳').contains(&character)
}

/// What attaches to a base beside it: the scripts, set small, and the
/// primes, set at the base's size.
struct Scripts {
    sub: Option<MathBox>,
    sup: Option<MathBox>,
    primes: Option<MathBox>,
}

/// The characters that draw `count` primes: the font's double, triple, and
/// quadruple primes, which are spaced as one sign, rather than single
/// primes side by side.
fn prime_characters(count: usize) -> impl Iterator<Item = char> {
    const MULTIPLES: [char; 4] = ['′', '″', '‴', '⁗'];
    let (fours, rest) = (count / 4, count % 4);

    std::iter::repeat_n('⁗', fours).chain((rest > 0).then(|| MULTIPLES[rest - 1]))
}

/// The class a node spaces as.
fn class_of_node(node: &Node) -> Class {
    match node {
        Node::Atom(_, class) | Node::Sized(_, _, class) => *class,
        Node::Operator(..) => Class::Operator,
        Node::Scripts { base, .. } => class_of_node(base),
        Node::Delimited { .. } | Node::Fraction { .. } => Class::Inner,
        _ => Class::Ordinary,
    }
}

/// Whether a node is one character, whose scripts TeX places by fixed shifts.
fn is_single_glyph(node: &Node) -> bool {
    match node {
        Node::Atom(..) | Node::RoundHand(_) => true,
        Node::Group(nodes) => nodes.len() == 1 && is_single_glyph(&nodes[0]),
        _ => false,
    }
}

/// A binary operator with nothing to operate on is ordinary, as TeX reads
/// a leading minus.
fn reclassify_binaries(atoms: &mut [(MathBox, Option<Class>)]) {
    let classes: Vec<Option<Class>> = atoms.iter().map(|(_, class)| *class).collect();
    let mut previous: Option<Class> = None;

    for (position, class) in classes.iter().enumerate() {
        if *class == Some(Class::Binary) {
            let next = classes[position + 1..].iter().flatten().next().copied();
            let after_nothing = matches!(
                previous,
                None | Some(
                    Class::Binary
                        | Class::Operator
                        | Class::Relation
                        | Class::Open
                        | Class::Punctuation
                )
            );
            let before_nothing = matches!(
                next,
                None | Some(Class::Relation | Class::Close | Class::Punctuation)
            );
            if after_nothing || before_nothing {
                atoms[position].1 = Some(Class::Ordinary);
            }
        }
        if let Some(class) = atoms[position].1 {
            previous = Some(class);
        }
    }
}

/// The space between two atoms in mu (an eighteenth of an em), from TeX's
/// table; the spaces it sets only in display and text styles vanish in scripts.
fn spacing(left: Class, right: Class, is_large: bool) -> f32 {
    use Class::{Binary, Close, Inner, Open, Operator, Ordinary, Punctuation, Relation};

    const THIN: f32 = 3.0;
    const MEDIUM: f32 = 4.0;
    const THICK: f32 = 5.0;
    let (amount, always) = match (left, right) {
        (Ordinary | Close | Inner, Operator) | (Operator, Ordinary | Operator) => (THIN, true),
        (Ordinary | Close | Inner | Operator, Inner) | (Inner, Ordinary | Open | Punctuation) => {
            (THIN, false)
        }
        (Punctuation, _) => (THIN, false),
        (Binary, _) | (_, Binary) => (MEDIUM, false),
        (Relation, Relation | Close | Punctuation) | (Open, _) => (0.0, true),
        (Relation, _) | (_, Relation) => (THICK, false),
        _ => (0.0, true),
    };

    if always || is_large { amount } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::tex::parse::parse;

    const BLACK: Color = Color {
        red: 0,
        green: 0,
        blue: 0,
    };

    /// `test` run on a setting in STIX Two Math, the default math font, at 10 points.
    fn with_setting<T>(test: impl FnOnce(&mut Setting) -> T) -> T {
        with_fonts(None, None, test)
    }

    /// A setting in STIX Two Math, with display integrals from the named
    /// font when there is one.
    fn with_fonts<T>(
        integrals: Option<&str>,
        letters: Option<&str>,
        test: impl FnOnce(&mut Setting) -> T,
    ) -> T {
        let mut book = FontBook::new();
        let choice = |family: &str| FontChoice {
            families: vec![family.to_owned()],
            weight: 400,
            italic: false,
        };
        let math_font = book
            .resolve(&choice("STIX Two Math"))
            .expect("STIX Two Math, the default math font, is installed");
        let integral_font = integrals.map(|family| {
            book.resolve(&choice(family))
                .expect("the integral font is installed")
        });
        let settings = MathSettings {
            math_font,
            integral_font,
            text_font: FontChoice {
                families: vec!["serif".to_owned()],
                weight: 400,
                italic: false,
            },
            letter_font: letters.map(|family| FontChoice {
                families: vec![family.to_owned()],
                weight: 400,
                italic: false,
            }),
            size: 10.0,
            color: BLACK,
        };
        let mut typesetter = Typesetter::new(&mut book, &settings);
        let data = Arc::clone(&typesetter.data);
        let face = Face::parse(&data, typesetter.index).expect("the font parses");
        let units = f32::from(face.units_per_em());
        let math = face.tables().math.expect("a MATH table");
        let font = MathFace {
            face,
            math,
            constants: math.constants.expect("MATH constants"),
            units,
        };

        test(&mut Setting {
            typesetter: &mut typesetter,
            font: &font,
        })
    }

    /// Where the glyph for `character` was put: its origin's `(x, y)`.
    fn origin_of(set: &MathBox, character: char) -> (f32, f32) {
        set.items
            .iter()
            .find_map(|item| match item {
                MathItem::Run { x, y, run } if run.text == character.to_string() => Some((*x, *y)),
                _ => None,
            })
            .expect("the character was set")
    }

    #[test]
    fn a_large_operators_subscript_hangs_below_it() {
        with_setting(|setting| {
            let operator = setting.list(&parse("\\oint"), Mode::DISPLAY);
            let attached = setting.list(&parse("\\oint_C"), Mode::DISPLAY);
            let (_, y) = origin_of(&attached, '𝐶');

            // TeX hangs it from the operator's bottom, not at a letter's shift.
            assert!(
                -y > operator.descent,
                "subscript baseline {y} against depth {}",
                operator.descent
            );
        });
    }

    #[test]
    fn a_large_operators_superscript_rides_at_its_top() {
        with_setting(|setting| {
            let operator = setting.list(&parse("\\int"), Mode::DISPLAY);
            let attached = setting.list(&parse("\\int^1"), Mode::DISPLAY);
            let (_, y) = origin_of(&attached, '1');

            assert!(
                y > 0.6 * operator.ascent,
                "superscript at {y} on height {}",
                operator.ascent
            );
        });
    }

    #[test]
    fn ink_reaches_as_far_right_as_its_strokes_in_a_band() {
        // A slanted stroke from (0, 0) up to (4, 8), and back down at x = 0.
        let ink = Ink {
            segments: vec![
                ((0.0, 0.0), (4.0, 8.0)),
                ((4.0, 8.0), (0.0, 8.0)),
                ((0.0, 8.0), (0.0, 0.0)),
            ],
        };

        assert_eq!(ink.right(0.0, 2.0), Some(1.0));
        assert_eq!(ink.right(3.0, 5.0), Some(2.5));
        assert_eq!(ink.right(9.0, 10.0), None);
    }

    #[test]
    fn a_display_integrals_subscript_tucks_in_beside_its_stroke() {
        // The math font's integral carries an italic correction; the
        // integral font's has none, so only its ink can say where the
        // stroke ends.
        for integrals in [None, Some("STIXIntegralsD")] {
            with_fonts(integrals, None, |setting| {
                let integral = setting.large_operator('∮', Mode::DISPLAY);
                let ink = integral.ink.expect("a large operator keeps its ink");
                let attached = setting.list(&parse("\\oint_C"), Mode::DISPLAY);
                let (x, y) = origin_of(&attached, '𝐶');
                let script_height = 0.5 * setting.size(Mode::DISPLAY.subscript());
                let stroke = ink
                    .right(y, y + script_height)
                    .expect("the stroke reaches the subscript's height");

                // Clear of the stroke, yet beside it rather than out past the box.
                assert!(
                    x > stroke,
                    "{integrals:?}: subscript at {x}, stroke to {stroke}"
                );
                assert!(
                    x - stroke < 0.2 * setting.size(Mode::DISPLAY),
                    "{integrals:?}: subscript at {x}, stroke to {stroke}"
                );
            });
        }
    }

    #[test]
    fn a_letter_font_draws_the_letters_and_the_math_font_the_rest() {
        let font_of = |set: &MathBox| {
            set.items.iter().find_map(|item| match item {
                MathItem::Run { run, .. } => Some((run.font, run.text.clone())),
                _ => None,
            })
        };
        with_fonts(None, Some("Times New Roman"), |setting| {
            let math_font = setting.typesetter.settings.math_font;
            let psi = setting.character('𝜓', Mode::TEXT);
            let (font, text) = font_of(&psi).expect("a run");
            assert_ne!(font, math_font);
            assert_eq!(text, "ψ");
            assert!(
                psi.ascent > 0.0 && psi.descent > 0.0,
                "ψ rises and descends"
            );
            let f = setting.character('𝑓', Mode::TEXT);
            assert!(f.italic > 0.0, "an italic f leans past its advance");
            let capital = setting.character('Ψ', Mode::TEXT);
            assert_ne!(font_of(&capital).map(|(font, _)| font), Some(math_font));
            for symbol in ['ℋ', '+', '='] {
                let set = setting.character(symbol, Mode::TEXT);
                assert_eq!(
                    font_of(&set).map(|(font, _)| font),
                    Some(math_font),
                    "{symbol}"
                );
            }
        });
        with_fonts(None, None, |setting| {
            let psi = setting.character('𝜓', Mode::TEXT);
            let font = font_of(&psi).map(|(font, _)| font);
            assert_eq!(font, Some(setting.typesetter.settings.math_font));
        });
    }

    #[test]
    fn an_accent_clears_its_letter_and_centers_over_a_slanted_tops() {
        // Where the accent, the second run, is placed: its origin.
        let accent_at = |set: &MathBox| {
            set.items
                .iter()
                .filter_map(|item| match item {
                    MathItem::Run { x, y, .. } => Some((*x, *y)),
                    _ => None,
                })
                .nth(1)
        };
        for letters in [None, Some("Times New Roman")] {
            with_fonts(None, letters, |setting| {
                let size = setting.size(Mode::TEXT);
                for letter in ['𝑥', '𝐸', '𝜓'] {
                    let base = setting.character(letter, Mode::TEXT);
                    let set = setting.accent(
                        '\u{302}',
                        false,
                        &Node::Atom(letter, Class::Ordinary),
                        Mode::TEXT,
                    );
                    let hat = setting.character('\u{302}', Mode::TEXT);
                    let (x, y) = accent_at(&set).expect("the accent is placed");
                    let hat_center = setting
                        .attachment('\u{302}', Mode::TEXT)
                        .unwrap_or(0.5 * hat.width);
                    let (bottom, middle) = (y - hat.descent, x + hat_center);
                    assert!(
                        bottom - base.ascent >= ACCENT_CLEARANCE * size - 1e-4,
                        "{letters:?} {letter}: {} clear",
                        bottom - base.ascent
                    );
                    if letters.is_some() && letter == '𝐸' {
                        // Its top leans right by about a tenth of the size.
                        let leaned = middle - 0.5 * base.width;
                        assert!(leaned > 0.05 * size, "over the slanted top: {leaned}");
                    }
                }
            });
        }
    }

    #[test]
    fn a_named_integral_font_draws_display_integrals() {
        with_fonts(Some("STIXIntegralsD"), None, |setting| {
            let integral = setting.large_operator('∮', Mode::DISPLAY);
            let font = integral.items.iter().find_map(|item| match item {
                MathItem::Run { run, .. } => Some(run.font),
                _ => None,
            });

            assert_eq!(font, setting.typesetter.settings.integral_font);
            // Centered on the axis like any large operator.
            let middle = 0.5 * (integral.ascent - integral.descent);
            assert!((middle - setting.axis(Mode::DISPLAY)).abs() < 0.01);
        });
    }

    #[test]
    fn a_prime_stands_on_its_letters_baseline_at_its_size() {
        with_setting(|setting| {
            let set = setting.list(&parse("f'^2"), Mode::TEXT);
            let run_of = |character: char| {
                set.items
                    .iter()
                    .find_map(|item| match item {
                        MathItem::Run { y, run, .. } if run.text == character.to_string() => {
                            Some((*y, run.size))
                        }
                        _ => None,
                    })
                    .expect("the character was set")
            };
            let (letter_y, letter_size) = run_of('𝑓');
            let (prime_y, prime_size) = run_of('′');
            let (power_x, _) = origin_of(&set, '2');
            let (prime_x, _) = origin_of(&set, '′');

            // The font draws the prime raised; raising it again floats it.
            assert!((prime_y - letter_y).abs() < 0.01, "prime at {prime_y}");
            assert!(
                (prime_size - letter_size).abs() < 0.01,
                "prime size {prime_size}"
            );
            assert!(power_x > prime_x, "the power follows the prime");
        });
    }

    #[test]
    fn an_assembly_is_as_long_as_its_target() {
        with_setting(|setting| {
            for target in [12.0, 15.0, 30.0] {
                let bar = setting.stretched('|', target, false, Mode::TEXT);
                let length = bar.ascent + bar.descent;

                assert!(
                    (length - target).abs() < 0.05 * target,
                    "{length} for {target}"
                );
            }
        });
    }

    #[test]
    fn mathcal_and_mathscr_draw_different_glyphs() {
        with_setting(|setting| {
            let glyph_of = |set: &MathBox| {
                set.items.iter().find_map(|item| match item {
                    MathItem::Run { run, .. } => run.glyphs.first().map(|glyph| glyph.id),
                    _ => None,
                })
            };
            let chancery = setting.list(&parse("\\mathcal{C}"), Mode::TEXT);
            let script = setting.list(&parse("\\mathscr{C}"), Mode::TEXT);

            assert_ne!(glyph_of(&chancery), glyph_of(&script));
        });
    }

    #[test]
    fn a_fraction_rule_is_centered_on_the_axis() {
        with_setting(|setting| {
            let fraction = setting.list(&parse("\\frac{a}{b}"), Mode::DISPLAY);
            let axis = setting.axis(Mode::DISPLAY);
            let rule = fraction.items.iter().find_map(|item| match item {
                MathItem::Rule { y, height, .. } => Some(y + 0.5 * height),
                _ => None,
            });

            assert!(
                rule.is_some_and(|middle| (middle - axis).abs() < 0.01),
                "{rule:?} against {axis}"
            );
        });
    }

    #[test]
    fn spaces_follow_the_tex_table() {
        assert!((spacing(Class::Ordinary, Class::Relation, true) - 5.0).abs() < f32::EPSILON);
        assert!(spacing(Class::Ordinary, Class::Relation, false).abs() < f32::EPSILON);
        assert!((spacing(Class::Ordinary, Class::Binary, true) - 4.0).abs() < f32::EPSILON);
        assert!(spacing(Class::Open, Class::Ordinary, true).abs() < f32::EPSILON);
        assert!((spacing(Class::Ordinary, Class::Operator, false) - 3.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_leading_minus_is_ordinary() {
        let mut atoms = vec![
            (MathBox::default(), Some(Class::Binary)),
            (MathBox::default(), Some(Class::Ordinary)),
        ];
        reclassify_binaries(&mut atoms);

        assert_eq!(atoms[0].1, Some(Class::Ordinary));
    }
}
