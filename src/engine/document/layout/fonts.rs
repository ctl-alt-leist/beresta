//! Fonts: a profile's family stacks resolved against the fonts at hand,
//! each face loaded once and kept for shaping, measuring, and drawing.
//!
//! Fonts are found nearest first, as profiles are: the project's
//! `.pinax/fonts/`, then this device's configuration folder's `fonts/`,
//! then the fonts pinax carries, then the fonts installed on the device. A
//! face from a nearer folder is taken over the same face further out; a
//! face only a further folder has, a bold where the project holds only the
//! regular, still comes from there.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fontdb::{Database, Family, Query, Source, Stretch, Style as Slant, Weight};

use crate::defaults::{DEFAULTS_FOLDER, FONTS};
use crate::document::layout::style::Style;
use crate::issues::Issue;
use crate::project::paths::{FONTS_DIRECTORY, PROJECT_DIRECTORY, is_font};

use crate::document::layout::pages::Glyph;
use crate::document::layout::style::FontChoice;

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
    /// In the project's `.pinax/fonts/`, which syncs with the project.
    Project(PathBuf),
    /// In this device's configuration folder's `fonts/`, which stays on
    /// this device.
    Configuration(PathBuf),
    /// Among the fonts pinax carries, the same on every device.
    Pinax,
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
            Self::Project(_) | Self::Pinax => false,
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
            Self::Pinax => write!(formatter, "pinax"),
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
    coverage: HashMap<(FontId, char), bool>,
    shapes: HashMap<(FontId, String), Vec<Glyph>>,
    features: Vec<rustybuzz::Feature>,
}

impl Default for FontBook {
    fn default() -> Self {
        Self::new()
    }
}

impl FontBook {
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
    /// folder's, pinax's own, and those installed.
    #[must_use]
    pub fn new() -> Self {
        Self::among(None, crate::config::fonts().as_deref())
    }

    /// A book of the fonts the project at `root` is set in: its own first,
    /// then this device's configuration folder's, pinax's, and those
    /// installed.
    #[must_use]
    pub fn for_project(root: &Path) -> Self {
        let fonts = root.join(PROJECT_DIRECTORY).join(FONTS_DIRECTORY);

        Self::among(Some(&fonts), crate::config::fonts().as_deref())
    }

    /// A book of the fonts in `project`, then in `configuration` (beside
    /// pinax's written-out `defaults/`, which are read from pinax itself),
    /// then pinax's own, then those installed, nearest first.
    #[must_use]
    pub fn among(project: Option<&Path>, configuration: Option<&Path>) -> Self {
        let mut database = Database::new();
        for path in project.map_or_else(Vec::new, |folder| font_files(folder, false)) {
            drop(database.load_font_file(path));
        }
        for path in configuration.map_or_else(Vec::new, |folder| font_files(folder, true)) {
            drop(database.load_font_file(path));
        }
        load_pinax_fonts(&mut database);
        database.load_system_fonts();

        Self {
            database,
            project_fonts: project.map(Path::to_path_buf),
            configuration_fonts: configuration.map(Path::to_path_buf),
            fonts: Vec::new(),
            coverage: HashMap::new(),
            shapes: HashMap::new(),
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
            Source::Binary(_) => FontOrigin::Pinax,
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

/// The fonts pinax carries, added to `database` from pinax itself.
pub fn load_pinax_fonts(database: &mut Database) {
    for (_, data) in FONTS {
        drop(database.load_font_source(Source::Binary(Arc::new(data))));
    }
}

/// The font files in `folder`, in order of name, leaving out hidden and
/// scratch names. A project's folder is read as the path rule shares it,
/// its own files alone; the configuration folder's is read through, for a
/// family kept in a folder of its own, all but pinax's `defaults/`.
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
                // pinax's own are read from pinax itself.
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

    const INTEGRALS: &str = "STIXIntegralsD";

    fn integrals(weight: u16) -> FontChoice {
        FontChoice {
            families: vec![INTEGRALS.to_owned()],
            weight,
            italic: false,
        }
    }

    fn found(book: &mut FontBook, weight: u16) -> Option<FontOrigin> {
        let id = book.resolve(&integrals(weight)).expect("pinax carries it");

        book.origin(id)
    }

    fn copy_regular(folder: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(folder).expect("the folder is made");
        let path = folder.join(name);
        std::fs::write(&path, FONTS[1].1).expect("the font is copied");

        path
    }

    #[test]
    fn a_font_is_found_in_the_nearest_folder_that_has_its_face() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("project");
        let configuration = root.path().join("configuration");

        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book, 400), Some(FontOrigin::Pinax));

        let mine = copy_regular(&configuration, "Integrals.otf");
        copy_regular(&configuration.join(DEFAULTS_FOLDER), "Integrals.otf");
        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book, 400), Some(FontOrigin::Configuration(mine)));

        let own = copy_regular(&project, "Integrals.OTF");
        copy_regular(&project, "_Integrals.otf");
        let mut book = FontBook::among(Some(&project), Some(&configuration));
        assert_eq!(found(&mut book, 400), Some(FontOrigin::Project(own)));
        assert_eq!(
            found(&mut book, 700),
            Some(FontOrigin::Pinax),
            "the bold only pinax has comes from pinax"
        );
    }

    #[test]
    fn each_font_a_style_sets_is_told_with_where_it_was_found() {
        let root = tempfile::tempdir().expect("a folder");
        let project = root.path().join("fonts");
        let own = copy_regular(&project, "Integrals.otf");
        let mut book = FontBook::among(Some(&project), None);
        let profile = crate::project::Profile::defaults();
        let style = Style::from_profile(&profile).0;

        let fonts = super::found(&mut book, &style);
        let roles: Vec<&str> = fonts.iter().map(|font| font.role).collect();
        assert_eq!(
            roles,
            ["text", "headings", "code", "captions", "math", "integrals"],
            "each font once, the headings' levels sharing one"
        );
        let integrals = fonts
            .iter()
            .find(|font| font.role == "integrals")
            .expect("the default sets display integrals apart");
        assert_eq!(integrals.family.as_deref(), Some(INTEGRALS));
        assert_eq!(integrals.origin, Some(FontOrigin::Project(own.clone())));
        let math = fonts.iter().find(|font| font.role == "math").expect("math");
        assert_eq!(math.origin, Some(FontOrigin::Pinax));
        assert_eq!(device_only(&fonts), []);

        let mine = FoundFont {
            origin: Some(FontOrigin::Configuration(own.clone())),
            ..integrals.clone()
        };
        let issues = device_only(&[mine, integrals.clone()]);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].origin, own.display().to_string());
        assert!(issues[0].message.contains("integrals in STIXIntegralsD"));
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

        assert!(!FontOrigin::Pinax.is_this_device_only());
        assert!(!FontOrigin::Project(path("/p/.pinax/fonts/a.otf")).is_this_device_only());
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
