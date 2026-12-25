//! Fonts: a profile's family stacks resolved against the fonts at hand,
//! each face loaded once and kept for shaping, measuring, and drawing.
//!
//! Fonts are found nearest first, as profiles are: the project's
//! `.beresta/fonts/`, then this device's configuration folder's `fonts/`,
//! then the fonts beresta carries, then the fonts installed on the device. A
//! face from a nearer folder is taken over the same face further out; a
//! face only a further folder has, a bold where the project holds only the
//! regular, still comes from there.

use crate::files::{DEFAULTS_FOLDER, FONTS_DIRECTORY, PROJECT_DIRECTORY};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fontdb::{Database, Family, Query, Source, Stretch, Style as Slant, Weight};

use crate::defaults::FONTS;
use crate::document::layout::style::Style;
use crate::issues::Issue;
use crate::project::paths::is_font;

use crate::document::layout::pages::Glyph;
use crate::document::layout::style::Align;
use crate::document::layout::style::FontChoice;
use crate::document::layout::text::{Piece, SetLine};
use crate::document::math::layout::MathBox;

/// A loaded face, by its place in the book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontId(usize);

/// A face's data and the measures layout needs from it.
pub struct LoadedFont {
    /// The font file's bytes.
    pub data: Arc<Vec<u8>>,
    /// The face's index within a collection.
    pub index: u32,
    /// Its design units per em.
    pub units_per_em: f32,
    /// How far it rises above the baseline, as a fraction of the em.
    pub ascent: f32,
    /// How far it falls below, as a positive fraction of the em.
    pub descent: f32,
    /// The face as the PDF writer takes it.
    pub pdf: krilla::text::Font,
}

impl LoadedFont {
    /// The face, for shaping.
    #[must_use]
    pub fn face(&self) -> Option<rustybuzz::Face<'_>> {
        rustybuzz::Face::from_slice(&self.data, self.index)
    }
}

/// Where a face was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontOrigin {
    /// In the project's `.beresta/fonts/`, which syncs with the project.
    Project(PathBuf),
    /// In this device's configuration folder's `fonts/`, which stays on
    /// this device.
    Configuration(PathBuf),
    /// Among the fonts beresta carries, the same on every device.
    Beresta,
    /// Installed on this device, by its system or by the writer.
    Installed(PathBuf),
}

impl FontOrigin {
    /// Whether the face may be missing where the project is opened on
    /// another device: it is in this device's configuration folder, or the
    /// writer installed it rather than the system.
    #[must_use]
    pub fn is_this_device_only(&self) -> bool {
        match self {
            Self::Project(_) | Self::Beresta => false,
            Self::Configuration(_) => true,
            Self::Installed(path) => !is_system_font(path),
        }
    }
}

impl fmt::Display for FontOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(path) | Self::Configuration(path) | Self::Installed(path) => {
                write!(formatter, "{}", path.display())
            }
            Self::Beresta => write!(formatter, "beresta"),
        }
    }
}

/// Every face used by a document.
pub struct FontBook {
    database: Database,
    project_fonts: Option<PathBuf>,
    configuration_fonts: Option<PathBuf>,
    fonts: Vec<LoadedFont>,
    by_face: HashMap<fontdb::ID, FontId>,
    by_choice: HashMap<FontChoice, Option<FontId>>,
    // Shaping builds a face from the font's tables, which is slow; the
    // words of a document repeat, so each word is shaped once per font.
    coverage: HashMap<(FontId, char), bool, Quick>,
    shapes: HashMap<(FontId, String), Vec<Glyph>, Quick>,
    // Typesetting math is the slowest part of laying a note out, and a
    // keystroke changes one formula at most, so each is set once.
    typeset: HashMap<MathKey, (MathBox, Vec<String>), Quick>,
    // Breaking a paragraph into lines is the next slowest, and a keystroke
    // changes one paragraph, so each is set once, found by a fingerprint of
    // what it was set from and confirmed by comparing that whole.
    paragraphs: HashMap<u64, Vec<SetParagraph>, Quick>,
    kept_paragraphs: usize,
    features: Vec<rustybuzz::Feature>,
}

