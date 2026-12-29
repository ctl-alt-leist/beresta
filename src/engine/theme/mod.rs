//! Themes: how the window is dressed at each place along the appearance slider, from its
//! darkest stop to its lightest.
//!
//! A theme lists its stops in order, each a named [`Scheme`] of paper and ink, placed evenly
//! along the slider from 0 to 1, and the slider may rest anywhere between. Between two stops of
//! the same polarity the
//! path is smooth: a monotone cubic carries the place through the stops, and paper and ink move
//! between neighbors in OKLCH, the paper bowing into warm tones on the way so it never passes
//! through dull gray. Between two stops of opposite polarity the path cannot be smooth, since a
//! continuous path from dark ink on light paper to light ink on dark paper must pass a place
//! where the two are equally light. There it has a seam: each side runs from its stop toward the
//! other's paper for as long as its own ink stays legible, at least `floor` of APCA contrast,
//! and the slider crosses from the last legible scheme of one polarity to the first of the
//! other. `docs/2. Developer Guide/13. Themes.md` sets out the reasoning, and `docs/+code/` draws it.

pub(crate) mod color;
pub(crate) mod tone;
pub mod window;

use crate::files::{PROJECT_DIRECTORY, THEMES_FOLDER};
use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use thiserror::Error;

use crate::document::layout::units::Color;
use crate::theme::color::{Lab, Lch, contrast};
pub use crate::theme::tone::{Scheme, Table};
pub use crate::theme::window::{Role, Window};

/// beresta's own theme, as written in `assets/themes/`.
pub const BERESTA: &str = include_str!("../../../assets/themes/beresta.toml");

/// The classic schemes built in beside beresta's own, each a theme file in
/// `assets/themes/`, listed after it.
pub const CLASSICS: [(&str, &str); 4] = [
    (
        "gruvbox",
        include_str!("../../../assets/themes/gruvbox.toml"),
    ),
    ("nord", include_str!("../../../assets/themes/nord.toml")),
    ("sepia", include_str!("../../../assets/themes/sepia.toml")),
    (
        "solarized",
        include_str!("../../../assets/themes/solarized.toml"),
    ),
];

/// Chroma below which a color has no hue worth keeping.
const GRAY: f64 = 0.004;

/// One of a theme's named places on the slider.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    /// Its name, as the menus and the card give it.
    pub name: String,
    /// Its place on the slider, from 0 to 1.
    pub place: f64,
    /// Its paper and ink.
    pub scheme: Scheme,
    /// The window's colors set exactly at this stop.
    pub window: Window,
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
    /// A window table names a role there is not.
    #[error("{0}: the window has no part called {1}")]
    Role(String, String),
    /// The file lists no stop.
    #[error("{0}: a theme lists at least one stop, under [[stops]]")]
    NoStops(String),
}

/// A stop as a theme file writes it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopFile {
    name: String,
    paper: String,
    ink: String,
    #[serde(default = "one")]
    chroma: f64,
    #[serde(default)]
    window: BTreeMap<String, String>,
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
    #[serde(default)]
    window: BTreeMap<String, String>,
    #[serde(default)]
    stops: Vec<StopFile>,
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

/// Where a theme is kept, which says where it is offered: beresta's own and
/// the classics everywhere, the writer's on every project, a project's
/// while one of its notes is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// beresta's own.
    Beresta,
    /// A classic scheme built in beside it.
    Classic,
    /// The writer's, in the configuration folder's `themes`.
    #[default]
    Writer,
    /// A project's, in its `.beresta/themes`.
    Project,
}

impl Source {
    /// The heading the menus list its themes under; none for beresta's own.
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            Self::Beresta => "",
            Self::Classic => "Classics",
            Self::Writer => "Yours",
            Self::Project => "This Project",
        }
    }
}

/// A theme: its name, its stops, and the path drawn through them.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Its name, as the menus give it.
    pub name: String,
    /// Where it is kept.
    pub source: Source,
    /// How far the paper bows into warm tones between stops, in OKLCH chroma.
    pub warmth: f64,
    /// The least APCA contrast body text keeps anywhere along the path.
    pub floor: f64,
    /// Its stops, from dark to light.
    pub stops: Vec<Stop>,
    /// The window's colors it sets for every stop, as print colors toned with the page.
    pub window: Window,
    /// The path's keyframes, in runs of one polarity: the stops, and the two sides of each
    /// seam.
    runs: Vec<Vec<Keyframe>>,
}

