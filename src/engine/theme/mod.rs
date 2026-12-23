//! Themes: how the window is dressed at each place along the appearance slider, from dark
//! through soft to light.
//!
//! A theme names a [`Scheme`] of paper and ink at three stops, dark at 0, soft at ½, and light
//! at 1, and the slider may rest anywhere between. Between two stops of the same polarity the
//! path is smooth: a monotone cubic carries the place through the stops, and paper and ink move
//! between neighbors in OKLCH, the paper bowing into warm tones on the way so it never passes
//! through dull gray. Between two stops of opposite polarity the path cannot be smooth, since a
//! continuous path from dark ink on light paper to light ink on dark paper must pass a place
//! where the two are equally light. There it has a seam: each side runs from its stop toward the
//! other's paper for as long as its own ink stays legible, at least `floor` of APCA contrast,
//! and the slider crosses from the last legible scheme of one polarity to the first of the
//! other. `docs/13. Themes.md` sets out the reasoning, and `docs/+code/` draws it.

pub mod color;
pub mod tone;

use std::path::Path;

use serde::Deserialize;
use thiserror::Error;

use crate::document::layout::units::Color;
use crate::theme::color::{Lab, Lch, contrast};
pub use crate::theme::tone::{Scheme, Table};

/// beresta's own theme, as written in `assets/themes/`.
pub const BERESTA: &str = include_str!("../../../assets/themes/beresta.toml");

/// The folder of the configuration folder that holds the writer's themes.
pub const THEMES_FOLDER: &str = "themes";

/// Chroma below which a color has no hue worth keeping.
const GRAY: f64 = 0.004;

/// One of the slider's three named places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Night: light ink on dark paper.
    Dark,
    /// Low light: warmer than dark and gentler than light.
    Soft,
    /// Day: the page as it prints.
    Light,
}

impl Stop {
    /// The three, from dark to light.
    pub const ALL: [Self; 3] = [Self::Dark, Self::Soft, Self::Light];

    /// Its place on the slider.
    #[must_use]
    pub const fn place(self) -> f64 {
        match self {
            Self::Dark => 0.0,
            Self::Soft => 0.5,
            Self::Light => 1.0,
        }
    }

    /// Its name, as the menus give it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Soft => "Soft",
            Self::Light => "Light",
        }
    }

    /// The stop at `place`, if it is one.
    #[must_use]
    pub fn at(place: f64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|stop| (stop.place() - place).abs() < 1e-3)
    }
}

/// Why a theme could not be read.
#[derive(Debug, Error)]
pub enum ThemeError {
    /// The file could not be read.
    #[error("{0}: {1}")]
    Read(String, std::io::Error),
    /// The file is not a theme.
    #[error("{0}: {1}")]
    Parse(String, toml::de::Error),
    /// A color is not a color.
    #[error("{0}: {1} is not a color")]
    Color(String, String),
}

/// A stop as a theme file writes it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopFile {
    paper: String,
    ink: String,
    #[serde(default = "one")]
    chroma: f64,
}

/// A theme as its file writes it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: String,
    #[serde(default = "warmth")]
    warmth: f64,
    #[serde(default = "floor")]
    floor: f64,
    dark: Option<StopFile>,
    soft: Option<StopFile>,
    light: Option<StopFile>,
}

const fn one() -> f64 {
    1.0
}

const fn warmth() -> f64 {
    0.045
}

const fn floor() -> f64 {
    75.0
}

/// A scheme at a place on the slider.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Keyframe {
    place: f64,
    scheme: Scheme,
}

/// A theme: its name, its three stops, and the path drawn through them.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Its name, as the menus give it.
    pub name: String,
    /// How far the paper bows into warm tones between stops, in OKLCH chroma.
    pub warmth: f64,
    /// The least APCA contrast body text keeps anywhere along the path.
    pub floor: f64,
    /// The schemes at dark, soft, and light.
    pub stops: [Scheme; 3],
    /// The path's keyframes, in runs of one polarity: the stops, and the two sides of each
    /// seam.
    runs: Vec<Vec<Keyframe>>,
}

