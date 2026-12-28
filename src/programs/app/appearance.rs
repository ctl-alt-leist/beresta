//! The appearance: which theme dresses the window, and where along its slider, from its
//! darkest stop to its lightest, the window rests. A button in the title bar opens a small card
//! to set it at a glance, the theme's stops as swatches and the whole path as a slider; the View
//! menu holds the same choices and steps the slider by keys.

use std::path::{Path, PathBuf};

use beresta::document::layout::pages::Item;
use beresta::document::layout::units::Color;
use beresta::document::render::screen::PAPER;
use beresta::theme::{Role, Scheme, Theme};

use crate::ui::{self, BORDER, LabelLook, MUTED, Ui};

/// The window's own color for each role a theme may set: what it is drawn
/// in, toned, when the theme leaves the role alone, and what the painter
/// knows the role by.
pub const ROLES: [(Role, Color); 11] = [
    (Role::Chrome, ui::CHROME),
    (Role::Hover, ui::HOVER),
    (Role::Active, ui::ACTIVE),
    (Role::Border, ui::BORDER),
    (Role::Faint, ui::FAINT),
    (Role::Text, ui::TEXT),
    (Role::Muted, ui::MUTED),
    (Role::Accent, crate::note::CARET),
    (Role::Selection, crate::note::SELECTED),
    (Role::Mark, crate::find::MARK),
    (Role::Misspelled, crate::note::MISSPELLED),
];

/// The theme and the place along its slider.
#[derive(Clone, Debug)]
pub struct Appearance {
    /// The themes there are to choose from, beresta's first.
    pub themes: Vec<Theme>,
    /// The one in force, by its place in `themes`.
    pub theme: usize,
    /// The name of the theme the writer chose, kept while it is not offered,
    /// beyond the project that holds it, so that it is in force again where
    /// it is.
    pub chosen: Option<String>,
    /// The configuration folder whose `themes` are offered.
    pub config: Option<PathBuf>,
    /// The project whose `.beresta/themes` are offered: the open file's.
    pub project: Option<PathBuf>,
    /// Where along the slider the window rests: 0 at the theme's darkest stop, 1 at its
    /// lightest.
    pub place: f64,
    /// Whether the slider is being dragged, so pictures, slow to tone,
    /// wait until it rests.
    pub is_sliding: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::new(vec![Theme::beresta()], None, None)
    }
}

impl Appearance {
    /// The appearance among `themes` with the one named `theme` in force,
    /// at `place`: beresta's own, at light, for what is not given or not
    /// there.
    #[must_use]
    pub fn new(themes: Vec<Theme>, theme: Option<&str>, place: Option<f64>) -> Self {
        let themes = if themes.is_empty() {
            vec![Theme::beresta()]
        } else {
            themes
        };
        let found = theme
            .and_then(|name| themes.iter().position(|listed| listed.name == name))
            .unwrap_or(0);

        Self {
            themes,
            theme: found,
            chosen: theme.map(str::to_owned),
            config: None,
            project: None,
            place: place.unwrap_or(1.0).clamp(0.0, 1.0),
            is_sliding: false,
        }
    }

    /// The themes offered beyond any project, the writer's among them, from
    /// the configuration folder, with the one named `theme` in force at
    /// `place`.
    #[must_use]
    pub fn of_writer(theme: Option<&str>, place: Option<f64>) -> Self {
        let config = beresta::config::folder();
        let mut appearance = Self::new(
            beresta::theme::available(config.as_deref(), None),
            theme,
            place,
        );
        appearance.config = config;

        appearance
    }

    /// Offers the themes of `project`, the open file's, in place of those of
    /// the project before; true when the themes offered changed.
    pub fn follow(&mut self, project: Option<&Path>) -> bool {
        let is_new = self.project.as_deref() != project;
        if is_new {
            self.project = project.map(Path::to_owned);
            self.reread();
        }

        is_new
    }

    /// Reads the themes offered again, the one chosen in force where it is
    /// offered and beresta's own where it is not.
    pub fn reread(&mut self) {
        self.themes = beresta::theme::available(self.config.as_deref(), self.project.as_deref());
        self.theme = self
            .chosen
            .as_deref()
            .and_then(|name| self.themes.iter().position(|theme| theme.name == name))
            .unwrap_or(0);
    }