impl Theme {
    /// beresta's own theme.
    #[must_use]
    pub fn beresta() -> Self {
        // The theme is built into beresta and tested to read.
        let mut theme = Self::parse(BERESTA, "beresta").unwrap_or_else(|_| {
            Self::from_stops(
                "Beresta",
                vec![("Light".to_owned(), Scheme::PRINT)],
                warmth(),
                floor(),
            )
        });
        theme.source = Source::Beresta;

        theme
    }

    /// The theme written in `text`, read from `origin`.
    ///
    /// # Errors
    ///
    /// The text is not a theme, a color in it is not a color, or it lists no stop.
    pub fn parse(text: &str, origin: &str) -> Result<Self, ThemeError> {
        let file: ThemeFile =
            toml::from_str(text).map_err(|error| ThemeError::Parse(origin.to_owned(), error))?;
        let color = |text: &str| {
            Color::parse(text)
                .map(Lab::from_color)
                .ok_or_else(|| ThemeError::Color(origin.to_owned(), text.to_owned()))
        };
        let stops = file
            .stops
            .iter()
            .map(|stop| {
                let scheme = Scheme {
                    paper: color(&stop.paper)?,
                    ink: color(&stop.ink)?,
                    chroma: stop.chroma,
                };
                Ok((stop.name.clone(), scheme))
            })
            .collect::<Result<Vec<_>, ThemeError>>()?;

        let window = Window::parse(&file.window, origin)?;
        let stop_windows = file
            .stops
            .iter()
            .map(|stop| Window::parse(&stop.window, origin))
            .collect::<Result<Vec<_>, ThemeError>>()?;

        if stops.is_empty() {
            Err(ThemeError::NoStops(origin.to_owned()))
        } else {
            let mut theme = Self::from_stops(&file.name, stops, file.warmth, file.floor);
            theme.window = window;
            for (stop, window) in theme.stops.iter_mut().zip(stop_windows) {
                stop.window = window;
            }
            Ok(theme)
        }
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

    /// The theme with these stops, named and in order from dark to light, placed evenly along
    /// the slider, its path drawn.
    #[must_use]
    pub fn from_stops(name: &str, stops: Vec<(String, Scheme)>, warmth: f64, floor: f64) -> Self {
        let last = stops.len().saturating_sub(1).max(1);
        let stops = stops
            .into_iter()
            .enumerate()
            .map(|(n, (name, scheme))| {
                // A theme has a handful of stops.
                #[allow(clippy::cast_precision_loss)]
                let place = n as f64 / last as f64;
                Stop {
                    name,
                    place,
                    scheme,
                    window: Window::default(),
                }
            })
            .collect();
        let mut theme = Self {
            name: name.to_owned(),
            warmth,
            floor,
            stops,
            window: Window::default(),
            source: Source::default(),
            runs: Vec::new(),
        };
        theme.runs = theme.keyframes();

        theme
    }

    /// The stop at `place`, by its place among the stops, if the place is one.
    #[must_use]
    pub fn stop_at(&self, place: f64) -> Option<usize> {
        self.stops
            .iter()
            .position(|stop| (stop.place - place).abs() < 1e-3)
    }

    /// How far one step of the keys moves the slider: a quarter of the way between two stops,
    /// so that steps land on every stop; none for a theme of one stop.
    #[must_use]
    pub fn step(&self) -> f64 {
        // A theme has a handful of stops.
        #[allow(clippy::cast_precision_loss)]
        let gaps = self.stops.len().saturating_sub(1) as f64;

        if gaps > 0.0 { 0.25 / gaps } else { 0.0 }
    }

    /// The stops grouped into runs of one polarity, a run ending, where the next stop is of
    /// the other polarity, at its edge, the seam between the two stops.
    fn keyframes(&self) -> Vec<Vec<Keyframe>> {
        let stops: Vec<Keyframe> = self
            .stops
            .iter()
            .map(|stop| Keyframe {
                place: stop.place,
                scheme: stop.scheme,
            })
            .collect();
        let mut runs: Vec<Vec<Keyframe>> = stops
            .first()
            .map(|first| vec![*first])
            .into_iter()
            .collect();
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

/// The themes offered: beresta's own, then the classic schemes, the writer's in the
/// configuration folder's `themes`, and the project's in its `.beresta/themes`, each group
/// by name. Of two by one name the nearer stands, the project's before the writer's and the
/// writer's before a classic; none stands in for beresta's own, and a file that cannot be
/// read is skipped.
#[must_use]
pub fn available(config: Option<&Path>, project: Option<&Path>) -> Vec<Theme> {
    let beresta = Theme::beresta();
    let classics = CLASSICS
        .iter()
        .filter_map(|(origin, text)| Theme::parse(text, origin).ok())
        .map(|theme| (Source::Classic, theme));
    let writers = config
        .map(|folder| folder.join(THEMES_FOLDER))
        .into_iter()
        .flat_map(|folder| read_folder(&folder))
        .map(|theme| (Source::Writer, theme));
    let projects = project
        .map(|root| root.join(PROJECT_DIRECTORY).join(THEMES_FOLDER))
        .into_iter()
        .flat_map(|folder| read_folder(&folder))
        .map(|theme| (Source::Project, theme));
    let mut nearest: BTreeMap<String, Theme> = BTreeMap::new();
    for (source, mut theme) in classics.chain(writers).chain(projects) {
        theme.source = source;
        if theme.name != beresta.name {
            nearest.insert(theme.name.clone(), theme);
        }
    }
    let mut found: Vec<Theme> = nearest.into_values().collect();
    found.sort_by(|one, two| (one.source, &one.name).cmp(&(two.source, &two.name)));

    std::iter::once(beresta).chain(found).collect()
}

/// The themes in the files of `folder`, skipping any that cannot be read.
fn read_folder(folder: &Path) -> Vec<Theme> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .filter_map(|path| Theme::read(&path).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_classics_yours_and_the_projects_follow_berestas_and_the_nearest_of_a_name_stands() {
        for (origin, text) in CLASSICS {
            assert!(Theme::parse(text, origin).is_ok(), "{origin}");
        }
        let listed = |config: &Path, project: Option<&Path>| -> Vec<(Source, String, String)> {
            available(Some(config), project)
                .into_iter()
                .map(|theme| (theme.source, theme.name, theme.stops[0].name.clone()))
                .collect()
        };
        let one_stop = |name: &str, stop: &str| {
            format!(
                "name = \"{name}\"\n[[stops]]\nname = \"{stop}\"\npaper = \"#ffffff\"\nink = \"#000000\"\n"
            )
        };
        let config = tempfile::tempdir().expect("a folder");
        let names = |config: &Path, project: Option<&Path>| -> Vec<String> {
            listed(config, project)
                .into_iter()
                .map(|(_, name, _)| name)
                .collect()
        };
        assert_eq!(
            names(config.path(), None),
            ["Beresta", "Gruvbox", "Nord", "Sepia", "Solarized"]
        );

        let yours = config.path().join(THEMES_FOLDER);
        std::fs::create_dir_all(&yours).expect("made");
        std::fs::write(yours.join("nord.toml"), one_stop("Nord", "Mine")).expect("written");
        std::fs::write(yours.join("sea.toml"), one_stop("Sea", "Mine")).expect("written");
        std::fs::write(yours.join("beresta.toml"), one_stop("Beresta", "Mine")).expect("written");
        let project = tempfile::tempdir().expect("a folder");
        let projects = project.path().join(PROJECT_DIRECTORY).join(THEMES_FOLDER);
        std::fs::create_dir_all(&projects).expect("made");
        std::fs::write(projects.join("sea.toml"), one_stop("Sea", "Its")).expect("written");
        std::fs::write(projects.join("dusk.toml"), one_stop("Dusk", "Its")).expect("written");
        std::fs::write(projects.join("broken.toml"), "name = ").expect("written");

        assert_eq!(
            listed(config.path(), Some(project.path())),
            [
                (Source::Beresta, "Beresta".into(), "Dark".into()),
                (Source::Classic, "Gruvbox".into(), "Dark".into()),
                (Source::Classic, "Sepia".into(), "Sepia".into()),
                (Source::Classic, "Solarized".into(), "Dark".into()),
                (Source::Writer, "Nord".into(), "Mine".into()),
                (Source::Project, "Dusk".into(), "Its".into()),
                (Source::Project, "Sea".into(), "Its".into()),
            ]
        );
        assert_eq!(
            names(config.path(), None),
            ["Beresta", "Gruvbox", "Sepia", "Solarized", "Nord", "Sea"],
            "the project's are offered only with it"
        );
    }

    #[test]
    fn berestas_theme_reads_and_its_stops_are_its_files() {
        let theme = Theme::parse(BERESTA, "beresta").expect("it reads");
        assert_eq!(theme.name, "Beresta");
        let names: Vec<&str> = theme.stops.iter().map(|stop| stop.name.as_str()).collect();
        assert_eq!(names, ["Dark", "Dusk", "Dawn", "Light"]);
        let darks: Vec<bool> = theme
            .stops
            .iter()
            .map(|stop| stop.scheme.is_dark())
            .collect();
        assert_eq!(darks, [true, true, false, false]);
        assert!(theme.scheme_at(1.0).is_print());
        for stop in &theme.stops {
            let found = theme.scheme_at(stop.place);
            assert_eq!(
                found.paper_color(),
                stop.scheme.paper_color(),
                "{}",
                stop.name
            );
            assert_eq!(found.ink_color(), stop.scheme.ink_color(), "{}", stop.name);
            assert_eq!(
                theme.stop_at(stop.place).map(|n| &theme.stops[n]),
                Some(stop)
            );
        }
        assert_eq!(theme.stop_at(0.5), None);
    }

    #[test]
    fn the_stops_stand_evenly_and_the_steps_land_on_each() {
        let theme = Theme::beresta();
        let places: Vec<f64> = theme.stops.iter().map(|stop| stop.place).collect();
        for (place, expected) in places.iter().zip([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]) {
            assert!((place - expected).abs() < 1e-9, "{places:?}");
        }
        let step = theme.step();
        for stop in &theme.stops {
            let steps = stop.place / step;
            assert!(
                (steps - steps.round()).abs() < 1e-9,
                "{} is on the grid",
                stop.name
            );
        }
        let alone = Theme::from_stops("One", vec![("Only".to_owned(), Scheme::PRINT)], 0.0, 75.0);
        assert!(
            alone.step().abs() < f64::EPSILON,
            "one stop has nowhere to step"
        );
        assert!(alone.scheme_at(0.3).is_print());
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
    fn the_path_has_one_seam_between_dusk_and_dawn_and_is_smooth_elsewhere() {
        let theme = Theme::beresta();
        let seams = theme.seams();
        assert_eq!(seams.len(), 1);
        let (place, before, after) = seams[0];
        let (dusk, dawn) = (theme.stops[1].place, theme.stops[2].place);
        assert!(
            place > dusk && place < dawn,
            "between dusk and dawn: {place}"
        );
        assert!(before.is_dark() && !after.is_dark());
        assert!(
            1.0 - place > 0.4,
            "the light side has room on the slider: {place}"
        );
        // The slider keeps one pace across the seam: the paper moves as far per step
        // on either side.
        let speed = |from: f64, to: f64| {
            distance(theme.scheme_at(from).paper, theme.scheme_at(to).paper) / (to - from)
        };
        let before_pace = speed(dusk, place - 1e-9);
        let after_pace = speed(place + 1e-9, dawn);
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
            assert!(distance(one, two) < 0.02, "at {place}");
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
        // Between two papers the path bows above the straight chord into warmer tones.
        let (dawn, light) = (theme.stops[2].scheme.paper, theme.stops[3].scheme.paper);
        for n in 1..10 {
            let share = f64::from(n) / 10.0;
            let bowed_chroma = bowed(dawn, light, share, theme.warmth).polar().c;
            let straight_chroma = bowed(dawn, light, share, 0.0).polar().c;
            assert!(bowed_chroma > straight_chroma, "at {share}");
        }
    }

    #[test]
    fn a_theme_lists_its_stops_and_one_with_none_is_refused() {
        let theme = Theme::parse(
            "name = \"Plain\"\n[[stops]]\nname = \"Night\"\npaper = \"#101010\"\nink = \"#eeeeee\"\n\n\
             [[stops]]\nname = \"Day\"\npaper = \"#fbf8f2\"\nink = \"#111111\"\n",
            "plain",
        )
        .expect("it reads");
        let names: Vec<&str> = theme.stops.iter().map(|stop| stop.name.as_str()).collect();
        assert_eq!(names, ["Night", "Day"]);
        assert_eq!(theme.seams().len(), 1);
        assert!(matches!(
            Theme::parse("name = \"Empty\"\n", "empty"),
            Err(ThemeError::NoStops(_))
        ));
        assert!(Theme::parse("name = 1", "bad").is_err());
        assert!(
            Theme::parse(
                "name = \"x\"\n[[stops]]\nname = \"A\"\npaper = \"red\"\nink = \"#fff\"\n",
                "bad"
            )
            .is_err()
        );
    }
}