impl Theme {
    /// beresta's own theme.
    #[must_use]
    pub fn beresta() -> Self {
        // The theme is built into beresta and tested to read.
        Self::parse(BERESTA, "beresta").unwrap_or_else(|_| {
            Self::from_stops(
                "Beresta",
                [
                    dark_from(&Scheme::PRINT),
                    soft_from(&Scheme::PRINT),
                    Scheme::PRINT,
                ],
                warmth(),
                floor(),
            )
        })
    }

    /// The theme written in `text`, read from `origin`. A stop left out is made from light,
    /// and light, left out, is print.
    ///
    /// # Errors
    ///
    /// The text is not a theme, or a color in it is not a color.
    pub fn parse(text: &str, origin: &str) -> Result<Self, ThemeError> {
        let file: ThemeFile =
            toml::from_str(text).map_err(|error| ThemeError::Parse(origin.to_owned(), error))?;
        let read = |stop: &Option<StopFile>| -> Result<Option<Scheme>, ThemeError> {
            stop.as_ref()
                .map(|stop| {
                    let color = |text: &str| {
                        Color::parse(text)
                            .map(Lab::from_color)
                            .ok_or_else(|| ThemeError::Color(origin.to_owned(), text.to_owned()))
                    };
                    Ok(Scheme {
                        paper: color(&stop.paper)?,
                        ink: color(&stop.ink)?,
                        chroma: stop.chroma,
                    })
                })
                .transpose()
        };
        let light = read(&file.light)?.unwrap_or(Scheme::PRINT);
        let dark = read(&file.dark)?.unwrap_or_else(|| dark_from(&light));
        let soft = read(&file.soft)?.unwrap_or_else(|| soft_from(&light));

        Ok(Self::from_stops(
            &file.name,
            [dark, soft, light],
            file.warmth,
            file.floor,
        ))
    }

    /// The theme in the file at `path`.
    ///
    /// # Errors
    ///
    /// The file cannot be read, or is not a theme.
    pub fn read(path: &Path) -> Result<Self, ThemeError> {
        let origin = path.display().to_string();
        let text = std::fs::read_to_string(path)
            .map_err(|error| ThemeError::Read(origin.clone(), error))?;

        Self::parse(&text, &origin)
    }

    /// The theme with these stops, its path drawn.
    #[must_use]
    pub fn from_stops(name: &str, stops: [Scheme; 3], warmth: f64, floor: f64) -> Self {
        let mut theme = Self {
            name: name.to_owned(),
            warmth,
            floor,
            stops,
            runs: Vec::new(),
        };
        theme.runs = theme.keyframes();

        theme
    }

    /// The stops grouped into runs of one polarity, a run ending, where the next stop is of
    /// the other polarity, at its edge, the seam between the two stops.
    fn keyframes(&self) -> Vec<Vec<Keyframe>> {
        let stops: Vec<Keyframe> = Stop::ALL
            .iter()
            .zip(self.stops)
            .map(|(stop, scheme)| Keyframe {
                place: stop.place(),
                scheme,
            })
            .collect();
        let mut runs = vec![vec![stops[0]]];
        for pair in stops.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            if before.scheme.is_dark() == after.scheme.is_dark() {
                if let Some(run) = runs.last_mut() {
                    run.push(after);
                }
            } else {
                // The seam falls where the slider keeps one pace across it: the two
                // stops' share of the way between them in proportion to how far each
                // side's paper travels to it.
                let near = self.edge(&before.scheme, &after.scheme);
                let far = self.edge(&after.scheme, &before.scheme);
                let before_travel = distance(before.scheme.paper, near.paper);
                let after_travel = distance(far.paper, after.scheme.paper);
                let total = before_travel + after_travel;
                let share = if total > 0.0 {
                    before_travel / total
                } else {
                    0.5
                };
                let seam = before.place + share * (after.place - before.place);
                if let Some(run) = runs.last_mut() {
                    run.push(Keyframe {
                        place: seam,
                        scheme: near,
                    });
                }
                runs.push(vec![
                    Keyframe {
                        place: seam,
                        scheme: far,
                    },
                    after,
                ]);
            }
        }