    /// The name of the theme chosen, as it is remembered: the one in force
    /// unless one chosen is not offered here.
    #[must_use]
    pub fn chosen(&self) -> String {
        self.chosen
            .clone()
            .unwrap_or_else(|| self.theme().name.clone())
    }

    /// Puts the theme in place `n` of `themes` in force, as chosen.
    pub fn choose(&mut self, n: usize) {
        if let Some(theme) = self.themes.get(n) {
            self.theme = n;
            self.chosen = Some(theme.name.clone());
        }
    }

    /// The theme in force.
    #[must_use]
    pub fn theme(&self) -> &Theme {
        &self.themes[self.theme.min(self.themes.len() - 1)]
    }

    /// The scheme the window is shown in.
    #[must_use]
    pub fn scheme(&self) -> Scheme {
        self.theme().scheme_at(self.place)
    }

    /// The window's own colors the theme dresses at the slider's place,
    /// each with the color it is drawn in.
    #[must_use]
    pub fn dress(&self) -> Vec<(Color, Color)> {
        self.theme().dress(self.place, &ROLES)
    }

    /// The stop the slider rests on, by its place among the theme's stops, if it rests on one.
    #[must_use]
    pub fn stop(&self) -> Option<usize> {
        self.theme().stop_at(self.place)
    }

    /// Rests the slider on the theme's `n`th stop.
    pub fn rest_on(&mut self, n: usize) {
        let place = self.theme().stops.get(n).map(|stop| stop.place);
        if let Some(place) = place {
            self.set_place(place);
        }
    }

    /// Rests the slider at `place`.
    pub fn set_place(&mut self, place: f64) {
        self.place = place.clamp(0.0, 1.0);
    }

    /// Moves the slider a step toward light, or toward dark: a quarter of the way between two
    /// stops, on a grid that meets every stop.
    pub fn step(&mut self, is_lighter: bool) {
        let step = self.theme().step();
        if step > 0.0 {
            // The next point of the grid in the step's direction, so a slider resting between
            // two points moves to the nearer one ahead rather than past it.
            let at = self.place / step;
            let steps = if is_lighter {
                (at + 1e-6).floor() + 1.0
            } else {
                (at - 1e-6).ceil() - 1.0
            };
            self.set_place(steps * step);
        }
    }

    /// Puts the theme named `name` in force, as chosen.
    pub fn choose_theme(&mut self, name: &str) {
        if let Some(found) = self.themes.iter().position(|theme| theme.name == name) {
            self.choose(found);
        }
    }

    /// Puts the theme after the one in force in force, around to the first,
    /// as chosen.
    pub fn next_theme(&mut self) {
        self.choose((self.theme + 1) % self.themes.len());
    }
}

// =============================================================================
// The card
// =============================================================================

/// The card's size.
const CARD: (f32, f32) = (244.0, 150.0);
/// The space inside its edge.
const INSET: f32 = 12.0;
/// A swatch's height.
const SWATCH_HEIGHT: f32 = 46.0;
/// The space between two swatches.
const SWATCH_GAP: f32 = 8.0;
/// The slider's track: its top within the card, and its height.
const TRACK_TOP: f32 = 86.0;
const TRACK: f32 = 16.0;
/// How many strips the track is drawn in.
const STRIPS: u16 = 110;

/// What a press on the card does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Rests the slider on a stop, by its place among the theme's stops.
    Stop(usize),
    /// Begins sliding, at this place.
    Slide(f64),
    /// Puts the next theme in force.
    Theme,
    /// Nothing, but the card keeps the press.
    Card,
    /// Lands beside the card, which closes it.
    Outside,
}

/// The appearance card, open under the title bar's button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    /// Its top-left corner.
    pub origin: (f32, f32),
    /// How many stops it shows as swatches: the theme's.
    pub stops: usize,
}

impl Card {
    /// The card hanging from the button whose bottom-right corner is
    /// `corner`, kept inside a window `size` big, for a theme of `stops`.
    #[must_use]
    pub fn under(corner: (f32, f32), size: (f32, f32), stops: usize) -> Self {
        let left = (corner.0 - CARD.0).clamp(0.0, (size.0 - CARD.0).max(0.0));

        Self {
            origin: (left, corner.1 + 4.0),
            stops,
        }
    }

    /// Its frame: left, top, width, height.
    #[must_use]
    pub fn frame(&self) -> (f32, f32, f32, f32) {
        (self.origin.0, self.origin.1, CARD.0, CARD.1)
    }

