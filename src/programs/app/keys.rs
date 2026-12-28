//! Keys as the workspace reads them, apart from any window library, so that
//! the Mac's window and the iPad's keyboard hand a note the same keys.

use std::ops::BitOr;

/// A key pressed: one the keyboard names, a character, or another the
/// workspace does not use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// A key the keyboard names, such as Enter or an arrow.
    Named(NamedKey),
    /// A key that types a character, as its unmodified character.
    Character(String),
    /// Any other key.
    Other,
}

/// The named keys the workspace answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedKey {
    /// ←.
    ArrowLeft,
    /// →.
    ArrowRight,
    /// ↑.
    ArrowUp,
    /// ↓.
    ArrowDown,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Backspace, ⌫ on a Mac.
    Backspace,
    /// Delete forward, ⌦.
    Delete,
    /// Enter or Return.
    Enter,
    /// Tab.
    Tab,
    /// Escape.
    Escape,
    /// The space bar.
    Space,
    /// F10, which opens the menus drawn in the window.
    F10,
}

impl NamedKey {
    /// The name the editor's key table uses for this key, for the keys the
    /// editor answers itself.
    #[must_use]
    pub fn editor_name(self) -> Option<&'static str> {
        let name = match self {
            Self::ArrowLeft => Some("ArrowLeft"),
            Self::ArrowRight => Some("ArrowRight"),
            Self::ArrowUp => Some("ArrowUp"),
            Self::ArrowDown => Some("ArrowDown"),
            Self::Home => Some("Home"),
            Self::End => Some("End"),
            Self::Backspace => Some("Backspace"),
            Self::Delete => Some("Delete"),
            Self::Enter => Some("Enter"),
            Self::Tab => Some("Tab"),
            Self::Escape => Some("Escape"),
            Self::PageUp | Self::PageDown | Self::Space | Self::F10 => None,
        };

        name
    }
}

/// The modifier keys held.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each modifier is held or not apart from the others"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// ⇧.
    pub shift: bool,
    /// ⌃, Control.
    pub control: bool,
    /// ⌥, Option or Alt.
    pub alt: bool,
    /// ⌘ on Apple's keyboards, the Windows or Super key on others.
    pub command: bool,
}

impl Modifiers {
    /// None held.
    pub const NONE: Self = Self {
        shift: false,
        control: false,
        alt: false,
        command: false,
    };
    /// ⇧ alone.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    /// ⌃ alone.
    pub const CONTROL: Self = Self {
        control: true,
        ..Self::NONE
    };
    /// ⌥ alone.
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    /// ⌘ alone.
    pub const COMMAND: Self = Self {
        command: true,
        ..Self::NONE
    };
}

impl BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            shift: self.shift || other.shift,
            control: self.control || other.control,
            alt: self.alt || other.alt,
            command: self.command || other.command,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_held_together_are_each_held() {
        let held = Modifiers::CONTROL | Modifiers::SHIFT;

        assert!(held.control && held.shift);
        assert!(!held.alt && !held.command);
        assert_eq!(Modifiers::default(), Modifiers::NONE);
        assert_eq!(
            Modifiers::ALT | Modifiers::COMMAND,
            Modifiers {
                alt: true,
                command: true,
                ..Modifiers::NONE
            }
        );
    }

    #[test]
    fn the_editor_answers_its_own_keys_by_name() {
        assert_eq!(NamedKey::Enter.editor_name(), Some("Enter"));
        assert_eq!(NamedKey::ArrowLeft.editor_name(), Some("ArrowLeft"));
        assert_eq!(NamedKey::PageDown.editor_name(), None);
    }
}
