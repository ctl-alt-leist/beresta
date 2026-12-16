//! Fonts: a profile's family stacks resolved against the fonts installed,
//! each face loaded once and kept for shaping, measuring, and drawing.

use std::collections::HashMap;
use std::sync::Arc;

use fontdb::{Database, Family, Query, Stretch, Style as Slant, Weight};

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

/// Every face used by a document.
pub struct FontBook {
    database: Database,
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

    /// A book of the fonts installed on this machine.
    #[must_use]
    pub fn new() -> Self {
        let mut database = Database::new();
        database.load_system_fonts();

        Self {
            database,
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
