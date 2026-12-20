//! The picture behind an empty desk: the birch-bark letter drawn in
//! `art/`, softened into the desk's color so that it is barely there. It is
//! built into the app and handed to each painter under a name of its own.

use std::path::Path;

use beresta::document::layout::pages::Item;
use beresta::document::render::screen::Painter;

use crate::ui;
use crate::view::DESK;

/// The name the painter holds the picture under.
pub const NAME: &str = "beresta:desk.png";

/// The picture, as `art/birch_bark.py` writes it.
const PICTURE: &[u8] = include_bytes!("../../../art/birch-bark-desk.png");

/// A painter holding the picture.
#[must_use]
pub fn painter() -> Painter {
    let mut painter = Painter::new();
    painter.hold(Path::new(NAME), PICTURE);

    painter
}

/// The picture's width and height in pixels, read from its PNG header.
#[must_use]
pub fn pixels() -> (f32, f32) {
    let read = |at: usize| {
        let bytes = [
            PICTURE[at],
            PICTURE[at + 1],
            PICTURE[at + 2],
            PICTURE[at + 3],
        ];
        // A picture's sides are a few thousand pixels, well inside f32.
        #[allow(clippy::cast_precision_loss)]
        let side = u32::from_be_bytes(bytes) as f32;

        side
    };

    (read(16), read(20))
}

/// The desk at `origin`, `size` big, in its color with the picture as large
/// as fits, centered: the picture's edges are the desk's color, so it has
/// no edge of its own.
#[must_use]
pub fn items(origin: (f32, f32), size: (f32, f32)) -> Vec<Item> {
    let (width, height) = pixels();
    let scale = (size.0 / width).min(size.1 / height);
    let shown = (scale * width, scale * height);
    let placed = (
        origin.0 + 0.5 * (size.0 - shown.0),
        origin.1 + 0.5 * (size.1 - shown.1),
    );

    vec![
        ui::fill(origin, size, DESK),
        Item::Image {
            path: NAME.into(),
            origin: placed,
            size: shown,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_a_png_whose_edges_are_the_desks_color() {
        let decoded = image::load_from_memory(PICTURE)
            .expect("a picture")
            .into_rgb8();
        let (width, height) = decoded.dimensions();
        #[allow(clippy::cast_precision_loss)]
        let read = (width as f32, height as f32);
        assert_eq!(pixels(), read, "the header's size is the picture's");
        let desk = [DESK.red, DESK.green, DESK.blue];
        for (x, y) in [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ] {
            assert_eq!(decoded.get_pixel(x, y).0, desk, "corner ({x}, {y})");
        }
    }

    #[test]
    fn the_picture_fits_the_desk_centered_on_its_color() {
        let items = items((100.0, 40.0), (1000.0, 2000.0));
        let Item::Fill {
            origin,
            size,
            color,
        } = &items[0]
        else {
            panic!("the desk's color first");
        };
        assert_eq!(
            (*origin, *size, *color),
            ((100.0, 40.0), (1000.0, 2000.0), DESK)
        );
        let Item::Image { origin, size, .. } = &items[1] else {
            panic!("then the picture");
        };
        let (width, height) = pixels();
        assert!((size.0 - 1000.0).abs() < 1e-3, "as wide as the desk");
        assert!(
            (size.0 / size.1 - width / height).abs() < 1e-3,
            "its shape kept"
        );
        assert!((origin.0 - 100.0).abs() < 1e-3);
        assert!(
            (origin.1 + 0.5 * size.1 - (40.0 + 1000.0)).abs() < 1e-3,
            "centered down the desk"
        );
    }
}
