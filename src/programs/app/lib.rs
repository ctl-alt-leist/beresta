//! The beresta app's workspace, apart from any window: the vault and its
//! file tree, the note being edited, the reader, the pages, and the
//! panels, each saying what it draws as items. A shell gives it a window,
//! keys, and a clipboard: the macOS app in `main.rs`, and the iPad's in Swift.

/// The app's name as a person reads it: the window, the menu bar, the About
/// box. The command, crates, and paths stay lowercase.
pub const TITLE: &str = "Beresta";

pub mod appearance;
pub mod backdrop;
pub(crate) mod completing;
pub(crate) mod context_menu;
pub(crate) mod devices;
pub mod drawn_menus;
pub mod export;
pub mod files;
pub(crate) mod find;
pub mod frame;
pub mod input;
pub mod keys;
pub(crate) mod library;
pub mod light;
pub(crate) mod list;
pub mod menus;
pub mod note;
pub(crate) mod outline;
pub(crate) mod pdf;
pub mod preferences;
pub(crate) mod problems;
pub(crate) mod quick_open;
pub(crate) mod reading;
pub(crate) mod search;
pub mod settings;
pub mod sidebar;
pub mod spelling;
pub mod state;
pub mod sync;
pub mod timing;
pub mod ui;
pub(crate) mod vault;
pub mod view;
pub mod welcome;
pub mod work;
pub mod workspace;
