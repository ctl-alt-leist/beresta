//! A frame of the workspace: what the window shows, as a Vello scene, and
//! what renders scenes: into a surface the system shows, the desktop's
//! window or the iPad's layer, or into pixels without one, keeping its
//! device from frame to frame.

use beresta::document::layout::units::Color;
use beresta::document::render::screen::{PAPER, Painter, paint};
use thiserror::Error;
use vello::kurbo::Affine;
use vello::peniko::ImageBrush;
use vello::util::{RenderContext, RenderSurface};
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

use crate::ui;
use crate::view;
use crate::workspace::Workspace;

/// Draws what the workspace shows into `scene`, at `scale` pixels to the
/// point: the desk, the note, the reader, or the pages, and the chrome over
/// them.
pub fn draw_workspace(
    scene: &mut Scene,
    painter: &mut Painter,
    workspace: &mut Workspace,
    scale: f64,
) {
    let window = Affine::scale(scale);
    // Pictures are toned once the slider rests.
    painter.set_scheme(workspace.scheme(), !workspace.appearance.is_sliding);
    painter.set_dress(workspace.appearance.dress());
    let (left, top, width, _) = workspace.desk();
    let color = if workspace.paged.is_some() {
        view::DESK
    } else {
        PAPER
    };
    let ground = ui::fill((left, 0.0), (width, workspace.size.1), color);
    painter.draw_item(scene, &ground, &workspace.ui.book, window);
    if let Some(paged) = workspace.paged.as_mut() {
        let desk = window * Affine::translate((f64::from(left), f64::from(top)));
        let book = paged.book.as_ref().unwrap_or(&workspace.ui.book);
        let visible = paged.view.visible();
        for n in visible.clone() {
            let origin = paged.view.page_origin(n);
            let transform = desk * Affine::translate(origin) * Affine::scale(paged.view.zoom);
            painter.draw_page(
                scene,
                &paged.view.pages[n],
                paged.page_size,
                book,
                transform,
            );
            let seen_at = paged.view.zoom * scale;
            if let Some(image) = paged.source.pdf_mut().and_then(|pdf| pdf.image(n, seen_at)) {
                // Each page fills the slot of the first, whatever its own size.
                let fitted = Affine::scale_non_uniform(
                    f64::from(paged.page_size.0) / f64::from(image.width),
                    f64::from(paged.page_size.1) / f64::from(image.height),
                );
                scene.draw_image(&ImageBrush::new(image.clone()), transform * fitted);
            }
        }
        if let Some(pdf) = paged.source.pdf_mut() {
            // A page just above or below stays drawn for a short scroll.
            pdf.keep(&(visible.start.saturating_sub(1)..visible.end + 1));
        }
    } else if let (Some(reading), Some(pane)) = (&workspace.reading, &workspace.note) {
        let (x, y) = workspace.reading_origin();
        let zoom = workspace.zoom();
        let column = window
            * Affine::translate((f64::from(x), f64::from(y)))
            * Affine::scale(f64::from(zoom));
        // Only the notes that reach into the window are drawn.
        let from = (top - y) / zoom;
        let to = from + workspace.size.1 / zoom;
        for item in reading.items(from, to) {
            painter.draw_item(scene, &item, &pane.book, column);
        }
    } else if workspace.note.is_some() {
        let misspelled = workspace.misspellings();
        let marks = workspace.find_marks();
        let (x, y) = workspace.column_origin();
        let column = window
            * Affine::translate((f64::from(x), f64::from(y)))
            * Affine::scale(f64::from(workspace.zoom()));
        if let Some(pane) = &workspace.note {
            // Only what the window shows of the column is drawn.
            let zoom = workspace.zoom();
            let shown = (-y / zoom)..((workspace.size.1 - y) / zoom);
            for item in pane.items_within(&marks, &misspelled, shown) {
                painter.draw_item(scene, &item, &pane.book, column);
            }
        }
    }
    // The chrome is drawn over the page, which may run under it
    // in a narrow window.
    for item in &workspace.chrome_items() {
        painter.draw_item(scene, item, &workspace.ui.book, window);
    }
    for item in &workspace.as_is_items() {
        painter.draw_item_as_is(scene, item, &workspace.ui.book, window);
    }
}

/// Why a frame could not be rendered.
#[derive(Debug, Error)]
pub enum FrameError {
    /// No adapter or device could be had.
    #[error("no GPU device: {0}")]
    Device(String),
    /// Vello could not render.
    #[error("rendering failed: {0}")]
    Render(String),
}

/// What renders scenes into a surface the system shows: a window's, or a
/// layer's.
pub struct Onscreen {
    context: RenderContext,
    surface: RenderSurface<'static>,
    renderer: Renderer,
}

impl Onscreen {
    /// A renderer into `surface`, made by `context`'s instance, `width` by
    /// `height` pixels.
    ///
    /// # Errors
    ///
    /// No device can draw into the surface, or Vello cannot start.
    pub fn new(
        mut context: RenderContext,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, FrameError> {
        let mut surface = pollster::block_on(context.create_render_surface(
            surface,
            width.max(1),
            height.max(1),
            wgpu::PresentMode::AutoVsync,
        ))
        .map_err(|error| FrameError::Device(error.to_string()))?;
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

    /// The size of the surface, in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.surface.config.width, self.surface.config.height)
    }

    /// Matches the surface to a new size in pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 && (width, height) != self.size() {
            self.context
                .resize_surface(&mut self.surface, width, height);
        }
    }

    /// Draws `scene` over `background` and shows it.
    ///
    /// # Errors
    ///
    /// Vello cannot render the scene.
    pub fn draw(&mut self, scene: &Scene, background: Color) -> Result<(), FrameError> {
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
            .map_err(|error| FrameError::Render(error.to_string()))?;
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
            // The surface no longer matches what shows it (it was resized
            // or lost); configuring it again lets the next frame draw.
            self.context.configure_surface(&self.surface);
        }

        Ok(())
    }
}

