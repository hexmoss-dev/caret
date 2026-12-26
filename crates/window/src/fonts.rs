//! Fonts found, shaped and rasterised in Rust: the faces of the terminal's family, the
//! size of a cell, and each glyph's pixels.

mod catalog;
mod raster;

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::rc::Rc;
use std::sync::Arc;

use caret_protocol::{BOLD, Glyph, GlyphText, ITALIC};
use foldhash::fast::RandomState;
use harfrust::{
    Buffer as ShapeBuffer, Direction, Feature, Font as ShapeFont, Script, ShapeOptions, ShapePlan,
    ShaperFont, Tag,
};
use swash::scale::image::Image;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Format, Transform, Vector};

pub use self::catalog::installed;
#[cfg(test)]
use self::catalog::{CharSet, face_has, regular};
use self::catalog::{Face, Fallbacks, choose_family, face};
pub use self::raster::Raster;
#[cfg(test)]
use self::raster::over;
use self::raster::{compose, shrink};
use crate::config::FontChoice;

/// How far a face without italics is slanted to stand in for one, as a tangent.
const SLANT: f32 = 0.2;

/// Symbols in a row beyond this are left apart: a ruler of dashes as one glyph for each
/// of its lengths would fill the atlas.
const LONGEST_LIGATURE: usize = 12;

/// Runs remembered before the table is emptied.
const LIGATURE_RUNS: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum FontError {
    #[error("no monospaced font is installed")]
    NoFont,
}

/// Sizes in device pixels, measured from the cell's top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellMetrics {
    pub width: i32,
    pub height: i32,
    pub baseline: i32,
    pub underline: i32,
    pub underline_thickness: i32,
    pub strikeout: i32,
    pub strikeout_thickness: i32,
}

/// A glyph of shaped text, its place in pixels from where the text starts.
struct Shaped {
    id: u16,
    /// The byte of the text it starts at.
    cluster: usize,
    x: f32,
    y: f32,
    /// Where the pen was before it, and how far it moves the pen.
    pen: f32,
    advance: f32,
}

pub struct Fonts {
    /// Regular, bold, italic, bold italic: indexed by style.
    styles: [Face; 4],
    /// The size in pixels to the em.
    size: f32,
    cell: CellMetrics,
    context: ScaleContext,
    fallbacks: RefCell<Fallbacks>,
    /// The OpenType features the terminal's text is shaped with.
    features: Vec<Feature>,
    ligatures: bool,
    /// How runs of symbols divide into ligatures, by style.
    divided: [HashMap<Box<str>, Rc<[u8]>, RandomState>; 4],
    /// What shaping takes from each face, at each weight it is drawn at.
    shapings: RefCell<HashMap<(u64, Option<u32>), Shaping>>,
}

impl Fonts {
    /// The faces of the family `choice` names among `database`'s, or of the first
    /// installed family of those Caret prefers, on a screen of `scale` device pixels to
    /// the logical one.
    ///
    /// # Errors
    ///
    /// When no monospaced font is installed.
    pub fn new(
        mut database: fontdb::Database,
        choice: &FontChoice,
        scale: f32,
    ) -> Result<Self, FontError> {
        let family = choose_family(&database, choice.family.as_deref()).ok_or(FontError::NoFont)?;
        let mut face = |weight, style| face(&mut database, &family, weight, style);
        let styles = [
            face(fontdb::Weight::NORMAL, fontdb::Style::Normal),
            face(fontdb::Weight::BOLD, fontdb::Style::Normal),
            face(fontdb::Weight::NORMAL, fontdb::Style::Italic),
            face(fontdb::Weight::BOLD, fontdb::Style::Italic),
        ];
        let [Some(regular), Some(bold), Some(italic), Some(bold_italic)] = styles else {
            return Err(FontError::NoFont);
        };
        // CSS pixels: 96 to the inch, 72 points.
        let size = choice.points * 96.0 / 72.0 * scale;
        let cell = measure(&regular, size).ok_or(FontError::NoFont)?;
        Ok(Self {
            styles: [regular, bold, italic, bold_italic],
            size,
            cell,
            context: ScaleContext::new(),
            fallbacks: RefCell::new(Fallbacks::new(database)),
            features: choice.features.clone(),
            ligatures: choice.ligatures,
            divided: Default::default(),
            shapings: RefCell::default(),
        })
    }

