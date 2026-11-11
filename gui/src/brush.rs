use crate::model::Glyph;
use serde::{Deserialize, Serialize};

/// A reusable bitmap stamp. Only set pixels are painted; blank cells in the
/// brush are transparent, so a saved radical can be stamped over existing ink.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brush {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<bool>,
}

impl Brush {
    pub fn new(name: String, width: usize, height: usize, pixels: Vec<bool>) -> Self {
        let mut value = Self {
            name,
            width,
            height,
            pixels,
        };
        value.sanitize();
        value
    }

    /// Capture a rectangle in glyph bitmap coordinates (0-based, not line-box
    /// coordinates). Blank pixels become transparent brush cells.
    pub fn from_glyph_region(glyph: &Glyph, x0: usize, y0: usize, x1: usize, y1: usize) -> Self {
        let width = x1.saturating_sub(x0) + 1;
        let height = y1.saturating_sub(y0) + 1;
        let mut pixels = vec![false; width * height];
        for y in 0..height {
            for x in 0..width {
                let gx = x0 + x;
                let gy = y0 + y;
                pixels[y * width + x] =
                    gx < glyph.width && gy < glyph.height && glyph.data[gy * glyph.width + gx];
            }
        }
        Self::new("笔刷".to_owned(), width, height, pixels)
    }

    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            "未命名笔刷"
        } else {
            self.name.trim()
        }
    }

    pub fn sanitize(&mut self) {
        self.width = self.width.clamp(1, 256);
        self.height = self.height.clamp(1, 256);
        self.pixels.resize(self.width * self.height, false);
    }

    /// Stamp the brush with its top-left corner at line-box coordinate (x, y).
    /// Only set pixels are painted; transparent brush cells leave the target
    /// glyph untouched.
    pub fn stamp(&self, glyph: &mut Glyph, x: i32, y: i32) {
        for by in 0..self.height {
            for bx in 0..self.width {
                if self.pixels[by * self.width + bx] {
                    glyph.set_pixel(x + bx as i32, y + by as i32, true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph() -> Glyph {
        Glyph {
            advance: 8,
            top: 0,
            left: 0,
            width: 4,
            height: 3,
            data: vec![
                true, false, true, false, false, true, false, false, true, true, false, false,
            ],
        }
    }

    #[test]
    fn captures_a_region_with_transparent_cells() {
        let brush = Brush::from_glyph_region(&glyph(), 1, 0, 2, 1);
        assert_eq!(brush.width, 2);
        assert_eq!(brush.height, 2);
        assert_eq!(brush.pixels, vec![false, true, true, false]);
    }

    #[test]
    fn stamping_paints_only_set_pixels_and_expands_the_target() {
        let brush = Brush::new("test".to_owned(), 2, 2, vec![true, false, false, true]);
        let mut target = Glyph::new_blank(8);
        target.set_pixel(1, 1, true);
        brush.stamp(&mut target, 0, 0);
        assert!(target.get_pixel(0, 0));
        assert!(target.get_pixel(1, 1)); // existing pixel remains
        assert!(!target.get_pixel(1, 0)); // transparent brush cell did nothing
        assert!(!target.get_pixel(1, 2));
    }
}
