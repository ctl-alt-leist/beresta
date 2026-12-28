//! The GPU for the desktop: Vello drawing into a window's surface, or into a
//! texture read back to memory, which is how the drawing is tested.

use std::sync::Arc;

use beresta::document::layout::units::Color;
use beresta_app::frame::{FrameError, Offscreen, Onscreen};
use vello::Scene;
use vello::util::RenderContext;
use winit::window::Window;

/// A renderer drawing into `window`.
///
/// # Errors
///
/// When no device can draw into the window.
pub fn onscreen(window: Arc<Window>) -> Result<Onscreen, FrameError> {
    let context = RenderContext::new();
    let size = window.inner_size();
    let surface = context
        .instance
        .create_surface(window)
        .map_err(|error| FrameError::Device(error.to_string()))?;

    Onscreen::new(context, surface, size.width, size.height)
}

/// Renders `scene` over `background` into an image of `width` by `height`
/// pixels, as rows of RGBA bytes, without a window.
///
/// # Errors
///
/// When there is no GPU device, or Vello cannot render.
pub fn render_to_pixels(
    scene: &Scene,
    background: Color,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, FrameError> {
    Offscreen::new()?.render(scene, background, width, height)
}