        runs
    }

    /// The last scheme on the way from `start` toward `other`'s paper whose ink is still
    /// legible: the side of a seam that belongs to `start`.
    fn edge(&self, start: &Scheme, other: &Scheme) -> Scheme {
        let toward = |share: f64| Scheme {
            paper: bowed(start.paper, other.paper, share, self.warmth),
            ..*start
        };
        let legible =
            |scheme: &Scheme| contrast(scheme.ink_color(), scheme.paper_color()) >= self.floor;
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..32 {
            let middle = f64::midpoint(low, high);
            if legible(&toward(middle)) {
                low = middle;
            } else {
                high = middle;
            }
        }

        toward(low)
    }

    /// The scheme at `place` along the path, from 0, dark, to 1, light.
    #[must_use]
    pub fn scheme_at(&self, place: f64) -> Scheme {
        let place = place.clamp(0.0, 1.0);
        let run = self
            .runs
            .iter()
            .find(|run| run.last().is_some_and(|last| place <= last.place))
            .or(self.runs.last());
        match run.map(Vec::as_slice) {
            Some([only]) => only.scheme,
            Some(run) if run.len() > 1 => {
                let places: Vec<f64> = run.iter().map(|frame| frame.place).collect();
                #[allow(clippy::cast_precision_loss)]
                let indices: Vec<f64> = (0..run.len()).map(|n| n as f64).collect();
                let position = hermite(&places, &indices, place);
                // A position within a run of a few frames is a small whole number.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let n = (position.floor().max(0.0) as usize).min(run.len() - 2);
                #[allow(clippy::cast_precision_loss)]
                let share = (position - n as f64).clamp(0.0, 1.0);
                let (first, second) = (run[n].scheme, run[n + 1].scheme);
                Scheme {
                    paper: bowed(first.paper, second.paper, share, self.warmth),
                    ink: bowed(first.ink, second.ink, share, 0.0),
                    chroma: (1.0 - share) * first.chroma + share * second.chroma,
                }
            }
            _ => Scheme::PRINT,
        }
    }

    /// Where the seams fall, each with the schemes on either side.
    #[must_use]
    pub fn seams(&self) -> Vec<(f64, Scheme, Scheme)> {
        self.runs
            .windows(2)
            .filter_map(|pair| {
                let before = pair[0].last()?;
                let after = pair[1].first()?;
                Some((before.place, before.scheme, after.scheme))
            })
            .collect()
    }
}

/// How far apart two colors are in OKLab.
fn distance(one: Lab, two: Lab) -> f64 {
    ((two.l - one.l).powi(2) + (two.a - one.a).powi(2) + (two.b - one.b).powi(2)).sqrt()
}

/// The paper `share` of the way from `first` to `second`: lightness and chroma straight, hue
/// the shorter way round, taken from whichever has one when the other is a gray, and chroma
/// raised by a parabola that peaks halfway, as tall as `warmth` times the lightness crossed,
/// so a paper dimming toward another passes through warm tones and never through dull gray.
#[must_use]
pub fn bowed(first: Lab, second: Lab, share: f64, warmth: f64) -> Lab {
    let (one, two) = (first.polar(), second.polar());
    let hue_one = if one.c > GRAY { one.h } else { two.h };
    let hue_two = if two.c > GRAY { two.h } else { hue_one };
    let turn = (hue_two - hue_one + 180.0).rem_euclid(360.0) - 180.0;
    let bow = 4.0 * share * (1.0 - share) * warmth * (two.l - one.l).abs();

    Lch {
        l: (1.0 - share) * one.l + share * two.l,
        c: (1.0 - share) * one.c + share * two.c + bow,
        h: hue_one + share * turn,
    }
    .rectangular()
}

