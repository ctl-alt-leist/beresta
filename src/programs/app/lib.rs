//! The beresta app's workspace, apart from any window: the vault and its
//! file tree, the note being edited, the reader, the pages, and the
//! panels, each saying what it draws as items. A shell gives it a window,
//! keys, and a clipboard: the macOS app in `main.rs`, and the iPad's in Swift.

pub mod completing;
pub mod context_menu;
pub mod devices;
pub mod export;
pub mod files;
pub mod find;
pub mod frame;
pub mod input;
pub mod keys;
pub mod light;
pub mod menus;
pub mod note;
pub mod outline;
pub mod pdf;
pub mod quick_open;
pub mod reading;
pub mod search;
pub mod sidebar;
pub mod spelling;
pub mod state;
pub mod sync;
pub mod ui;
pub mod vault;
pub mod view;
pub mod workspace;
