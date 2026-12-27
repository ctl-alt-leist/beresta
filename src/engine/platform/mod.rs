//! What differs between the systems beresta runs on, in one place: the home
//! folder, where the configuration and the state are kept, the folder
//! projects sync through unless the writer names one, a file a provider keeps
//! only in the cloud, showing a file in the system's file manager, moving one
//! to its Trash, opening an address, and syncing in the background. Everything else is the same code
//! on every system.
//!
//! Each rule is a method of [`System`] that reads the environment through a
//! function it is given, so a test on one system checks every system's rules;
//! the free functions apply them to this system and its environment.

pub mod background;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A system beresta runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// macOS.
    Mac,
    /// iPadOS, whose home is the app's own folder, laid out as a Mac home is.
    IPad,
    /// Linux, and any other Unix, by the XDG conventions.
    Linux,
    /// Windows.
    Windows,
}

impl System {
    /// The system this build runs on.
    pub const THIS: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else if cfg!(target_os = "ios") {
        Self::IPad
    } else if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };

    /// The home folder, as `variable` reads the environment.
    pub fn home_in(self, variable: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
        let home = match self {
            Self::Windows => variable("USERPROFILE").or_else(|| variable("HOME")),
            Self::Mac | Self::IPad | Self::Linux => variable("HOME"),
        };

        home
    }

    /// The system's place for the writer's configuration: `~/.config/beresta`,
    /// or within `$XDG_CONFIG_HOME`, on a Mac and Linux; `%APPDATA%\beresta`
    /// on Windows; and on the iPad `.config` in the app's `Documents`, which
    /// the Files app shows as On My iPad › Beresta, hidden as on the Mac so
    /// the folder shows the writer's projects and nothing of beresta's.
    pub fn configuration_in(self, variable: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
        let home = self.home_in(variable);
        let folder = match self {
            Self::IPad => home.map(|home| home.join("Documents").join(".config")),
            Self::Windows => variable("APPDATA").map(|data| data.join("beresta")),
            Self::Mac | Self::Linux => variable("XDG_CONFIG_HOME")
                .or_else(|| home.map(|home| home.join(".config")))
                .map(|config| config.join("beresta")),
        };

        folder
    }

    /// The system's place for an app's own record of the device, which the
    /// writer does not edit: `~/Library/Application Support/beresta` on a Mac
    /// and an iPad, `$XDG_STATE_HOME/beresta` or `~/.local/state/beresta` on
    /// Linux, and `%LOCALAPPDATA%\beresta` on Windows.
    pub fn state_in(self, variable: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
        let home = self.home_in(variable);
        let folder = match self {
            Self::Mac | Self::IPad => home.map(|home| {
                home.join("Library")
                    .join("Application Support")
                    .join("beresta")
            }),
            Self::Windows => variable("LOCALAPPDATA").map(|data| data.join("beresta")),
            Self::Linux => variable("XDG_STATE_HOME")
                .or_else(|| home.map(|home| home.join(".local").join("state")))
                .map(|state| state.join("beresta")),
        };

        folder
    }

    /// The drive the system's own provider mirrors, where projects sync
    /// unless the writer names a folder: iCloud Drive on a Mac and `OneDrive`
    /// on Windows, when it is set up; on Linux there is none to assume, and
    /// the iPad's shell names its folder itself.
    pub fn cloud_drive_in(self, variable: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
        let drive = match self {
            Self::Mac => self.home_in(variable).map(|home| {
                home.join("Library")
                    .join("Mobile Documents")
                    .join("com~apple~CloudDocs")
            }),
            Self::Windows => variable("OneDrive"),
            Self::IPad | Self::Linux => None,
        };

        drive
    }

    /// The words of the item that shows a file in the file manager, and of
    /// the menu's item that shows the open note there.
    #[must_use]
    pub const fn show_in(self) -> (&'static str, &'static str) {
        match self {
            Self::Mac => ("Show in Finder", "Show Note in Finder"),
            Self::Windows => ("Show in File Explorer", "Show Note in File Explorer"),
            Self::IPad | Self::Linux => ("Show in Files", "Show Note in Files"),
        }
    }

    /// The command that shows `path` in the file manager: selected where the
    /// system can select it, and otherwise its folder opened.
    #[must_use]
    pub fn reveal_command(self, path: &Path) -> Command {
        let mut command = match self {
            Self::Mac | Self::IPad => Command::new("open"),
            Self::Windows => Command::new("explorer"),
            Self::Linux => Command::new("xdg-open"),
        };
        match self {
            Self::Mac | Self::IPad => command.arg("-R").arg(path),
            Self::Windows => command.arg(join(OsStr::new("/select,"), path.as_os_str())),
            Self::Linux => command.arg(path.parent().unwrap_or(path)),
        };

        command
    }

    /// The command that opens `address` in the system's handler for it: a
    /// web page in the browser, a mail address in the mail program.
    #[must_use]
    pub fn open_command(self, address: &str) -> Command {
        let mut command = match self {
            Self::Mac | Self::IPad => Command::new("open"),
            Self::Windows => Command::new("explorer"),
            Self::Linux => Command::new("xdg-open"),
        };
        command.arg(address);

        command
    }
}

