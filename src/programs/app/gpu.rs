//! The GPU: a device, Vello's renderer, and either a window's surface or a
//! texture read back to memory, which is how the drawing is tested.

use std::num::NonZeroUsize;
use std::sync::Arc;

use pinax::document::layout::units::Color;
use pinax::document::render::screen::paint;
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
    let mut context = RenderContext::new();
    let id = pollster::block_on(context.device(None))
        .ok_or_else(|| GpuError::Device("no adapter".to_owned()))?;
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut renderer = renderer(device)?;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let params = RenderParams {
        base_color: paint(background),
        width,
        height,
        antialiasing_method: AaConfig::Area,
    };
    renderer
        .render_to_texture(device, queue, scene, &view, &params)
        .map_err(|error| GpuError::Render(error.to_string()))?;

    // A copy's rows are padded to the alignment wgpu requires.
    let row = 4 * width;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        // The receiver waits below, so a failed send cannot happen.
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|error| GpuError::Render(error.to_string()))?;
    receiver
        .recv()
        .map_err(|error| GpuError::Render(error.to_string()))?
        .map_err(|error| GpuError::Render(error.to_string()))?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|error| GpuError::Render(error.to_string()))?;
    let pixels = mapped
        .chunks(padded as usize)
        .flat_map(|line| &line[..row as usize])
        .copied()
        .collect();

    Ok(pixels)
}
