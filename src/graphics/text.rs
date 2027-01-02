//! Glyph rasterisation into one alpha atlas, at the physical pixel size actually drawn.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Semibold,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    /// Atlas position in pixels.
    pub ax: u16,
    pub ay: u16,
    pub w: u16,
    pub h: u16,
    /// Offset from pen position / baseline to the bitmap's top-left, in physical pixels.
    pub left: f32,
    pub top: f32,
    pub advance: f32,
}

pub const ATLAS: usize = 1024;

/// One shaped line of text: glyph ids with their pen positions in physical pixels.
#[derive(Debug, Default)]
pub struct Shaped {
    /// (glyph id, x from the start of the line, y above the baseline).
    pub glyphs: Vec<(u16, f32, f32)>,
    pub width: f32,
}

struct Face {
    raster: fontdue::Font,
    shape: rustybuzz::Face<'static>,
    units: f32,
}

impl Face {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        // The shaper borrows the font bytes for as long as it lives; the two faces live as long as
        // the program does, so they are leaked once instead of borrowed from a self-referencing struct.
        let bytes: &'static [u8] = Box::leak(bytes.to_vec().into_boxed_slice());
        let shape = rustybuzz::Face::from_slice(bytes, 0).ok_or("unreadable font")?;
        let units = shape.units_per_em() as f32;
        Ok(Self {
            raster: fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
                .map_err(|e| e.to_string())?,
            shape,
            units,
        })
    }
}

/// Above this many remembered lines the cache starts again.
const SHAPED_LINES: usize = 4096;

pub struct Fonts {
    regular: Face,
    semibold: Face,
    glyphs: HashMap<(FontWeight, u16, u16), Glyph>,
    shaped: RefCell<HashMap<(FontWeight, u16, String), Rc<Shaped>>>,
    shelf_x: usize,
    shelf_y: usize,
    shelf_h: usize,
    /// Rasterised glyphs waiting for upload: (x, y, w, h, coverage).
    pub pending: Vec<(usize, usize, usize, usize, Vec<u8>)>,
    /// Set when the atlas was cleared; the renderer must flush queued text first.
    pub reset: bool,
}

impl Fonts {
    pub fn new(regular: &[u8], semibold: &[u8]) -> Result<Self, String> {
        Ok(Self {
            regular: Face::new(regular)?,
            semibold: Face::new(semibold)?,
            glyphs: HashMap::new(),
            shaped: RefCell::new(HashMap::new()),
            shelf_x: 1,
            shelf_y: 1,
            shelf_h: 0,
            pending: Vec::new(),
            reset: false,
        })
    }

    fn face(&self, weight: FontWeight) -> &Face {
        match weight {
            FontWeight::Regular => &self.regular,
            FontWeight::Semibold => &self.semibold,
        }
    }

    pub fn ascent(&self, weight: FontWeight, px: f32) -> f32 {
        self.face(weight)
            .raster
            .horizontal_line_metrics(px)
            .map_or(px * 0.8, |m| m.ascent)
    }

    /// The text as glyphs in the order they are drawn, left to right. Arabic and Hebrew are joined
    /// and reordered, and kerning and ligatures are applied.
    pub fn shape(&self, text: &str, weight: FontWeight, px: u16) -> Rc<Shaped> {
        let key = (weight, px, text.to_owned());
        if let Some(found) = self.shaped.borrow().get(&key) {
            return Rc::clone(found);
        }
        let shaped = Rc::new(self.shape_uncached(text, weight, px));
        let mut cache = self.shaped.borrow_mut();
        if cache.len() >= SHAPED_LINES {
            cache.clear();
        }
        cache.insert(key, Rc::clone(&shaped));
        shaped
    }

    fn shape_uncached(&self, text: &str, weight: FontWeight, px: u16) -> Shaped {
        let face = self.face(weight);
        let scale = px as f32 / face.units;
        let mut out = Shaped::default();
        for (range, rtl) in runs(text) {
            let mut buffer = rustybuzz::UnicodeBuffer::new();
            buffer.push_str(&text[range]);
            buffer.guess_segment_properties();
            buffer.set_direction(if rtl {
                rustybuzz::Direction::RightToLeft
            } else {
                rustybuzz::Direction::LeftToRight
            });
            let done = rustybuzz::shape(&face.shape, &[], buffer);
            for (info, pos) in done.glyph_infos().iter().zip(done.glyph_positions()) {
                let x = out.width + pos.x_offset as f32 * scale;
                out.glyphs
                    .push((info.glyph_id as u16, x, pos.y_offset as f32 * scale));
                out.width += pos.x_advance as f32 * scale;
            }
        }
        out
    }