/// A paragraph as it was set: what it was set from, and its lines.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SetParagraph {
    /// Its pieces.
    pub pieces: Vec<Piece>,
    /// The width, first-line indent, alignment, and whether words broke at
    /// hyphenation points.
    pub measure: (f32, f32, Align, bool),
    /// Its lines.
    pub lines: Vec<SetLine>,
}

/// The most paragraphs kept set at once, beyond which the store starts over.
const PARAGRAPHS_KEPT: usize = 16384;

/// What a formula is set from: its TeX, its size, whether it is displayed,
/// and the fonts and color it is set in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MathKey {
    /// The TeX, as typeset.
    pub tex: String,
    /// The size, by its bits, so the key can be hashed.
    pub size: u32,
    /// Whether it is set in display style.
    pub is_display: bool,
    /// The math font, if one is installed.
    pub math_font: Option<FontId>,
    /// The text face `\text` borrows.
    pub text_font: FontChoice,
    /// The color, as red, green, and blue.
    pub color: (u8, u8, u8),
}

/// A fast hash for the font book's stores, whose keys are beresta's own words
/// and formulas, looked up for every word of a note at each keystroke:
/// the default hash resists keys chosen to collide, which these are not,
/// and is several times slower on short words. It is the multiply and
/// rotate hash the Rust compiler uses for its own tables.
#[derive(Clone, Copy, Default)]
pub(crate) struct Quick;

/// The running state of a [`Quick`] hash.
#[derive(Default)]
pub(crate) struct QuickHasher(u64);

/// The odd constant each word of input is multiplied by.
const QUICK_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl QuickHasher {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(QUICK_SEED);
    }
}

impl std::hash::Hasher for QuickHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.add(u64::from_le_bytes(*chunk));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl std::hash::BuildHasher for Quick {
    type Hasher = QuickHasher;

    fn build_hasher(&self) -> QuickHasher {
        QuickHasher::default()
    }
}

/// The most formulas kept set at once, beyond which the store starts over.
const TYPESET_KEPT: usize = 8192;

impl Default for FontBook {
    fn default() -> Self {
        Self::new()
    }
}

impl FontBook {
    /// The formula `key` describes, as it was set before, if it was.
    pub(crate) fn typeset(&self, key: &MathKey) -> Option<&(MathBox, Vec<String>)> {
        self.typeset.get(key)
    }

    /// The lines of a paragraph set before from `pieces` at `measure`, if
    /// it was, found by its `fingerprint`.
    pub(crate) fn set_paragraph(
        &self,
        fingerprint: u64,
        pieces: &[Piece],
        measure: (f32, f32, Align, bool),
    ) -> Option<&Vec<SetLine>> {
        self.paragraphs.get(&fingerprint).and_then(|kept| {
            kept.iter()
                .find(|paragraph| paragraph.measure == measure && paragraph.pieces == pieces)
                .map(|paragraph| &paragraph.lines)
        })
    }

    /// Keeps a paragraph as set, by its `fingerprint`, for the next time.
    pub(crate) fn keep_paragraph(&mut self, fingerprint: u64, paragraph: SetParagraph) {
        if self.kept_paragraphs >= PARAGRAPHS_KEPT {
            self.paragraphs.clear();
            self.kept_paragraphs = 0;
        }
        self.kept_paragraphs += 1;
        self.paragraphs
            .entry(fingerprint)
            .or_default()
            .push(paragraph);
    }

    /// Keeps the formula `key` describes, as set, for the next time.
    pub(crate) fn keep_typeset(&mut self, key: MathKey, set: (MathBox, Vec<String>)) {
        if self.typeset.len() >= TYPESET_KEPT {
            self.typeset.clear();
        }
        self.typeset.insert(key, set);
    }

    /// Whether `font` has a glyph for `character`.
    pub fn covers(&mut self, font: FontId, character: char) -> bool {
        let fonts = &self.fonts;
        *self.coverage.entry((font, character)).or_insert_with(|| {
            rustybuzz::ttf_parser::Face::parse(&fonts[font.0].data, fonts[font.0].index)
                .is_ok_and(|face| face.glyph_index(character).is_some())
        })
    }

    /// `text` shaped in `font`, its advances and offsets in ems.
    pub fn glyphs(&mut self, font: FontId, text: &str) -> Vec<Glyph> {
        let key = (font, text.to_owned());
        let fonts = &self.fonts;

        self.shapes
            .entry(key)
            .or_insert_with(|| shape(&fonts[font.0], text, &self.features))
            .clone()
    }