    /// The faces `choice` names at `scale`, among the fonts these were found among.
    ///
    /// # Errors
    ///
    /// When no monospaced font is installed.
    pub fn at(&self, choice: &FontChoice, scale: f32) -> Result<Self, FontError> {
        Self::new(self.fallbacks.borrow().database.clone(), choice, scale)
    }

    pub fn cell(&self) -> CellMetrics {
        self.cell
    }

    /// Sorted unique monospaced font families installed in the loaded font database.
    pub fn monospace_families(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .fallbacks
            .borrow()
            .database
            .faces()
            .filter(|info| info.monospaced && info.style == fontdb::Style::Normal)
            .filter_map(|info| info.families.first().map(|(name, _)| name.clone()))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The pixels of `glyph`, or none for one that draws nothing, such as a space.
    pub fn raster(&mut self, glyph: &Glyph) -> Option<Raster> {
        let text = match &glyph.text {
            GlyphText::Char(c) => c.to_string(),
            GlyphText::Cluster(text) => text.to_string(),
        };
        let cells = if glyph.wide { 2 } else { 1 };
        if let GlyphText::Char(c) = glyph.text
            && let Some(raster) = self.drawn(c, cells)
        {
            return Some(raster);
        }
        let first = text.chars().next()?;
        let style = usize::from(glyph.style & (BOLD | ITALIC));
        let face = self.styles[style].clone();
        let face = if face.has(first) {
            face
        } else {
            let mut fallback = self.fallbacks.borrow_mut().face(first, false)?;
            if glyph.style & BOLD != 0 {
                fallback.weigh(fontdb::Weight::BOLD);
            }
            fallback.slant = glyph.style & ITALIC != 0;
            fallback
        };
        let placed = self.shape_and_render(&face, &text)?;
        let mut raster = compose(&placed)?;
        // Colour bitmaps come at the size they were drawn at; they are fitted to their
        // cells, keeping their proportions.
        if raster.color {
            let room = (self.cell.width * cells) as f32;
            let fit =
                (room / raster.width as f32).min(self.cell.height as f32 / raster.height as f32);
            if fit < 1.0 {
                raster = shrink(&raster, fit);
                raster.left = (self.cell.width * cells - raster.width as i32) / 2;
                raster.top = (self.cell.height - raster.height as i32) / 2;
            }
        }
        Some(raster)
    }

    /// A box-drawing or block character, drawn to fill its cells.
    fn drawn(&self, c: char, cells: i32) -> Option<Raster> {
        let width = self.cell.width * cells;
        let light = (self.cell.width / 8)
            .max(self.cell.underline_thickness)
            .max(1);
        let cover = crate::box_drawing::coverage(
            c,
            width.unsigned_abs(),
            self.cell.height.unsigned_abs(),
            light.unsigned_abs(),
        )?;
        Some(Raster {
            width: width.unsigned_abs(),
            height: self.cell.height.unsigned_abs(),
            left: 0,
            top: 0,
            pixels: cover.iter().flat_map(|&a| [a, a, a, a]).collect(),
            color: false,
        })
    }

    /// Each glyph `text` shapes to in `face`, rendered and placed against the baseline.
    fn shape_and_render(&mut self, face: &Face, text: &str) -> Option<Vec<(i32, i32, Image)>> {
        let (glyphs, _) = self.shape(face, text, self.size, true)?;
        Some(self.render(face, self.size, &glyphs, self.cell.baseline))
    }

    /// How a run of ASCII symbols of `style` divides, as the lengths of its parts in
    /// order: more than one for symbols the font draws differently together than each
    /// alone, which are then one glyph, a [`GlyphText::Cluster`]. None while ligatures
    /// are off.
    pub fn ligatures(&mut self, run: &str, style: u8) -> Option<Rc<[u8]>> {
        if !self.ligatures {
            return None;
        }
        let style = style & (BOLD | ITALIC);
        let divided = usize::from(style);
        if let Some(parts) = self.divided[divided].get(run) {
            return Some(parts.clone());
        }
        let face = &self.styles[usize::from(style)];
        let glyphs = |text: &str| {
            self.shape(face, text, self.size, true)
                .map(|(glyphs, _)| glyphs)
                .unwrap_or_default()
        };
        let together = glyphs(run);
        let alone: Vec<_> = (0..run.len())
            .map(|index| glyphs(&run[index..=index]))
            .collect();
        let parts: Rc<[u8]> = divide(&joined(&together, &alone)).into();
        if self.divided[divided].len() >= LIGATURE_RUNS {
            self.divided[divided].clear();
        }
        self.divided[divided].insert(run.into(), parts.clone());
        Some(parts)
    }

    /// `glyphs` of `face` rendered at `size`, placed against a baseline `baseline` pixels
    /// down.
    fn render(
        &mut self,
        face: &Face,
        size: f32,
        glyphs: &[Shaped],
        baseline: i32,
    ) -> Vec<(i32, i32, Image)> {
        let Some(font) = face.font() else {
            return Vec::new();
        };
        let mut scaler = self
            .context
            .builder_with_id(font, [face.key, 0])
            .size(size)
            .hint(true)
            // The context keeps the last face's coordinates, which a face drawn at its
            // default weight would otherwise take.
            .normalized_coords(std::iter::empty::<swash::NormalizedCoord>())
            .variations(face.weight.map(|weight| ("wght", weight)))
            .build();
        let mut render = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ]);
        render.format(Format::Alpha);
        if face.embolden {
            render.embolden(size / 24.0);
        }
        if face.slant {
            render.transform(Some(Transform::skew(
                swash::zeno::Angle::from_radians(0.0),
                swash::zeno::Angle::from_radians(-SLANT.atan()),
            )));
        }
        let mut placed = Vec::new();
        for glyph in glyphs {
            let whole = glyph.x.floor();
            render.offset(Vector::new(glyph.x - whole, 0.0));
            let image = crate::color_glyph::paint(face.bytes(), face.index, glyph.id, size)
                .or_else(|| render.render(&mut scaler, glyph.id));
            let Some(image) = image else {
                continue;
            };
            if image.placement.width == 0 || image.placement.height == 0 {
                continue;
            }
            let left = whole as i32 + image.placement.left;
            let top = baseline - glyph.y.round() as i32 - image.placement.top;
            placed.push((left, top, image));
        }
        placed
    }
}