/// The dark stop a theme that names only light is given: its paper's hue at night's
/// lightness, and a paper-white ink.
fn dark_from(light: &Scheme) -> Scheme {
    let hue = light.paper.polar().h;
    let paper = Lch {
        l: 0.215,
        c: 0.004,
        h: if light.paper.polar().c > GRAY {
            hue
        } else {
            70.0
        },
    };

    Scheme {
        paper: paper.rectangular(),
        ink: Lch {
            l: 0.92,
            c: 0.008,
            h: paper.h,
        }
        .rectangular(),
        chroma: 0.9,
    }
}

/// The soft stop a theme that leaves it out is given: bark's warm brown and a cream ink.
fn soft_from(light: &Scheme) -> Scheme {
    let hue = if light.paper.polar().c > GRAY {
        light.paper.polar().h
    } else {
        65.0
    };

    Scheme {
        paper: Lch {
            l: 0.32,
            c: 0.018,
            h: hue,
        }
        .rectangular(),
        ink: Lch {
            l: 0.91,
            c: 0.028,
            h: hue + 10.0,
        }
        .rectangular(),
        chroma: 0.8,
    }
}

/// Fritsch and Carlson's monotone cubic through the points `(x, y)`, at `at`: it never
/// overshoots, so a value that rises from point to point never dips between them.
fn hermite(x: &[f64], y: &[f64], at: f64) -> f64 {
    let count = x.len();
    let secants: Vec<f64> = (0..count - 1)
        .map(|n| (y[n + 1] - y[n]) / (x[n + 1] - x[n]))
        .collect();
    let mut tangents = vec![0.0; count];
    tangents[0] = secants[0];
    tangents[count - 1] = secants[count - 2];
    for n in 1..count - 1 {
        let (left, right) = (secants[n - 1], secants[n]);
        if left * right > 0.0 {
            tangents[n] =
                3.0 * (left + right) / ((2.0 * right + left) / left + (right + 2.0 * left) / right);
        }
    }
    let at = at.clamp(x[0], x[count - 1]);
    let n = (0..count - 1).rfind(|&n| x[n] <= at).unwrap_or(0);
    let width = x[n + 1] - x[n];
    let u = (at - x[n]) / width;

    (2.0 * u.powi(3) - 3.0 * u.powi(2) + 1.0) * y[n]
        + (u.powi(3) - 2.0 * u.powi(2) + u) * width * tangents[n]
        + (-2.0 * u.powi(3) + 3.0 * u.powi(2)) * y[n + 1]
        + (u.powi(3) - u.powi(2)) * width * tangents[n + 1]
}