    /// A book of the fonts of no one project: this device's configuration
    /// folder's, beresta's own, and those installed.
    #[must_use]
    pub fn new() -> Self {
        Self::among(None, crate::config::fonts().as_deref())
    }

    /// A book of the fonts the project at `root` is set in: its own first,
    /// then this device's configuration folder's, beresta's, and those
    /// installed.
    #[must_use]
    pub fn for_project(root: &Path) -> Self {
        let fonts = root.join(PROJECT_DIRECTORY).join(FONTS_DIRECTORY);

        Self::among(Some(&fonts), crate::config::fonts().as_deref())
    }

    /// A book of the fonts in `project`, then in `configuration` (beside
    /// beresta's written-out `defaults/`, which are read from beresta itself),
    /// then beresta's own, then those installed, nearest first.
    #[must_use]
    pub fn among(project: Option<&Path>, configuration: Option<&Path>) -> Self {
        let mut database = Database::new();
        for path in project.map_or_else(Vec::new, |folder| font_files(folder, false)) {
            drop(database.load_font_file(path));
        }
        for path in configuration.map_or_else(Vec::new, |folder| font_files(folder, true)) {
            drop(database.load_font_file(path));
        }
        load_beresta_fonts(&mut database);
        database.load_system_fonts();

        Self {
            database,
            project_fonts: project.map(Path::to_path_buf),
            configuration_fonts: configuration.map(Path::to_path_buf),
            fonts: Vec::new(),
            coverage: HashMap::default(),
            shapes: HashMap::default(),
            typeset: HashMap::default(),
            paragraphs: HashMap::default(),
            kept_paragraphs: 0,
            by_face: HashMap::new(),
            by_choice: HashMap::new(),
            features: Vec::new(),
        }
    }

    /// Whether text is shaped with its fonts' standard ligatures, as fi
    /// and fl, or with each letter apart.
    pub fn set_ligatures(&mut self, has_ligatures: bool) {
        let features = if has_ligatures {
            Vec::new()
        } else {
            ["liga", "clig"]
                .iter()
                .map(|tag| {
                    rustybuzz::Feature::new(
                        rustybuzz::ttf_parser::Tag::from_bytes_lossy(tag.as_bytes()),
                        0,
                        ..,
                    )
                })
                .collect()
        };
        // Words shaped before were shaped with the other features.
        self.shapes.clear();
        self.paragraphs.clear();
        self.kept_paragraphs = 0;
        self.features = features;
    }

    /// The loaded face `id` names.
    #[must_use]
    pub fn get(&self, id: FontId) -> &LoadedFont {
        &self.fonts[id.0]
    }

    /// Where the loaded face `id` was found.
    #[must_use]
    pub fn origin(&self, id: FontId) -> Option<FontOrigin> {
        let face = self
            .by_face
            .iter()
            .find(|(_, font)| **font == id)
            .map(|(face, _)| *face)?;
        let origin = match self.database.face_source(face)?.0 {
            Source::Binary(_) => FontOrigin::Beresta,
            Source::File(path) | Source::SharedFile(path, _) => {
                let is_within = |folder: &Option<PathBuf>| {
                    folder
                        .as_ref()
                        .is_some_and(|folder| path.starts_with(folder))
                };
                if is_within(&self.project_fonts) {
                    FontOrigin::Project(path)
                } else if is_within(&self.configuration_fonts) {
                    FontOrigin::Configuration(path)
                } else {
                    FontOrigin::Installed(path)
                }
            }
        };

        Some(origin)
    }

    /// The family name of the loaded face `id`, as the font gives it.
    #[must_use]
    pub fn family(&self, id: FontId) -> Option<String> {
        let face = self
            .by_face
            .iter()
            .find(|(_, font)| **font == id)
            .map(|(face, _)| *face)?;
        let family = self
            .database
            .face(face)?
            .families
            .first()
            .map(|(name, _)| name.clone());

        family
    }

