//! The window's colors as a theme may set them: each a named role, given for every stop as a
//! print color toned with the page, in the theme's `[window]` table, or exactly for one stop,
//! in that stop's own. A role the theme leaves alone is the app's own color, toned as every
//! color is.

use std::collections::BTreeMap;

use crate::document::layout::units::Color;
use crate::theme::color::Lab;
use crate::theme::{Theme, ThemeError};

/// A part of the window a theme may color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Behind the sidebar, the title bar, and the cards.
    Chrome,
    /// Behind the row the pointer is over.
    Hover,
    /// Behind the open file's row and a card's chosen row.
    Active,
    /// The lines between the parts of the window.
    Border,
    /// The faintest rules.
    Faint,
    /// The chrome's text.
    Text,
    /// The chrome's quieter text.
    Muted,
    /// The cursor, the drag line, and the buttons that do a card's work.
    Accent,
    /// Behind selected text.
    Selection,
    /// Behind a match of find.
    Mark,
    /// The dots under a misspelled word.
    Misspelled,
}

impl Role {
    /// Every role, in the order the theme file's tables list them.
    pub const ALL: [Self; 11] = [
        Self::Chrome,
        Self::Hover,
        Self::Active,
        Self::Border,
        Self::Faint,
        Self::Text,
        Self::Muted,
        Self::Accent,
        Self::Selection,
        Self::Mark,
        Self::Misspelled,
    ];

    /// Its key in a theme file's tables.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Hover => "hover",
            Self::Active => "active",
            Self::Border => "border",
            Self::Faint => "faint",
            Self::Text => "text",
            Self::Muted => "muted",
            Self::Accent => "accent",
            Self::Selection => "selection",
            Self::Mark => "mark",
            Self::Misspelled => "misspelled",
        }
    }

    /// The role a theme file's key names, if any.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.key() == key)
    }
}

/// The colors a theme gives some of the window's roles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window(BTreeMap<Role, Color>);

impl Window {
    /// The color given `role`, if one is.
    #[must_use]
    pub fn get(&self, role: Role) -> Option<Color> {
        self.0.get(&role).copied()
    }

    /// The window a theme file's `table` writes, read from `origin`.
    ///
    /// # Errors
    ///
    /// A key names no role, or a value is not a color.
    pub fn parse(table: &BTreeMap<String, String>, origin: &str) -> Result<Self, ThemeError> {
        let roles = table
            .iter()
            .map(|(key, value)| {
                let role = Role::of_key(key)
                    .ok_or_else(|| ThemeError::Role(origin.to_owned(), key.clone()))?;
                let color = Color::parse(value)
                    .ok_or_else(|| ThemeError::Color(origin.to_owned(), value.clone()))?;
                Ok((role, color))
            })
            .collect::<Result<BTreeMap<_, _>, ThemeError>>();

        roles.map(Self)
    }
}

impl Theme {
    /// The window's colors at `place` on the slider, for the roles the theme sets, each as a
    /// pair: the app's own color for the role, from `own`, and the color it is drawn in. A
    /// role set in `[window]` is that color toned through the scheme at `place`; one set for a
    /// stop is that color at the stop, blended away toward the toned color over the gap to
    /// each neighboring stop. A role the theme sets nowhere is left out, to be toned as every
    /// color is.
    #[must_use]
    pub fn dress(&self, place: f64, own: &[(Role, Color)]) -> Vec<(Color, Color)> {
        let scheme = self.scheme_at(place);
        // The stops stand evenly along the slider.
        #[allow(clippy::cast_precision_loss, reason = "a theme has a handful of stops")]
        let gap = 1.0 / self.stops.len().saturating_sub(1).max(1) as f64;
        let is_set = |role: Role| {
            self.window.get(role).is_some()
                || self
                    .stops
                    .iter()
                    .any(|stop| stop.window.get(role).is_some())
        };

        own.iter()
            .filter(|(role, _)| is_set(*role))
            .map(|(role, color)| {
                let print = self.window.get(*role).unwrap_or(*color);
                let toned = Lab::from_color(scheme.tone(print));
                let exact: Vec<(f64, Lab)> = self
                    .stops
                    .iter()
                    .filter_map(|stop| {
                        let weight = (1.0 - (place - stop.place).abs() / gap).max(0.0);
                        stop.window
                            .get(*role)
                            .filter(|_| weight > 0.0)
                            .map(|exact| (weight, Lab::from_color(exact)))
                    })
                    .collect();
                let kept = 1.0 - exact.iter().map(|(weight, _)| weight).sum::<f64>();
                let blended = exact.iter().fold(scale(toned, kept), |sum, (weight, lab)| {
                    add(sum, scale(*lab, *weight))
                });
                (*color, blended.to_color())
            })
            .collect()
    }
}

/// `lab` scaled by `share`.
fn scale(lab: Lab, share: f64) -> Lab {
    Lab {
        l: share * lab.l,
        a: share * lab.a,
        b: share * lab.b,
    }
}

/// The sum of two colors' coordinates.
fn add(one: Lab, other: Lab) -> Lab {
    Lab {
        l: one.l + other.l,
        a: one.a + other.a,
        b: one.b + other.b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: Color = Color {
        red: 0xf4,
        green: 0xf2,
        blue: 0xee,
    };
    const ACCENT: Color = Color {
        red: 0x2f,
        green: 0x6f,
        blue: 0xd8,
    };
    const OWN: [(Role, Color); 2] = [(Role::Chrome, CHROME), (Role::Accent, ACCENT)];

    #[test]
    fn a_role_set_for_every_stop_is_toned_and_one_set_for_a_stop_is_exact_there() {
        let theme = Theme::parse(
            r##"
name = "Test"
[window]
accent = "#268bd2"

[[stops]]
name = "Dark"
paper = "#002b36"
ink = "#93a1a1"
[stops.window]
chrome = "#073642"

[[stops]]
name = "Light"
paper = "#ffffff"
ink = "#000000"
"##,
            "test",
        )
        .expect("it reads");
        let at = |place: f64, color: Color| {
            theme
                .dress(place, &OWN)
                .into_iter()
                .find(|(own, _)| *own == color)
                .map(|(_, dressed)| dressed)
        };
        let blue = Color::parse("#268bd2");
        assert_eq!(at(1.0, ACCENT), blue, "print shows it as written");
        assert_ne!(at(0.0, ACCENT), blue, "and dark tones it");
        assert_eq!(
            at(0.0, CHROME),
            Color::parse("#073642"),
            "exact at its stop"
        );
        let light_chrome = theme.scheme_at(1.0).tone(CHROME);
        assert_eq!(at(1.0, CHROME), Some(light_chrome), "gone by the next stop");
        let halfway = at(0.5, CHROME).expect("dressed");
        assert!(halfway != light_chrome && Color::parse("#073642") != Some(halfway));

        assert!(
            Theme::beresta().dress(0.3, &OWN).is_empty(),
            "beresta's own sets none"
        );
        let wrong = Theme::parse(
            "name = \"Bad\"\n[window]\nsidebar = \"#000000\"\n[[stops]]\nname = \"One\"\npaper = \"#ffffff\"\nink = \"#000000\"\n",
            "bad",
        );
        assert!(matches!(wrong, Err(ThemeError::Role(_, key)) if key == "sidebar"));
    }
}
