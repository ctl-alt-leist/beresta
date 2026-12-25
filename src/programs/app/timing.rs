//! How the app's interface keeps time, in one place: clicks, and the sync light. What every
//! surface shares, syncing and saving, is kept in the engine's `beresta::timing`.

use std::time::Duration;

/// How long apart, and how far, two presses may be to count as one double or triple click.
pub const CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// How long a sync runs before the amber shows, so a quick one goes straight to green.
pub const AMBER_AFTER: Duration = Duration::from_millis(500);

/// How much later than a change is due a shell that cannot be told the moment draws again, so
/// the change has surely come.
pub const DRAW_MARGIN: Duration = Duration::from_millis(50);

/// How long the green stays.
pub const GREEN_FOR: Duration = Duration::from_secs(5);

/// How long the green takes to fade.
pub const FADE: Duration = Duration::from_millis(500);

/// How often the fade is drawn.
pub const FADE_STEP: Duration = Duration::from_millis(33);
