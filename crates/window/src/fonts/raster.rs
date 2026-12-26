//! Glyph image composition and downscaling for terminal cells.

use swash::scale::image::{Content, Image};

/// A glyph's pixels and where they go, from the top left of its cell or line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    /// Premultiplied RGBA.
    pub pixels: Vec<u8>,
    /// Coloured, an emoji; otherwise white, a coverage mask the text colour is applied to.
    pub color: bool,
}

/// The glyph images of one cell drawn into one, colour over coverage.
pub(super) fn compose(placed: &[(i32, i32, Image)]) -> Option<Raster> {
    let left = placed.iter().map(|(x, _, _)| *x).min()?;
    let top = placed.iter().map(|(_, y, _)| *y).min()?;
    let right = placed
        .iter()
        .map(|(x, _, image)| x + image.placement.width as i32)
        .max()?;
    let bottom = placed
        .iter()
        .map(|(_, y, image)| y + image.placement.height as i32)
        .max()?;
    let (width, height) = ((right - left) as u32, (bottom - top) as u32);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let mut color = false;
    for (x, y, image) in placed {
        let (image_width, image_height) = (image.placement.width, image.placement.height);
        for row in 0..image_height {
            for column in 0..image_width {
                let source = (row * image_width + column) as usize;
                let rgba = match image.content {
                    Content::Mask => {
                        let a = image.data[source];
                        [a, a, a, a]
                    }
                    Content::Color => {
                        color = true;
                        let [r, g, b, a] = image.data[source * 4..source * 4 + 4] else {
                            continue;
                        };
                        let premultiply = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
                        [premultiply(r), premultiply(g), premultiply(b), a]
                    }
                    Content::SubpixelMask => {
                        let a = image.data[source * 4 + 3];
                        [a, a, a, a]
                    }
                };
                let target_x = (x - left) as u32 + column;
                let target_y = (y - top) as u32 + row;
                let target = ((target_y * width + target_x) * 4) as usize;
                over(&mut pixels[target..target + 4], rgba);
            }
        }
    }
    Some(Raster {
        width,
        height,
        left,
        top,
        pixels,
        color,
    })
}

/// Premultiplied `source` drawn over `target`.
pub(super) fn over(target: &mut [u8], source: [u8; 4]) {
    let keep = 255 - u16::from(source[3]);
    for (target, source) in target.iter_mut().zip(source) {
        *target = (u16::from(source) + u16::from(*target) * keep / 255).min(255) as u8;
    }
}

/// `raster` scaled down by `factor`, each pixel the average of those it covers.
pub(super) fn shrink(raster: &Raster, factor: f32) -> Raster {
    let width = ((raster.width as f32 * factor).round() as u32).max(1);
    let height = ((raster.height as f32 * factor).round() as u32).max(1);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let (y0, y1) = span(y, height, raster.height);
        for x in 0..width {
            let (x0, x1) = span(x, width, raster.width);
            let mut sum = [0u32; 4];
            for source_y in y0..y1 {
                for source_x in x0..x1 {
                    let source = ((source_y * raster.width + source_x) * 4) as usize;
                    for (total, value) in sum.iter_mut().zip(&raster.pixels[source..source + 4]) {
                        *total += u32::from(*value);
                    }
                }
            }
            let count = (y1 - y0) * (x1 - x0);
            let target = ((y * width + x) * 4) as usize;
            for (pixel, total) in pixels[target..target + 4].iter_mut().zip(sum) {
                *pixel = (total / count.max(1)) as u8;
            }
        }
    }
    Raster {
        width,
        height,
        left: raster.left,
        top: raster.top,
        pixels,
        color: raster.color,
    }
}

/// The source pixels, first and past the last, that target pixel `index` of `count`
/// covers out of `source` pixels.
fn span(index: u32, count: u32, source: u32) -> (u32, u32) {
    let start = index * source / count;
    let end = ((index + 1) * source / count).max(start + 1).min(source);
    (start, end)
}