/// `first` and `second` as one argument.
fn join(first: &OsStr, second: &OsStr) -> std::ffi::OsString {
    let mut joined = first.to_os_string();
    joined.push(second);

    joined
}

/// A variable of this process's environment, as a path; unset when empty,
/// as the XDG conventions read an empty one.
fn environment(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The home folder.
#[must_use]
pub fn home() -> Option<PathBuf> {
    System::THIS.home_in(&environment)
}

/// The system's place for the writer's configuration.
#[must_use]
pub fn configuration_folder() -> Option<PathBuf> {
    System::THIS.configuration_in(&environment)
}

/// The system's place for beresta's own record of this device.
#[must_use]
pub fn state_folder() -> Option<PathBuf> {
    System::THIS.state_in(&environment)
}

/// The `Beresta` folder of the system's own cloud drive, when this device has
/// one set up, capitalized as the drives' own folders are.
#[must_use]
pub fn cloud_folder() -> Option<PathBuf> {
    System::THIS
        .cloud_drive_in(&environment)
        .filter(|drive| drive.is_dir())
        .map(|drive| drive.join("Beresta"))
}

/// The error Apple's systems give a process reading a file that iCloud Drive
/// keeps only in the cloud, when the process may not bring it down itself, as
/// the background sync may not: `EDEADLK`.
pub(crate) const OFFLOADED: i32 = 11;

/// Whether `error`, from reading a file, says the provider keeps the file
/// only in the cloud.
#[must_use]
pub fn is_offloaded(error: &std::io::Error) -> bool {
    matches!(System::THIS, System::Mac | System::IPad) && error.raw_os_error() == Some(OFFLOADED)
}

/// Asks the provider to bring down `path`, which it keeps only in the cloud.
/// On a Mac that is `brctl`; an iPad's app brings files down itself, and
/// elsewhere a read brings the file down, so nothing is asked.
pub fn bring_down(path: &Path) {
    if System::THIS == System::Mac {
        // Whether it starts or not, the file is read again at the next sync.
        let _ = Command::new("/usr/bin/brctl")
            .arg("download")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Shows `path` in the file manager; nothing more is done when it cannot be
/// shown.
pub fn reveal(path: &Path) {
    drop(System::THIS.reveal_command(path).spawn());
}

/// Moves `path` to the system's Trash, from which the writer can put it back.
///
/// # Errors
///
/// When the Trash refuses it.
#[cfg(not(target_os = "ios"))]
pub fn trash(path: &Path) -> std::io::Result<()> {
    trash::delete(path).map_err(std::io::Error::other)
}

/// iPadOS keeps no Trash an app can reach; until its shell offers one, a
/// file is never removed in its place.
///
/// # Errors
///
/// Always, since there is no Trash.
#[cfg(target_os = "ios")]
pub fn trash(_path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("this device has no Trash"))
}

/// Opens `address` in the system's handler for it, which reports its own
/// failures.
pub fn open(address: &str) {
    drop(System::THIS.open_command(address).spawn());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An environment of the variables given, and no others.
    fn given(variables: &[(&str, &str)]) -> impl Fn(&str) -> Option<PathBuf> {
        let variables: Vec<(String, PathBuf)> = variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), PathBuf::from(value)))
            .collect();

        move |name| {
            variables
                .iter()
                .find(|(known, _)| known == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn each_system_keeps_the_configuration_where_its_conventions_say() {
        let unix = given(&[("HOME", "/home/writer")]);
        let xdg = given(&[("HOME", "/home/writer"), ("XDG_CONFIG_HOME", "/config")]);
        let windows = given(&[
            ("USERPROFILE", r"C:\Users\writer"),
            ("APPDATA", r"C:\Users\writer\AppData\Roaming"),
        ]);

        assert_eq!(
            System::Mac.configuration_in(&unix),
            Some(PathBuf::from("/home/writer/.config/beresta"))
        );
        assert_eq!(
            System::Linux.configuration_in(&xdg),
            Some(PathBuf::from("/config/beresta"))
        );
        assert_eq!(
            System::IPad.configuration_in(&unix),
            Some(PathBuf::from("/home/writer/Documents/.config"))
        );
        assert_eq!(
            System::Windows.configuration_in(&windows),
            Some(PathBuf::from(r"C:\Users\writer\AppData\Roaming").join("beresta"))
        );
    }

    #[test]
    fn each_system_keeps_its_state_where_its_conventions_say() {
        let unix = given(&[("HOME", "/home/writer")]);
        let windows = given(&[("LOCALAPPDATA", r"C:\Users\writer\AppData\Local")]);

        assert_eq!(
            System::Mac.state_in(&unix),
            Some(PathBuf::from(
                "/home/writer/Library/Application Support/beresta"
            ))
        );
        assert_eq!(
            System::Linux.state_in(&unix),
            Some(PathBuf::from("/home/writer/.local/state/beresta"))
        );
        assert_eq!(
            System::Windows.state_in(&windows),
            Some(PathBuf::from(r"C:\Users\writer\AppData\Local").join("beresta"))
        );
    }

    #[test]
    fn windows_finds_the_home_in_the_user_profile() {
        let windows = given(&[("USERPROFILE", r"C:\Users\writer")]);

        assert_eq!(
            System::Windows.home_in(&windows),
            Some(PathBuf::from(r"C:\Users\writer"))
        );
        assert_eq!(System::Linux.home_in(&windows), None);
    }

    #[test]
    fn the_cloud_drive_is_icloud_on_a_mac_onedrive_on_windows_and_none_on_linux() {
        let both = given(&[
            ("HOME", "/Users/writer"),
            ("OneDrive", r"C:\Users\writer\OneDrive"),
        ]);

        assert_eq!(
            System::Mac.cloud_drive_in(&both),
            Some(PathBuf::from(
                "/Users/writer/Library/Mobile Documents/com~apple~CloudDocs"
            ))
        );
        assert_eq!(
            System::Windows.cloud_drive_in(&both),
            Some(PathBuf::from(r"C:\Users\writer\OneDrive"))
        );
        assert_eq!(System::Linux.cloud_drive_in(&both), None);
    }

    #[test]
    fn a_file_is_shown_selected_where_the_system_can_select_it() {
        let path = Path::new("/notes/Fibers.md");
        let arguments = |command: &Command| -> Vec<String> {
            command
                .get_args()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect()
        };

        assert_eq!(
            arguments(&System::Mac.reveal_command(path)),
            ["-R", "/notes/Fibers.md"]
        );
        assert_eq!(
            arguments(&System::Windows.reveal_command(path)),
            ["/select,/notes/Fibers.md"]
        );
        assert_eq!(arguments(&System::Linux.reveal_command(path)), ["/notes"]);
    }
}
