//! The devices of a vault: every device that has written to the vault's
//! projects, as their histories know them, each with its last edit. Shown
//! from File ▸ Sync ▸ Devices as a card over the window, closed by
//! Escape or a press beside it.

use beresta::files::{HISTORY_DIRECTORY, PROJECT_DIRECTORY};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::PAPER;
use beresta::history::projects::projects;
use beresta::history::{Activity, Change, History};

use crate::note::CARET;
use crate::ui::{self, BORDER, FAINT, LabelLook, MUTED, Ui};

/// The card's width, at most.
const WIDTH: f32 = 540.0;
/// The card's heading, above the first device.
const HEAD: f32 = 74.0;
/// One device's block.
const BLOCK: f32 = 86.0;
/// Below the last device.
const FOOT: f32 = 38.0;
/// The inset of everything in the card.
const INSET: f32 = 24.0;
/// How many of an edit's files are named before the rest are counted.
const NAMED: usize = 3;

/// A device's last edit in the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastEdit {
    /// When, in seconds since 1970, UTC.
    pub time: u64,
    /// The project it was in, as the vault names it.
    pub project: String,
    /// The paths it touched, and how.
    pub changes: Vec<(String, Change)>,
}

/// One device, across the vault's projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Whether it is this device.
    pub is_this: bool,
    /// How many revisions it made, in all the projects.
    pub revisions: usize,
    /// How many of the projects it made any in.
    pub projects: usize,
    /// Its last edit, in whichever project.
    pub last: Option<LastEdit>,
}

/// The card, open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Devices {
    /// The devices, this one first, then the one that edited last.
    pub seen: Vec<Seen>,
    /// How many of the vault's projects keep a history.
    pub projects: usize,
    /// When the card was opened, for telling how long ago.
    pub now: u64,
}

impl Devices {
    /// The devices of the vault at `vault`, from each of its projects that
    /// keeps a history; a project whose history cannot be read is passed
    /// over.
    #[must_use]
    pub fn gather(vault: &Path) -> Self {
        let histories: Vec<(String, Vec<Activity>)> = projects(vault)
            .into_iter()
            .filter(|root| {
                root.join(PROJECT_DIRECTORY)
                    .join(HISTORY_DIRECTORY)
                    .is_dir()
            })
            .filter_map(|root| {
                let name = root
                    .strip_prefix(vault)
                    .ok()
                    .filter(|within| within.components().next().is_some())
                    .unwrap_or(&root)
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                let devices = History::open(&root).and_then(|history| history.devices());
                devices.ok().map(|devices| (name, devices))
            })
            .collect();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());