/// What a plan for shaping is made for: the terminal's features or none, for text of a
/// direction and script.
type PlanKey = (bool, Direction, Option<Script>);

/// What shaping in a face at a weight reads from the font once.
struct Shaping {
    font: ShapeFont,
    /// Plans take longer to make than shaping a line with.
    plans: HashMap<PlanKey, ShapePlan>,
}

impl Shaping {
    fn new(face: &Face) -> Option<Self> {
        let mut font = ShapeFont::new(Arc::clone(&face.data), face.index)?;
        if let Some(value) = face.weight {
            font = font
                .instance_builder()
                .variations([(Tag::new(b"wght"), value)])
                .build();
        }
        Some(Self {
            font,
            plans: HashMap::new(),
        })
    }
}

impl Fonts {
    /// `text` shaped in `face` at `size` pixels to the em, with the terminal's features
    /// or none, and how far it moves the pen.
    fn shape(
        &self,
        face: &Face,
        text: &str,
        size: f32,
        terminal: bool,
    ) -> Option<(Vec<Shaped>, f32)> {
        let features: &[Feature] = if terminal { &self.features } else { &[] };
        let mut shapings = self.shapings.borrow_mut();
        let shaping = match shapings.entry((face.key, face.weight.map(f32::to_bits))) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(place) => place.insert(Shaping::new(face)?),
        };
        let shaper = ShaperFont::new(&shaping.font);
        let to_pixels = size / f32::from(shaping.font.units_per_em());
        let mut buffer = ShapeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        // Text of no script of its own, such as symbols, has none, which the plan must
        // be made for as well.
        let script = buffer.script().filter(|&script| script != Script::UNKNOWN);
        let direction = buffer.direction();
        let plan = shaping
            .plans
            .entry((terminal, direction, script))
            .or_insert_with(|| ShapePlan::new(&shaping.font, direction, script, None, features));
        let options = ShapeOptions::new().plan(Some(plan)).features(features);
        harfrust::shape(&shaper, &mut buffer, options).ok()?;
        let mut pen = 0.0f32;
        let mut glyphs = Vec::new();
        for (info, position) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            let advance = position.x_advance as f32 * to_pixels;
            if let Ok(id) = u16::try_from(info.glyph_id) {
                glyphs.push(Shaped {
                    id,
                    cluster: info.cluster as usize,
                    x: pen + position.x_offset as f32 * to_pixels,
                    y: position.y_offset as f32 * to_pixels,
                    pen,
                    advance,
                });
            }
            pen += advance;
        }
        Some((glyphs, pen))
    }
}