    /// A swatch's size: the card's width shared among the stops.
    fn swatch(self) -> (f32, f32) {
        // A theme has a handful of stops.
        #[allow(clippy::cast_precision_loss)]
        let count = self.stops.max(1) as f32;
        let width = (CARD.0 - 2.0 * INSET - (count - 1.0) * SWATCH_GAP) / count;

        (width, SWATCH_HEIGHT)
    }

    fn swatch_origin(self, n: usize) -> (f32, f32) {
        #[allow(clippy::cast_precision_loss)]
        let across = n as f32 * (self.swatch().0 + SWATCH_GAP);

        (self.origin.0 + INSET + across, self.origin.1 + INSET + 16.0)
    }

    fn track(self) -> (f32, f32, f32) {
        (
            self.origin.0 + INSET,
            self.origin.1 + TRACK_TOP,
            CARD.0 - 2.0 * INSET,
        )
    }

    /// The place on the slider at `x`.
    #[must_use]
    pub fn place_at(self, x: f32) -> f64 {
        let (left, _, width) = self.track();

        f64::from(((x - left) / width).clamp(0.0, 1.0))
    }

    /// What a press at `point` does.
    #[must_use]
    pub fn hit(self, point: (f32, f32)) -> Hit {
        let (left, top, width, height) = self.frame();
        let inside = |origin: (f32, f32), size: (f32, f32)| {
            point.0 >= origin.0
                && point.0 < origin.0 + size.0
                && point.1 >= origin.1
                && point.1 < origin.1 + size.1
        };
        let (track_left, track_top, track_width) = self.track();
        let swatch = (0..self.stops).find(|n| inside(self.swatch_origin(*n), self.swatch()));
        if let Some(n) = swatch {
            Hit::Stop(n)
        } else if inside(
            (track_left - 6.0, track_top - 8.0),
            (track_width + 12.0, TRACK + 16.0),
        ) {
            Hit::Slide(self.place_at(point.0))
        } else if inside((left, top + CARD.1 - 30.0), (width, 30.0)) {
            Hit::Theme
        } else if inside((left, top), (width, height)) {
            Hit::Card
        } else {
            Hit::Outside
        }
    }

    /// The theme's stops as swatches, each its paper with its name in its ink, the one the
    /// slider rests on ringed.
    fn swatches(&self, ui: &mut Ui, appearance: &Appearance) -> Vec<Item> {
        let mut as_is = Vec::new();
        let current = appearance.stop();
        let swatch = self.swatch();
        for (n, stop) in appearance.theme().stops.iter().enumerate() {
            let scheme = stop.scheme;
            let origin = self.swatch_origin(n);
            let ink = scheme.ink_color();
            let is_current = current == Some(n);
            let ring = if is_current {
                appearance.scheme().ink_color()
            } else {
                Scheme::tone(&appearance.scheme(), ui::BORDER)
            };
            let thick = if is_current { 2.0 } else { 1.0 };
            as_is.push(ui::fill(
                (origin.0 - thick, origin.1 - thick),
                (swatch.0 + 2.0 * thick, swatch.1 + 2.0 * thick),
                ring,
            ));
            as_is.push(ui::fill(origin, swatch, scheme.paper_color()));
            let look = LabelLook {
                size: 12.0,
                ..LabelLook::PLAIN.in_color(ink)
            };
            let name_width = ui.width(&stop.name, look).min(swatch.0);
            as_is.extend(ui.label(
                &stop.name,
                look,
                (
                    origin.0 + 0.5 * (swatch.0 - name_width),
                    ui::baseline_in(origin.1, swatch.1, look),
                ),
                swatch.0,
            ));
        }

        as_is
    }