        Self::of(&histories, now)
    }

    /// The devices of the projects `histories`, each its name and what its
    /// history says of its devices, seen at `now`.
    #[must_use]
    pub fn of(histories: &[(String, Vec<Activity>)], now: u64) -> Self {
        let mut seen: Vec<Seen> = Vec::new();
        for (project, activities) in histories {
            for activity in activities {
                let edit = activity.last.as_ref().map(|edit| LastEdit {
                    time: edit.time,
                    project: project.clone(),
                    changes: edit.changes.clone(),
                });
                let found = seen.iter().position(|one| one.id == activity.device);
                let n = found.unwrap_or_else(|| {
                    seen.push(Seen {
                        id: activity.device.clone(),
                        name: activity.name.clone(),
                        is_this: activity.is_this,
                        revisions: 0,
                        projects: 0,
                        last: None,
                    });
                    seen.len() - 1
                });
                let one = &mut seen[n];
                one.revisions += activity.revisions;
                one.projects += usize::from(activity.revisions > 0);
                let is_later = match (&edit, &one.last) {
                    (Some(edit), Some(last)) => edit.time > last.time,
                    (Some(_), None) => true,
                    _ => false,
                };
                if is_later {
                    one.last = edit;
                }
            }
        }
        seen.sort_by_key(|one| {
            (
                !one.is_this,
                std::cmp::Reverse(one.last.as_ref().map(|last| last.time)),
            )
        });

        Self {
            seen,
            projects: histories.len(),
            now,
        }
    }

    /// The card's top-left corner and size, in a window `size` big.
    #[must_use]
    pub fn frame(&self, size: (f32, f32)) -> (f32, f32, f32, f32) {
        let width = WIDTH.min(0.9 * size.0);
        let top = 0.12 * size.1;
        #[allow(clippy::cast_precision_loss, reason = "devices are few")]
        let wanted = HEAD + self.seen.len().max(1) as f32 * BLOCK + FOOT;
        let height = wanted.min(size.1 - 2.0 * top).max(HEAD + BLOCK + FOOT);

        (0.5 * (size.0 - width), top, width, height)
    }

    /// Whether `point` is on the card, in a window `size` big.
    #[must_use]
    pub fn contains(&self, point: (f32, f32), size: (f32, f32)) -> bool {
        let (left, top, width, height) = self.frame(size);

        point.0 >= left && point.0 <= left + width && point.1 >= top && point.1 <= top + height
    }

    /// What is drawn, in a window `size` big.
    pub fn items(&self, ui: &mut Ui, size: (f32, f32)) -> Vec<Item> {
        let (left, top, width, height) = self.frame(size);
        let inner = width - 2.0 * INSET;
        let mut items = vec![
            ui::fill((left - 1.0, top - 1.0), (width + 2.0, height + 2.0), BORDER),
            ui::fill((left, top), (width, height), PAPER),
        ];
        let title = LabelLook {
            size: 17.0,
            ..LabelLook::PLAIN.at_weight(600)
        };
        let small = LabelLook {
            size: 11.5,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        items.extend(ui.label("Devices", title, (left + INSET, top + 34.0), inner));
        let noun = if self.projects == 1 {
            "project"
        } else {
            "projects"
        };
        let about = format!(
            "Every device that has written to this vault's {} {noun}",
            self.projects
        );
        items.extend(ui.label(&about, small, (left + INSET, top + 54.0), inner));
        items.push(ui::fill(
            (left + INSET, top + HEAD - 1.0),
            (inner, 1.0),
            FAINT,
        ));

        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a card holds a handful of blocks"
        )]
        let fitting = ((height - HEAD - FOOT) / BLOCK).max(1.0) as usize;
        if self.seen.is_empty() {
            let hint = "No history here yet. Choose File ▸ Sync ▸ While Open to begin.";
            items.extend(ui.label(
                hint,
                LabelLook::PLAIN.in_color(MUTED),
                (left + INSET, top + HEAD + 0.5 * BLOCK),
                inner,
            ));
        }
        for (n, one) in self.seen.iter().take(fitting).enumerate() {
            #[allow(clippy::cast_precision_loss, reason = "devices are few")]
            let block = top + HEAD + n as f32 * BLOCK;
            items.extend(self.block(ui, one, (left + INSET, block), inner));
            if n + 1 < self.seen.len().min(fitting) {
                items.push(ui::fill(
                    (left + INSET + 14.0, block + BLOCK - 1.0),
                    (inner - 14.0, 1.0),
                    FAINT,
                ));
            }
        }
        let hidden = self.seen.len().saturating_sub(fitting);
        let foot = if hidden > 0 {
            format!("and {hidden} more · Escape to close")
        } else {
            "Escape to close".to_owned()
        };
        let foot_width = ui.width(&foot, small);
        items.extend(ui.label(
            &foot,
            small,
            (left + width - INSET - foot_width, top + height - 15.0),
            inner,
        ));

        items
    }

    /// One device's block, its top-left corner at `origin`.
    fn block(&self, ui: &mut Ui, one: &Seen, origin: (f32, f32), inner: f32) -> Vec<Item> {
        let (left, top) = origin;
        let text = left + 14.0;
        let width = inner - 14.0;
        let name_look = LabelLook {
            size: 14.0,
            ..LabelLook::PLAIN.at_weight(600)
        };
        let small = LabelLook {
            size: 11.5,
            ..LabelLook::PLAIN.in_color(MUTED)
        };
        let accent = if one.is_this { CARET } else { BORDER };
        let mut items = vec![ui::fill((left, top + 16.0), (3.0, BLOCK - 32.0), accent)];

        let ago = one.last.as_ref().map_or_else(
            || "no edits yet".to_owned(),
            |last| when(self.now, last.time),
        );
        let ago_width = ui.width(&ago, small);
        items.extend(ui.label(
            &ago,
            small,
            (left + inner - ago_width, top + 28.0),
            ago_width,
        ));
        let room = width - ago_width - 16.0;
        let name_width = ui.width(&one.name, name_look).min(room);
        items.extend(ui.label(&one.name, name_look, (text, top + 28.0), room));
        if one.is_this {
            let tag = LabelLook {
                size: 12.0,
                ..LabelLook::PLAIN.in_color(MUTED)
            };
            items.extend(ui.label(
                this_device(),
                tag,
                (text + name_width + 10.0, top + 28.0),
                (room - name_width - 10.0).max(0.0),
            ));
        }
        let revisions = if one.revisions == 1 {
            "1 revision".to_owned()
        } else {
            format!("{} revisions", one.revisions)
        };
        let projects = if one.projects == 1 {
            String::new()
        } else {
            format!(" in {} projects", one.projects)
        };
        items.extend(ui.label(
            &format!("{}  ·  {revisions}{projects}", one.id),
            small,
            (text, top + 46.0),
            width,
        ));
        let edit = one.last.as_ref().map_or_else(String::new, |last| {
            format!("{}: {}", last.project, touched(&last.changes))
        });
        items.extend(ui.label(&edit, LabelLook::PLAIN, (text, top + 66.0), width));

        items
    }
}

/// What this device is called beside its name.
fn this_device() -> &'static str {
    if cfg!(target_os = "ios") {
        "this iPad"
    } else if cfg!(target_os = "macos") {
        "this Mac"
    } else {
        "this device"
    }
}

