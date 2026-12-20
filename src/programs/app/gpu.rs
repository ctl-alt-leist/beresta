//! The GPU: a device, Vello's renderer, and either a window's surface or a
//! texture read back to memory, which is how the drawing is tested.

use std::num::NonZeroUsize;
use std::sync::Arc;

use beresta::document::layout::units::Color;
use beresta::document::render::screen::paint;
use beresta_app::frame::Offscreen;
use thiserror::Error;
use vello::util::{RenderContext, RenderSurface};
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};
use winit::window::Window;

/// Why the GPU could not draw.
#[derive(Debug, Error)]
pub enum GpuError {
    /// No adapter or device could be had.
    #[error("no GPU device: {0}")]
    Device(String),
    /// Vello could not render.
    #[error("rendering failed: {0}")]
    Render(String),
}

/// What draws scenes into a window.
pub struct Gpu {
    context: RenderContext,
    surface: RenderSurface<'static>,
    renderer: Renderer,
}

fn renderer(device: &wgpu::Device) -> Result<Renderer, GpuError> {
    Renderer::new(
        device,
        RendererOptions {
            use_cpu: false,
            antialiasing_support: AaSupport::area_only(),
            num_init_threads: NonZeroUsize::new(1),
            pipeline_cache: None,
        },
    )
    .map_err(|error| GpuError::Device(error.to_string()))
}

impl Gpu {
    /// The GPU drawing into `window`.
    ///
    /// # Errors
    ///
    /// When no device can draw into the window.
    pub fn new(window: Arc<Window>) -> Result<Self, GpuError> {
        let mut context = RenderContext::new();
        let size = window.inner_size();
        let mut surface = pollster::block_on(context.create_surface(
            window,
            size.width.max(1),
            size.height.max(1),
            wgpu::PresentMode::AutoVsync,
        ))
        .map_err(|error| GpuError::Device(error.to_string()))?;
        // A typed letter should be shown at the next refresh, not one or two
        // after it, so no more than one frame waits to be shown.
        surface.config.desired_maximum_frame_latency = 1;
        context.configure_surface(&surface);
        let renderer = renderer(&context.devices[surface.dev_id].device)?;

        Ok(Self {
            context,
            surface,
            renderer,
        })
    }

    /// Matches the surface to the window's new size in pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.context
                .resize_surface(&mut self.surface, width, height);
        }
    }

    /// Draws `scene` over `background` and shows it.
    ///
    /// # Errors
    ///
    /// When Vello cannot render the scene.
    pub fn draw(&mut self, scene: &Scene, background: Color) -> Result<(), GpuError> {
        let device = &self.context.devices[self.surface.dev_id];
        let params = RenderParams {
            base_color: paint(background),
            width: self.surface.config.width,
            height: self.surface.config.height,
            antialiasing_method: AaConfig::Area,
        };
        self.renderer
            .render_to_texture(
                &device.device,
                &device.queue,
                scene,
                &self.surface.target_view,
                &params,
            )
            .map_err(|error| GpuError::Render(error.to_string()))?;
        let frame = match self.surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
            _ => None,
        };
        if let Some(frame) = frame {
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            self.surface.blitter.copy(
                &device.device,
                &mut encoder,
                &self.surface.target_view,
                &view,
            );
            device.queue.submit([encoder.finish()]);
            device.queue.present(frame);
        } else {
            // The surface no longer matches the window (it was resized or
            // lost); configuring it again lets the next frame draw.
            self.context.configure_surface(&self.surface);
        }

        Ok(())
    }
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
) -> Result<Vec<u8>, GpuError> {
    let mut offscreen = Offscreen::new().map_err(|error| GpuError::Device(error.to_string()))?;

    offscreen
        .render(scene, background, width, height)
        .map_err(|error| GpuError::Render(error.to_string()))
}