    /// What is drawn: the items toned with the rest of the chrome, and
    /// those drawn as they are, the swatches and the track, which show
    /// the schemes themselves.
    pub fn items(&self, ui: &mut Ui, appearance: &Appearance) -> (Vec<Item>, Vec<Item>) {
        let (left, top, width, height) = self.frame();
        let mut toned = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        let mut as_is = Vec::new();
        let small = LabelLook {
            size: 11.0,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        toned.extend(ui.label(
            "Appearance",
            small,
            (left + INSET, top + INSET + 6.0),
            width,
        ));
        let theme = appearance.theme();
        as_is.extend(self.swatches(ui, appearance));
        let (track_left, track_top, track_width) = self.track();
        let strip = track_width / f32::from(STRIPS);
        for n in 0..STRIPS {
            let place = (f64::from(n) + 0.5) / f64::from(STRIPS);
            let scheme = theme.scheme_at(place);
            let x = track_left + f32::from(n) * strip;
            // A little over a strip wide, so no seam of the background
            // shows between strips.
            as_is.push(ui::fill(
                (x, track_top),
                (strip + 0.6, TRACK),
                scheme.paper_color(),
            ));
            as_is.push(ui::fill(
                (x, track_top + 0.5 * TRACK - 1.0),
                (strip + 0.6, 2.0),
                scheme.ink_color(),
            ));
        }
        // The knob: a bar across the track, in the window's own ink, on a
        // ring of its paper.
        #[allow(clippy::cast_possible_truncation)]
        let knob_x = track_left + (appearance.place as f32) * track_width;
        let shown = appearance.scheme();
        as_is.push(ui::fill(
            (knob_x - 3.0, track_top - 5.0),
            (6.0, TRACK + 10.0),
            shown.paper_color(),
        ));
        as_is.push(ui::fill(
            (knob_x - 1.5, track_top - 4.0),
            (3.0, TRACK + 8.0),
            shown.ink_color(),
        ));
        for stop in &theme.stops {
            let name = stop.name.to_lowercase();
            let look = small;
            let name_width = ui.width(&name, look);
            #[allow(clippy::cast_possible_truncation)]
            let x = track_left + (stop.place as f32) * track_width;
            let x = (x - 0.5 * name_width).clamp(track_left, track_left + track_width - name_width);
            toned.extend(ui.label(&name, look, (x, track_top + TRACK + 14.0), name_width + 1.0));
        }
        let theme_text = if appearance.themes.len() > 1 {
            format!("Theme: {}  ›", theme.name)
        } else {
            format!("Theme: {}", theme.name)
        };
        toned.extend(ui.label(
            &theme_text,
            small,
            (left + INSET, top + height - 10.0),
            width - 2.0 * INSET,
        ));

        (toned, as_is)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_meet_the_stops_and_stay_on_the_slider() {
        let mut appearance = Appearance::default();
        let last = appearance.theme().stops.len() - 1;
        assert_eq!(appearance.stop(), Some(last));
        appearance.step(true);
        assert!((appearance.place - 1.0).abs() < 1e-9);
        // Four steps from one stop reach the next, down to the first.
        for n in (0..last).rev() {
            for _ in 0..4 {
                appearance.step(false);
            }
            assert_eq!(appearance.stop(), Some(n));
        }
        appearance.step(false);
        assert!(appearance.place.abs() < 1e-9, "it stays on the slider");
        appearance.set_place(0.4);
        appearance.step(true);
        assert!(
            (appearance.place - 5.0 / 12.0).abs() < 1e-9,
            "steps keep to the grid"
        );
        appearance.set_place(0.4);
        appearance.step(false);
        assert!(
            (appearance.place - 4.0 / 12.0).abs() < 1e-9,
            "and go to its nearer point behind"
        );
    }

    #[test]
    fn a_theme_not_there_is_berestas() {
        let appearance = Appearance::new(vec![Theme::beresta()], Some("Gone"), Some(1.0 / 3.0));
        assert_eq!(appearance.theme().name, "Beresta");
        assert_eq!(appearance.stop(), Some(1));
        assert!(appearance.scheme().is_dark());
    }

    #[test]
    fn the_card_answers_its_swatches_its_track_and_the_space_beside_it() {
        let card = Card::under((900.0, 40.0), (1000.0, 700.0), 4);
        let (left, top, width, height) = card.frame();
        assert!(left + width <= 1000.0);
        for n in 0..4 {
            let origin = card.swatch_origin(n);
            assert_eq!(card.hit((origin.0 + 5.0, origin.1 + 5.0)), Hit::Stop(n));
        }
        let last = card.swatch_origin(3);
        assert!(
            last.0 + card.swatch().0 <= left + width - INSET + 0.01,
            "the swatches fit"
        );
        let (track_left, track_top, track_width) = card.track();
        let Hit::Slide(place) = card.hit((track_left + 0.25 * track_width, track_top + 4.0)) else {
            panic!("the track slides");
        };
        assert!((place - 0.25).abs() < 1e-3);
        assert_eq!(card.hit((left + 20.0, top + height - 10.0)), Hit::Theme);
        assert_eq!(card.hit((left - 30.0, top)), Hit::Outside);
    }
}
