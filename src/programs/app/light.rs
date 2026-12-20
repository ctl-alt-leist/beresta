//! The sync light: one small dot at the end of the status bar, lit while a
//! sync works and after one that did something, then gone. Amber while a
//! sync runs past half a second, green for five seconds after it, fading;
//! amber with `waiting` while the sync folder cannot be reached, and red
//! with the count while conflicts are left. A sync that did nothing, and
//! that the writer did not ask for, lights nothing.

use std::time::{Duration, Instant};

use beresta::document::layout::units::Color;

use crate::sync::Outcome;

/// How long a sync runs before the amber shows, so a quick one goes
/// straight to green.
pub const AMBER_AFTER: Duration = Duration::from_millis(500);
/// How long the green stays.
pub const GREEN_FOR: Duration = Duration::from_secs(5);
/// How long the green takes to fade.
pub const FADE: Duration = Duration::from_millis(500);
/// How often the fade is drawn.
const FADE_STEP: Duration = Duration::from_millis(33);

/// Working, and waiting.
pub const AMBER: Color = Color {
    red: 0xc9,
    green: 0x97,
    blue: 0x3a,
};
/// Synced.
pub const GREEN: Color = Color {
    red: 0x5a,
    green: 0x9a,
    blue: 0x6e,
};
/// Conflicts.
pub const RED: Color = Color {
    red: 0xb5,
    green: 0x57,
    blue: 0x4b,
};

/// What the light says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    /// A sync is under way.
    Working,
    /// A sync did something, or was asked for, and is done.
    Done,
    /// The sync folder, or a project, could not be reached.
    Waiting,
    /// Conflicts are left to settle: how many.
    Conflicts(usize),
}

impl Lamp {
    /// Its color.
    #[must_use]
    pub fn color(self) -> Color {
        match self {
            Self::Working | Self::Waiting => AMBER,
            Self::Done => GREEN,
            Self::Conflicts(_) => RED,
        }
    }

    /// The word beside it, for what asks the writer to act.
    #[must_use]
    pub fn word(self) -> Option<String> {
        match self {
            Self::Waiting => Some("waiting".to_owned()),
            Self::Conflicts(1) => Some("1 conflict".to_owned()),
            Self::Conflicts(count) => Some(format!("{count} conflicts")),
            Self::Working | Self::Done => None,
        }
    }
}

/// The light's state over time.
#[derive(Debug, Default)]
pub struct SyncLight {
    /// When the sync under way began, and whether the writer asked for it.
    began: Option<(Instant, bool)>,
    /// What the last sync left lit, and when it ended.
    left: Option<(Lamp, Instant)>,
    /// What the last sync did, in words, for the dot's hover.
    summary: Option<String>,
}

impl SyncLight {
    /// A sync begins at `now`; `is_asked` when the writer asked for it, or
    /// it is the first on opening, which lights even when nothing changes.
    pub fn begin(&mut self, now: Instant, is_asked: bool) {
        self.began = Some((now, is_asked));
    }

    /// The sync ended at `now`, coming to `outcome`.
    pub fn end(&mut self, now: Instant, outcome: &Outcome) {
        let is_asked = self.began.is_some_and(|(_, is_asked)| is_asked);
        let had_problem = matches!(self.left, Some((Lamp::Waiting | Lamp::Conflicts(_), _)));
        let lamp = if !outcome.conflicts.is_empty() {
            Some(Lamp::Conflicts(outcome.conflicts.len()))
        } else if !outcome.failures.is_empty() {
            Some(Lamp::Waiting)
        } else if outcome.has_changed() || is_asked || had_problem {
            Some(Lamp::Done)
        } else {
            None
        };
        self.began = None;
        if outcome.synced > 0 || !outcome.failures.is_empty() {
            self.summary = Some(outcome.summary());
        }
        self.left = lamp.map(|lamp| (lamp, now)).or(self.left);
    }

    /// What is lit at `now`, and how strongly, from 1 down to 0 as the
    /// green fades.
    #[must_use]
    pub fn shown(&self, now: Instant) -> Option<(Lamp, f32)> {
        let working = self
            .began
            .filter(|(began, _)| now.saturating_duration_since(*began) >= AMBER_AFTER)
            .map(|_| (Lamp::Working, 1.0));
        let left = self.left.and_then(|(lamp, ended)| {
            let since = now.saturating_duration_since(ended);
            match lamp {
                Lamp::Done if since >= GREEN_FOR + FADE => None,
                Lamp::Done if since >= GREEN_FOR => Some((
                    lamp,
                    1.0 - since.saturating_sub(GREEN_FOR).as_secs_f32() / FADE.as_secs_f32(),
                )),
                _ => Some((lamp, 1.0)),
            }
        });

        working.or(left)
    }

    /// When the light next changes after `now`, so the window is drawn
    /// again then; none while it holds.
    #[must_use]
    pub fn next_change(&self, now: Instant) -> Option<Instant> {
        let amber = self
            .began
            .map(|(began, _)| began + AMBER_AFTER)
            .filter(|at| *at > now);
        let green = self.left.and_then(|(lamp, ended)| {
            let fade_from = ended + GREEN_FOR;
            match lamp {
                Lamp::Done if now < fade_from => Some(fade_from),
                Lamp::Done if now < fade_from + FADE => Some(now + FADE_STEP),
                _ => None,
            }
        });

        match (amber, green) {
            (Some(amber), Some(green)) => Some(amber.min(green)),
            (amber, green) => amber.or(green),
        }
    }

    /// What the last sync did, in words.
    #[must_use]
    pub fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }
}