    /// The first family of `choice` installed, at its weight and slant, or
    /// none when no family of the stack is installed.
    pub fn resolve(&mut self, choice: &FontChoice) -> Option<FontId> {
        let found = if let Some(found) = self.by_choice.get(choice) {
            *found
        } else {
            let families: Vec<Family<'_>> =
                choice.families.iter().map(|name| generic(name)).collect();
            let query = Query {
                families: &families,
                weight: Weight(choice.weight),
                stretch: Stretch::Normal,
                style: if choice.italic {
                    Slant::Italic
                } else {
                    Slant::Normal
                },
            };
            let found = self.database.query(&query).and_then(|face| self.load(face));
            self.by_choice.insert(choice.clone(), found);
            found
        };

        found
    }

    fn load(&mut self, face: fontdb::ID) -> Option<FontId> {
        let id = match self.by_face.get(&face) {
            Some(id) => Some(*id),
            None => self.read_face(face).map(|font| {
                let id = FontId(self.fonts.len());
                self.fonts.push(font);
                self.by_face.insert(face, id);
                id
            }),
        };

        id
    }

    fn read_face(&self, face: fontdb::ID) -> Option<LoadedFont> {
        let (data, index) = self
            .database
            .with_face_data(face, |data, index| (Arc::new(data.to_vec()), index))?;
        let parsed = rustybuzz::Face::from_slice(&data, index)?;
        #[allow(clippy::cast_precision_loss, reason = "units per em are at most 16384")]
        let units_per_em = parsed.units_per_em() as f32;
        let ascent = f32::from(parsed.ascender()) / units_per_em;
        let descent = -f32::from(parsed.descender()) / units_per_em;
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = data.clone();
        let pdf = krilla::text::Font::new(shared.into(), index)?;

        Some(LoadedFont {
            data,
            index,
            units_per_em,
            ascent,
            descent,
            pdf,
        })
    }
}

/// A font a style sets text in, as this device found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFont {
    /// The role it plays: text, headings, code, math, and so on.
    pub role: &'static str,
    /// The families the style asks for, in order.
    pub asked: Vec<String>,
    /// The family found, as the font names itself; none when none was.
    pub family: Option<String>,
    /// Where it was found.
    pub origin: Option<FontOrigin>,
}

/// The fonts `style` sets text in, each as `book` finds it.
pub fn found(book: &mut FontBook, style: &Style) -> Vec<FoundFont> {
    style
        .fonts()
        .into_iter()
        .map(|(role, choice)| {
            let id = book.resolve(choice);
            FoundFont {
                role,
                asked: choice.families.clone(),
                family: id.and_then(|id| book.family(id)),
                origin: id.and_then(|id| book.origin(id)),
            }
        })
        .collect()
}

/// A problem for each of `fonts` found only on this device, which another
/// device opening the project may not have.
#[must_use]
pub fn device_only(fonts: &[FoundFont]) -> Vec<Issue> {
    fonts
        .iter()
        .filter_map(|font| {
            let origin = font
                .origin
                .as_ref()
                .filter(|origin| origin.is_this_device_only())?;
            let family = font.family.as_deref().unwrap_or("a font");
            let issue = Issue::new(
                origin.to_string(),
                format!(
                    "sets the {} in {family} and is on this device only, so another device \
                     may set it otherwise: put it in {PROJECT_DIRECTORY}/{FONTS_DIRECTORY}/ for \
                     the project to carry it, if its license allows",
                    font.role
                ),
            );

            Some(issue)
        })
        .collect()
}

/// The fonts beresta carries, added to `database` from beresta itself.
pub fn load_beresta_fonts(database: &mut Database) {
    for (_, data) in FONTS {
        drop(database.load_font_source(Source::Binary(Arc::new(data))));
    }
}

/// The font files in `folder`, in order of name, leaving out hidden and
/// scratch names. A project's folder is read as the path rule shares it,
/// its own files alone; the configuration folder's is read through, for a
/// family kept in a folder of its own, all but beresta's `defaults/`.
#[must_use]
pub fn font_files(folder: &Path, is_configuration: bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        let items = std::fs::read_dir(&next).map_or_else(
            |_| Vec::new(),
            |items| {
                items
                    .filter_map(Result::ok)
                    .map(|item| item.path())
                    .collect()
            },
        );
        for path in items {
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            let is_kept_out = name.starts_with('.') || name.starts_with('_');
            let is_defaults = next == folder && name == DEFAULTS_FOLDER;
            if is_kept_out || is_defaults {
                // beresta's own are read from beresta itself.
            } else if path.is_dir() && is_configuration {
                folders.push(path);
            } else if path.is_file() && is_font(&path) {
                files.push(path);
            }
        }
    }
    files.sort();

    files
}