/// The themes the writer has: beresta's own, then those in the configuration folder's
/// `themes/`, by name, skipping any that cannot be read.
#[must_use]
pub fn available(config: Option<&Path>) -> Vec<Theme> {
    let mut themes = vec![Theme::beresta()];
    let mut found: Vec<Theme> = config
        .map(|folder| folder.join(THEMES_FOLDER))
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .filter_map(|path| Theme::read(&path).ok())
        .filter(|theme| theme.name != themes[0].name)
        .collect();
    found.sort_by(|one, two| one.name.cmp(&two.name));
    themes.extend(found);

    themes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berestas_theme_reads_and_its_stops_are_its_files() {
        let theme = Theme::parse(BERESTA, "beresta").expect("it reads");
        assert_eq!(theme.name, "Beresta");
        assert!(theme.stops[0].is_dark() && theme.stops[1].is_dark());
        assert!(!theme.stops[2].is_dark());
        assert!(theme.scheme_at(1.0).is_print());
        for (place, stop) in [(0.0, theme.stops[0]), (0.5, theme.stops[1])] {
            let found = theme.scheme_at(place);
            assert_eq!(found.paper_color(), stop.paper_color(), "at {place}");
            assert_eq!(found.ink_color(), stop.ink_color(), "at {place}");
        }
    }

    #[test]
    fn every_place_on_the_path_keeps_body_text_legible() {
        let theme = Theme::beresta();
        for n in 0..=200 {
            let place = f64::from(n) / 200.0;
            let scheme = theme.scheme_at(place);
            let lc = contrast(scheme.ink_color(), scheme.paper_color());
            assert!(lc >= theme.floor - 0.5, "at {place}: {lc}");
        }
    }

    #[test]
    fn the_path_has_one_seam_between_soft_and_light_and_is_smooth_elsewhere() {
        let theme = Theme::beresta();
        let seams = theme.seams();
        assert_eq!(seams.len(), 1);
        let (place, before, after) = seams[0];
        assert!(
            place > 0.5 && place < 1.0,
            "between soft and light: {place}"
        );
        assert!(before.is_dark() && !after.is_dark());
        // The slider keeps one pace across the seam: the paper moves as far per step
        // on either side.
        let speed = |from: f64, to: f64| {
            distance(theme.scheme_at(from).paper, theme.scheme_at(to).paper) / (to - from)
        };
        let before_pace = speed(0.5, place - 1e-9);
        let after_pace = speed(place + 1e-9, 1.0);
        assert!(
            (before_pace - after_pace).abs() < 0.05 * after_pace,
            "{before_pace} against {after_pace}"
        );
        // Away from the seam a small step of the slider is a small step of the paper.
        let step = 0.005;
        for n in 0..200 {
            let place = f64::from(n) / 200.0;
            if (place - seams[0].0).abs() < 2.0 * step {
                continue;
            }
            let one = theme.scheme_at(place).paper;
            let two = theme.scheme_at(place + step).paper;
            let moved =
                ((two.l - one.l).powi(2) + (two.a - one.a).powi(2) + (two.b - one.b).powi(2))
                    .sqrt();
            assert!(moved < 0.02, "at {place}: {moved}");
        }
    }

    #[test]
    fn the_paper_dims_through_warm_tones_not_gray() {
        let theme = Theme::beresta();
        let (_, _, after) = theme.seams()[0];
        let paper = after.paper.polar();
        assert!(
            paper.c > 0.02,
            "the light side's dimmest paper is warm: {paper:?}"
        );
        assert!(
            (30.0..100.0).contains(&paper.h),
            "and its hue is warm: {paper:?}"
        );
    }

    #[test]
    fn a_theme_of_light_alone_is_given_dark_and_soft() {
        let theme = Theme::parse(
            "name = \"Plain\"\n[light]\npaper = \"#fbf8f2\"\nink = \"#111111\"\n",
            "plain",
        )
        .expect("it reads");
        assert!(theme.stops[0].is_dark() && theme.stops[1].is_dark());
        assert_eq!(Stop::at(0.5), Some(Stop::Soft));
        assert!(Theme::parse("name = 1", "bad").is_err());
        assert!(
            Theme::parse(
                "name = \"x\"\n[dark]\npaper = \"red\"\nink = \"#fff\"\n",
                "bad"
            )
            .is_err()
        );
    }

    #[test]
    fn the_writers_themes_follow_berestas() {
        let folder = tempfile::tempdir().expect("a temporary directory");
        let themes = folder.path().join(THEMES_FOLDER);
        std::fs::create_dir_all(&themes).expect("made");
        std::fs::write(themes.join("sea.toml"), "name = \"Sea\"\n").expect("written");
        std::fs::write(themes.join("broken.toml"), "name = ").expect("written");
        let names: Vec<String> = available(Some(folder.path()))
            .into_iter()
            .map(|theme| theme.name)
            .collect();
        assert_eq!(names, ["Beresta", "Sea"]);
    }
}