/// For each character of a run, whether the font draws it differently `together` with
/// its neighbours than `alone`.
fn joined(together: &[Shaped], alone: &[Vec<Shaped>]) -> Vec<bool> {
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    alone
        .iter()
        .enumerate()
        .map(|(index, alone)| {
            let mut here = together.iter().filter(|glyph| glyph.cluster == index);
            !matches!(
                (here.next(), here.next(), alone.as_slice()),
                (Some(glyph), None, [only])
                    if glyph.id == only.id
                        && same(glyph.advance, only.advance)
                        && same(glyph.x - glyph.pen, only.x - only.pen)
                        && same(glyph.y, only.y)
            )
        })
        .collect()
}

/// The lengths of a run's glyphs: characters joined to their neighbours make one, unless
/// there are more than [`LONGEST_LIGATURE`] of them.
fn divide(joined: &[bool]) -> Vec<u8> {
    let mut parts = Vec::with_capacity(joined.len());
    let mut index = 0;
    while index < joined.len() {
        let length = joined[index..].iter().take_while(|&&joined| joined).count();
        if (2..=LONGEST_LIGATURE).contains(&length) {
            parts.push(length as u8);
        } else {
            parts.extend(std::iter::repeat_n(1, length.max(1)));
        }
        index += length.max(1);
    }
    parts
}

fn measure(face: &Face, size: f32) -> Option<CellMetrics> {
    let font = face.font()?;
    let metrics = font.metrics(&[]).scale(size);
    let advances = font.glyph_metrics(&[]).scale(size);
    let width = advances
        .advance_width(font.charmap().map('M'))
        .round()
        .max(1.0) as i32;
    let ascent = metrics.ascent.ceil() as i32;
    let descent = metrics.descent.ceil() as i32;
    let height = (ascent + descent).max(1);
    let thickness = metrics.stroke_size.round().max(1.0) as i32;
    // Offsets are above the baseline, to the top edge of the stroke.
    let underline = (ascent - metrics.underline_offset.round() as i32).min(height - thickness);
    let strikeout = ascent - metrics.strikeout_offset.round() as i32;
    Some(CellMetrics {
        width,
        height,
        baseline: ascent,
        underline,
        underline_thickness: thickness,
        strikeout,
        strikeout_thickness: thickness,
    })
}

#[cfg(test)]
mod tests;