    pub fn glyph(&mut self, weight: FontWeight, id: u16, px: u16) -> Glyph {
        if let Some(glyph) = self.glyphs.get(&(weight, id, px)) {
            return *glyph;
        }
        let (metrics, coverage) = self.face(weight).raster.rasterize_indexed(id, px as f32);
        let (w, h) = (metrics.width, metrics.height);
        if self.shelf_x + w + 1 > ATLAS {
            self.shelf_x = 1;
            self.shelf_y += self.shelf_h + 1;
            self.shelf_h = 0;
        }
        if self.shelf_y + h + 1 > ATLAS {
            // Full: start again. Only glyphs on screen are re-rasterised.
            self.glyphs.clear();
            self.pending.clear();
            self.shelf_x = 1;
            self.shelf_y = 1;
            self.shelf_h = 0;
            self.reset = true;
        }
        let glyph = Glyph {
            ax: self.shelf_x as u16,
            ay: self.shelf_y as u16,
            w: w as u16,
            h: h as u16,
            left: metrics.xmin as f32,
            top: -(metrics.height as f32 + metrics.ymin as f32),
            advance: metrics.advance_width,
        };
        if w > 0 && h > 0 {
            self.pending
                .push((self.shelf_x, self.shelf_y, w, h, coverage));
        }
        self.shelf_x += w + 1;
        self.shelf_h = self.shelf_h.max(h);
        self.glyphs.insert((weight, id, px), glyph);
        glyph
    }

    /// Width in physical pixels.
    pub fn measure(&self, text: &str, weight: FontWeight, px: u16) -> f32 {
        self.shape(text, weight, px).width
    }
}

/// The runs of a line in the order they are drawn, each with its reading direction.
fn runs(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    // Most text is plain left-to-right; skip the bidi work unless a right-to-left letter shows up.
    let rtl_possible = text.chars().any(|c| {
        matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x200F | 0x202B | 0x202E | 0x2067)
    });
    if !rtl_possible || text.is_empty() {
        return vec![(0..text.len(), false)];
    }
    let info = unicode_bidi::BidiInfo::new(text, None);
    let mut out = Vec::new();
    for paragraph in &info.paragraphs {
        let (levels, visual) = info.visual_runs(paragraph, paragraph.range.clone());
        for run in visual {
            let rtl = levels.get(run.start).is_some_and(|l| l.is_rtl());
            out.push((run, rtl));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> Fonts {
        let read = |n: &str| {
            std::fs::read(format!("{}/assets/fonts/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
        };
        Fonts::new(&read("alexandria-400.ttf"), &read("alexandria-600.ttf")).unwrap()
    }

    #[test]
    fn latin_text_has_one_glyph_per_letter() {
        let f = fonts();
        let s = f.shape("Movies", FontWeight::Regular, 32);
        assert_eq!(s.glyphs.len(), 6);
        assert!(s.width > 60. && s.width < 200.);
        assert!(s.glyphs.windows(2).all(|w| w[0].1 < w[1].1));
    }

    #[test]
    fn arabic_letters_are_joined_into_their_connected_forms() {
        let f = fonts();
        let word = "سلام";
        let s = f.shape(word, FontWeight::Regular, 32);
        // The joined forms are other glyphs than the isolated letters the font maps directly.
        let isolated: Vec<u16> = word
            .chars()
            .map(|c| f.regular.raster.lookup_glyph_index(c))
            .collect();
        let mut shown: Vec<u16> = s.glyphs.iter().map(|g| g.0).collect();
        shown.reverse();
        assert_ne!(shown, isolated, "letters were left separate");
        assert!(shown.iter().all(|g| *g != 0), "a letter has no glyph");
    }

    #[test]
    fn arabic_reads_right_to_left_inside_english() {
        let f = fonts();
        let plain = f.shape("ab", FontWeight::Regular, 32).width;
        let mixed = f.shape("ab سلام", FontWeight::Regular, 32);
        assert!(mixed.width > plain);
        // The English part stays on the left.
        let first = f.face(FontWeight::Regular).raster.lookup_glyph_index('a');
        assert_eq!(mixed.glyphs[0].0, first);
    }

    #[test]
    fn every_character_the_app_draws_has_a_glyph() {
        let f = fonts();
        for c in "°·×–—•…↑→↓∞éñüAZaz09".chars() {
            assert_ne!(f.regular.raster.lookup_glyph_index(c), 0, "{c:?}");
        }
    }
}