/// Vello's renderer on `device`, antialiasing by area.
fn renderer(device: &wgpu::Device) -> Result<Renderer, FrameError> {
    Renderer::new(
        device,
        RendererOptions {
            use_cpu: false,
            antialiasing_support: AaSupport::area_only(),
            num_init_threads: std::num::NonZeroUsize::new(1),
            pipeline_cache: None,
        },
    )
    .map_err(|error| FrameError::Device(error.to_string()))
}

/// `adapter`, unless it is Windows's software renderer, WARP, which a
/// machine without a GPU offers: once a frame Vello has drawn on it is
/// waited for, the process ends with an access violation.
fn drawing_adapter(adapter: wgpu::Adapter) -> Result<wgpu::Adapter, FrameError> {
    let info = adapter.get_info();
    let is_software =
        info.device_type == wgpu::DeviceType::Cpu && info.backend == wgpu::Backend::Dx12;

    if is_software {
        Err(FrameError::Device(format!(
            "{} draws in software, on which Vello's frames fail",
            info.name
        )))
    } else {
        Ok(adapter)
    }
}

/// What renders scenes into pixels, without a window: one device and one
/// renderer for every frame, and a texture kept while the size holds.
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    target: Option<(u32, u32, wgpu::Texture)>,
}

impl Offscreen {
    /// A renderer on the system's GPU.
    ///
    /// # Errors
    ///
    /// There is no GPU device, or Vello cannot start.
    pub fn new() -> Result<Self, FrameError> {
        // WGPU_BACKEND chooses the backend, as it does for the window, for a
        // system whose default one fails.
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .map_err(|error| FrameError::Device(error.to_string()))
                .and_then(drawing_adapter)?;
        // The device asks for the limits the adapter has, not wgpu's
        // defaults, which the iPad's simulator falls short of.
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|error| FrameError::Device(error.to_string()))?;
        let renderer = renderer(&device)?;

        Ok(Self {
            device,
            queue,
            renderer,
            target: None,
        })
    }

    /// Renders `scene` over `background` into `width` by `height` pixels, as
    /// rows of RGBA bytes.
    ///
    /// # Errors
    ///
    /// Vello cannot render, or the pixels cannot be read back.
    pub fn render(
        &mut self,
        scene: &Scene,
        background: Color,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, FrameError> {
        let device = &self.device;
        let queue = &self.queue;
        let is_kept = self
            .target
            .as_ref()
            .is_some_and(|(kept_width, kept_height, _)| {
                (*kept_width, *kept_height) == (width, height)
            });
        if !is_kept {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            self.target = Some((width, height, texture));
        }
        let texture = self
            .target
            .as_ref()
            .map(|(_, _, texture)| texture)
            .ok_or_else(|| FrameError::Render("no texture".to_owned()))?;
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let params = RenderParams {
            base_color: paint(background),
            width,
            height,
            antialiasing_method: AaConfig::Area,
        };
        self.renderer
            .render_to_texture(device, queue, scene, &view, &params)
            .map_err(|error| FrameError::Render(error.to_string()))?;

        read_back(device, queue, texture, width, height)
    }
}

/// The pixels of `texture`, as rows of RGBA bytes.
fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, FrameError> {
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
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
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
        .map_err(|error| FrameError::Render(error.to_string()))?;
    receiver
        .recv()
        .map_err(|error| FrameError::Render(error.to_string()))?
        .map_err(|error| FrameError::Render(error.to_string()))?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|error| FrameError::Render(error.to_string()))?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a row is a few thousand bytes"
    )]
    // Row by row, a copy of each whole row: a frame is millions of bytes,
    // and copying them one at a time took most of an iPad's frame.
    let mut pixels = Vec::with_capacity(row as usize * height as usize);
    for line in mapped.chunks(padded as usize) {
        pixels.extend_from_slice(&line[..row as usize]);
    }

    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::CHROME;

    #[test]
    fn a_workspace_is_drawn_to_pixels_by_a_renderer_kept_from_frame_to_frame() {
        let root = tempfile::tempdir().expect("a folder");
        std::fs::write(root.path().join("Note.md"), "# Note\n\nText.\n").expect("written");
        let mut workspace = Workspace::new(root.path(), (400.0, 300.0));
        let mut scene = Scene::new();
        let mut painter = Painter::new();
        draw_workspace(&mut scene, &mut painter, &mut workspace, 1.0);
        let (left, _, _, _) = workspace.desk();

        match Offscreen::new() {
            Ok(mut offscreen) => {
                for _ in 0..2 {
                    let pixels = offscreen
                        .render(&scene, view::DESK, 400, 300)
                        .expect("rendered");
                    let at = |x: usize, y: usize| {
                        let start = 4 * (y * 400 + x);
                        (pixels[start], pixels[start + 1], pixels[start + 2])
                    };
                    assert_eq!(at(5, 290), (CHROME.red, CHROME.green, CHROME.blue));
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a point within the window"
                    )]
                    let desk = (left as usize + 20, 290);
                    assert_eq!(
                        at(desk.0, desk.1),
                        (view::DESK.red, view::DESK.green, view::DESK.blue)
                    );
                }
                let smaller = offscreen
                    .render(&scene, view::DESK, 120, 80)
                    .expect("rendered");
                assert_eq!(smaller.len(), 4 * 120 * 80, "the size asked for");
            }
            // A machine without a GPU cannot draw.
            Err(error) => eprintln!("skipped: {error}"),
        }
    }
}