/// `color` faded toward `ground` as `strength` goes from 1 to 0.
#[must_use]
pub fn faded(color: Color, ground: Color, strength: f32) -> Color {
    let strength = strength.clamp(0.0, 1.0);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a blend of two bytes is a byte"
    )]
    let blend = |from: u8, to: u8| {
        (f32::from(to) + strength * (f32::from(from) - f32::from(to))).round() as u8
    };

    Color {
        red: blend(color.red, ground.red),
        green: blend(color.green, ground.green),
        blue: blend(color.blue, ground.blue),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    fn synced(written: usize, sent: usize) -> Outcome {
        Outcome {
            synced: 1,
            sent,
            written: (0..written)
                .map(|n| PathBuf::from(format!("{n}.md")))
                .collect(),
            received: vec!["iPad".to_owned()],
            ..Outcome::default()
        }
    }

    #[test]
    fn a_long_sync_shows_amber_then_green_for_five_seconds_then_fades_away() {
        let start = Instant::now();
        let mut light = SyncLight::default();
        light.begin(start, false);
        assert_eq!(
            light.shown(after(start, 100)),
            None,
            "a quick one shows nothing yet"
        );
        assert_eq!(
            light.next_change(after(start, 100)),
            Some(after(start, 500))
        );
        assert_eq!(light.shown(after(start, 600)), Some((Lamp::Working, 1.0)));

        light.end(after(start, 1_000), &synced(3, 0));
        assert_eq!(light.shown(after(start, 1_000)), Some((Lamp::Done, 1.0)));
        assert_eq!(light.shown(after(start, 5_900)), Some((Lamp::Done, 1.0)));
        assert_eq!(
            light.next_change(after(start, 2_000)),
            Some(after(start, 6_000))
        );
        let (lamp, strength) = light.shown(after(start, 6_250)).expect("fading");
        assert_eq!(lamp, Lamp::Done);
        assert!((strength - 0.5).abs() < 0.01, "half faded: {strength}");
        assert_eq!(
            light.next_change(after(start, 6_250)),
            Some(after(start, 6_283))
        );
        assert_eq!(light.shown(after(start, 6_500)), None, "gone");
        assert_eq!(
            light.next_change(after(start, 6_500)),
            None,
            "and nothing to redraw"
        );
    }

    #[test]
    fn a_sync_that_did_nothing_lights_nothing_unless_it_was_asked_for() {
        let start = Instant::now();
        let mut light = SyncLight::default();
        light.begin(start, false);
        light.end(after(start, 100), &synced(0, 0));
        assert_eq!(light.shown(after(start, 100)), None);

        light.begin(after(start, 200), true);
        light.end(after(start, 300), &synced(0, 0));
        assert_eq!(light.shown(after(start, 300)), Some((Lamp::Done, 1.0)));

        // A quiet sync leaves a green that is still lit as it was.
        let mut light = SyncLight::default();
        light.begin(start, true);
        light.end(after(start, 100), &synced(1, 0));
        light.begin(after(start, 2_000), false);
        light.end(after(start, 2_100), &synced(0, 0));
        assert_eq!(light.shown(after(start, 5_000)), Some((Lamp::Done, 1.0)));
        assert_eq!(
            light.shown(after(start, 5_700)),
            None,
            "its five seconds ran from the first"
        );

        // Sending this device's edits is doing something.
        let mut light = SyncLight::default();
        light.begin(start, false);
        light.end(after(start, 100), &synced(0, 2));
        assert_eq!(light.shown(after(start, 100)), Some((Lamp::Done, 1.0)));
    }

    #[test]
    fn a_problem_stays_lit_with_its_word_until_a_sync_clears_it() {
        let start = Instant::now();
        let mut light = SyncLight::default();
        light.begin(start, false);
        let conflicted = Outcome {
            synced: 1,
            conflicts: vec![PathBuf::from("a.md"), PathBuf::from("b.md")],
            ..Outcome::default()
        };
        light.end(after(start, 100), &conflicted);
        let lit = light.shown(after(start, 60_000));
        assert_eq!(lit, Some((Lamp::Conflicts(2), 1.0)));
        assert_eq!(Lamp::Conflicts(2).word().as_deref(), Some("2 conflicts"));
        assert_eq!(Lamp::Conflicts(1).word().as_deref(), Some("1 conflict"));
        assert_eq!(light.next_change(after(start, 60_000)), None);

        let unreachable = Outcome {
            failures: vec![(PathBuf::from("Book"), "no folder".to_owned())],
            ..Outcome::default()
        };
        light.end(after(start, 61_000), &unreachable);
        assert_eq!(
            light.shown(after(start, 99_000)),
            Some((Lamp::Waiting, 1.0))
        );
        assert_eq!(Lamp::Waiting.word().as_deref(), Some("waiting"));
        assert_eq!(Lamp::Waiting.color(), AMBER);
        assert_eq!(light.summary(), Some("waiting: Book, no folder"));

        // A quiet sync that clears it says so in green.
        light.begin(after(start, 100_000), false);
        light.end(after(start, 100_100), &synced(0, 0));
        assert_eq!(light.shown(after(start, 100_100)), Some((Lamp::Done, 1.0)));
        assert_eq!(light.summary(), Some("synced, up to date"));
    }

    #[test]
    fn the_green_fades_toward_the_paper() {
        let paper = Color {
            red: 255,
            green: 255,
            blue: 255,
        };
        assert_eq!(faded(GREEN, paper, 1.0), GREEN);
        assert_eq!(faded(GREEN, paper, 0.0), paper);
        assert_eq!(
            faded(GREEN, paper, 0.5),
            Color {
                red: 0xad,
                green: 0xcd,
                blue: 0xb7
            }
        );
    }
}