/// Whether `path` is among the fonts the system itself supplies, which every
/// device of its kind has, rather than one the writer installed.
fn is_system_font(path: &Path) -> bool {
    ["/System/", "/usr/share/fonts/"]
        .iter()
        .any(|system| path.starts_with(system))
}

/// A family name, with the generic names CSS uses read as generic families.
fn generic(name: &str) -> Family<'_> {
    match name {
        "serif" => Family::Serif,
        "sans-serif" => Family::SansSerif,
        "monospace" => Family::Monospace,
        "cursive" => Family::Cursive,
        "fantasy" => Family::Fantasy,
        _ => Family::Name(name),
    }
}

/// `text` shaped by `loaded`, its glyphs' advances in ems.
fn shape(loaded: &LoadedFont, text: &str, features: &[rustybuzz::Feature]) -> Vec<Glyph> {
    loaded.face().map_or_else(Vec::new, |face| {
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        let shaped = rustybuzz::shape(&face, features, buffer);
        let units = loaded.units_per_em;
        let clusters: Vec<usize> = shaped
            .glyph_infos()
            .iter()
            .map(|info| info.cluster as usize)
            .collect();
        shaped
            .glyph_infos()
            .iter()
            .zip(shaped.glyph_positions())
            .enumerate()
            .map(|(position, (info, place))| {
                let start = clusters[position];
                let end = clusters
                    .iter()
                    .copied()
                    .filter(|cluster| *cluster > start)
                    .min()
                    .unwrap_or(text.len());
                #[allow(clippy::cast_precision_loss, reason = "font units are small integers")]
                Glyph {
                    id: u16::try_from(info.glyph_id).unwrap_or(0),
                    advance: place.x_advance as f32 / units,
                    x_offset: place.x_offset as f32 / units,
                    y_offset: place.y_offset as f32 / units,
                    text_range: start..end,
                }
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATH: &str = "NewComputerModern Math";

    fn found(book: &mut FontBook) -> Option<FontOrigin> {
        let choice = FontChoice {
            families: vec![MATH.to_owned()],
            weight: 400,
            italic: false,
        };
        let id = book.resolve(&choice).expect("beresta carries it");

        book.origin(id)
    }

    fn copy_regular(folder: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(folder).expect("the folder is made");
        let path = folder.join(name);
        std::fs::write(&path, FONTS[0].1).expect("the font is copied");

        path
    }

    #[test]
    fn each_carried_math_font_is_found_in_berestas_own_copy() {
        // The journals' profiles ask for these by name; iPadOS has neither,
        // and the copies a Mac has are taken over by beresta's own.
        for family in [MATH, "STIX Two Math", "TeX Gyre Pagella Math"] {
            let mut book = FontBook::new();
            let choice = FontChoice {
                families: vec![family.to_owned()],
                weight: 400,
                italic: false,
            };
            let id = book.resolve(&choice).expect(family);
            assert_eq!(book.origin(id), Some(FontOrigin::Beresta), "{family}");
        }
    }

    #[test]
    fn a_kept_paragraph_is_found_only_for_its_own_pieces_and_measure() {
        use crate::document::layout::style::Align;
        use crate::document::layout::text::{Piece, SetLine};

        let look = crate::document::layout::text::TextLook {
            font: FontChoice {
                families: vec!["serif".to_owned()],
                weight: 400,
                italic: false,
            },
            size: 11.0,
            color: crate::document::layout::units::Color::BLACK,
            rise: 0.0,
            link: None,
        };
        let pieces = vec![Piece::Text("one".to_owned(), look.clone())];
        let other = vec![Piece::Text("two".to_owned(), look)];
        let measure = (100.0, 0.0, Align::Justify, false);
        let lines = vec![SetLine::default(); 2];
        let mut book = FontBook::among(None, None);
        book.keep_paragraph(
            7,
            SetParagraph {
                pieces: pieces.clone(),
                measure,
                lines: lines.clone(),
            },
        );
        assert_eq!(book.set_paragraph(7, &pieces, measure), Some(&lines));
        assert_eq!(
            book.set_paragraph(7, &other, measure),
            None,
            "a shared fingerprint"
        );
        assert_eq!(
            book.set_paragraph(7, &pieces, (90.0, 0.0, Align::Justify, false)),
            None
        );
        assert_eq!(book.set_paragraph(8, &pieces, measure), None);
        book.set_ligatures(false);
        assert_eq!(
            book.set_paragraph(7, &pieces, measure),
            None,
            "set with other features"
        );
    }

    #[test]
    fn a_font_is_found_in_the_nearest_folder_that_has_its_face() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("project");
        let configuration = root.path().join("configuration");

        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book), Some(FontOrigin::Beresta));

        let mine = copy_regular(&configuration, "Math.otf");
        copy_regular(&configuration.join(DEFAULTS_FOLDER), "Math.otf");
        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book), Some(FontOrigin::Configuration(mine)));

        let own = copy_regular(&project, "Math.OTF");
        copy_regular(&project, "_Math.otf");
        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book), Some(FontOrigin::Project(own)));
    }

    #[test]
    fn each_font_a_style_sets_is_told_with_where_it_was_found() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("fonts");
        let own = copy_regular(&project, "Math.otf");
        let mut book = FontBook::among(Some(&project), None);
        // The book's look, whose captions are italic and whose headings
        // share one face, so each role has a font of its own.
        let profile = crate::project::Profile::resolve_among(
            root.path(),
            None,
            Some("beresta:book"),
            &mut Vec::new(),
        )
        .expect("beresta's book");
        let style = Style::from_profile(&profile).0;

        let fonts = super::found(&mut book, &style);
        let roles: Vec<&str> = fonts.iter().map(|font| font.role).collect();
        assert_eq!(
            roles,
            ["text", "headings", "code", "captions", "math"],
            "each font once, the headings' levels sharing one"
        );
        let math = fonts
            .iter()
            .find(|font| font.role == "math")
            .expect("the default sets math");
        assert_eq!(math.family.as_deref(), Some(MATH));
        assert_eq!(math.origin, Some(FontOrigin::Project(own.clone())));
        assert_eq!(device_only(&fonts), []);

        let mine = FoundFont {
            origin: Some(FontOrigin::Configuration(own.clone())),
            ..math.clone()
        };
        let issues = device_only(&[mine, math.clone()]);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].origin, own.display().to_string());
        assert!(issues[0].message.contains("math in NewComputerModern Math"));
    }

    #[test]
    fn the_folders_are_read_as_the_path_rule_shares_them() {
        let root = tempfile::tempdir().expect("a folder");
        copy_regular(&root.path().join("Family"), "a.otf");
        copy_regular(&root.path().join(DEFAULTS_FOLDER), "b.otf");
        copy_regular(root.path(), ".c.otf");
        copy_regular(root.path(), "_c.otf");
        copy_regular(root.path(), "d.ttf");
        std::fs::write(root.path().join("e.txt"), "").expect("written");

        let names = |is_configuration| -> Vec<String> {
            font_files(root.path(), is_configuration)
                .iter()
                .filter_map(|path| path.strip_prefix(root.path()).ok())
                .map(|path| path.display().to_string())
                .collect()
        };
        assert_eq!(names(false), ["d.ttf"]);
        assert_eq!(names(true), ["Family/a.otf", "d.ttf"]);
    }

    #[test]
    fn a_font_only_this_device_has_is_told_from_one_every_device_has() {
        let path = PathBuf::from;

        assert!(!FontOrigin::Beresta.is_this_device_only());
        assert!(!FontOrigin::Project(path("/p/.beresta/fonts/a.otf")).is_this_device_only());
        assert!(FontOrigin::Configuration(path("/c/fonts/a.otf")).is_this_device_only());
        assert!(
            !FontOrigin::Installed(path("/System/Library/Fonts/Times.ttc")).is_this_device_only()
        );
        assert!(
            !FontOrigin::Installed(path("/usr/share/fonts/liberation/a.ttf")).is_this_device_only()
        );
        assert!(FontOrigin::Installed(path("/Users/w/Library/Fonts/a.otf")).is_this_device_only());
    }
}