/// The files an edit touched, the first few by name and the rest counted;
/// the project's own settings, when that is all it touched.
#[must_use]
pub fn touched(changes: &[(String, Change)]) -> String {
    let files: Vec<String> = changes
        .iter()
        .filter(|(path, _)| !path.starts_with(PROJECT_DIRECTORY))
        .map(|(path, change)| {
            let name = path.rsplit('/').next().unwrap_or(path);
            match change {
                Change::Added => format!("{name} (new)"),
                Change::Removed => format!("{name} (removed)"),
                Change::Changed => name.to_owned(),
            }
        })
        .collect();
    let named = files
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let rest = files.len().saturating_sub(NAMED);

    if files.is_empty() {
        "the project's settings".to_owned()
    } else if rest > 0 {
        format!("{named}, and {rest} more")
    } else {
        named
    }
}

/// How long before `now` the time `then` was, as a person says it.
#[must_use]
pub fn when(now: u64, then: u64) -> String {
    let past = now.saturating_sub(then);
    let count = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };

    match past {
        0..60 => "just now".to_owned(),
        60..3_600 => count(past / 60, "minute"),
        3_600..86_400 => count(past / 3_600, "hour"),
        86_400..172_800 => "yesterday".to_owned(),
        172_800..604_800 => count(past / 86_400, "day"),
        _ => date(then),
    }
}

/// The day of `time`, in UTC: `Dec 12, 2026`.
fn date(time: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Days since 1970 into a civil date, after Howard Hinnant's algorithm.
    let days = time / 86_400 + 719_468;
    let era = days / 146_097;
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a month is between 1 and 12"
    )]
    let name = MONTHS[(month - 1) as usize];

    format!("{name} {day}, {year}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use beresta::history::Edit;

    fn activity(device: &str, is_this: bool, revisions: usize, time: Option<u64>) -> Activity {
        Activity {
            device: format!("{device}-id"),
            name: device.to_owned(),
            is_this,
            revisions,
            last: time.map(|time| Edit {
                time,
                changes: vec![("1. One.md".to_owned(), Change::Changed)],
            }),
        }
    }

    #[test]
    fn the_devices_of_every_project_are_told_once_this_one_first() {
        let histories = vec![
            (
                "Book".to_owned(),
                vec![
                    activity("desk", true, 3, Some(100)),
                    activity("pad", false, 2, Some(300)),
                ],
            ),
            (
                "Paper".to_owned(),
                vec![
                    activity("desk", true, 1, Some(50)),
                    activity("pad", false, 4, Some(500)),
                    activity("laptop", false, 1, Some(200)),
                    activity("new", false, 0, None),
                ],
            ),
        ];
        let devices = Devices::of(&histories, 1_000);
        let names: Vec<&str> = devices.seen.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["desk", "pad", "laptop", "new"]);
        assert_eq!(devices.projects, 2);
        let pad = &devices.seen[1];
        assert_eq!((pad.revisions, pad.projects), (6, 2));
        let last = pad.last.as_ref().expect("an edit");
        assert_eq!((last.time, last.project.as_str()), (500, "Paper"));
        assert_eq!(
            devices.seen[0]
                .last
                .as_ref()
                .map(|last| last.project.as_str()),
            Some("Book"),
            "the later of the desk's two edits"
        );
        assert_eq!(devices.seen[3].projects, 0);
        assert_eq!(devices.seen[3].last, None);
    }

    #[test]
    fn an_edit_is_told_by_its_files_and_its_time_as_a_person_says_it() {
        let changes = |paths: &[&str]| -> Vec<(String, Change)> {
            paths
                .iter()
                .map(|path| ((*path).to_owned(), Change::Changed))
                .collect()
        };
        assert_eq!(touched(&changes(&["I. Part/1. One.md"])), "1. One.md");
        assert_eq!(
            touched(&[
                ("a.md".to_owned(), Change::Added),
                ("b.md".to_owned(), Change::Removed),
                ("c.md".to_owned(), Change::Changed),
                ("d.md".to_owned(), Change::Changed),
                (".beresta/project.toml".to_owned(), Change::Changed),
            ]),
            "a.md (new), b.md (removed), c.md, and 1 more"
        );
        assert_eq!(
            touched(&changes(&[".beresta/project.toml"])),
            "the project's settings"
        );

        let now = 1_800_000_000;
        assert_eq!(when(now, now - 5), "just now");
        assert_eq!(when(now, now - 60), "1 minute ago");
        assert_eq!(when(now, now - 3_599), "59 minutes ago");
        assert_eq!(when(now, now - 7_200), "2 hours ago");
        assert_eq!(when(now, now - 90_000), "yesterday");
        assert_eq!(when(now, now - 3 * 86_400), "3 days ago");
        assert_eq!(when(now, 1_797_033_600), "Dec 12, 2026");
        assert_eq!(when(now, 951_782_400), "Feb 29, 2000");
        assert_eq!(when(now, 0), "Jan 1, 1970");
    }
}
