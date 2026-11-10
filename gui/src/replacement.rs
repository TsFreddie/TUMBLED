use crate::model::Glyph;
use serde::{Deserialize, Serialize};

/// Maximum width/height of a replacement pattern. Patterns are drawn by hand,
/// so keeping them small also keeps the per-glyph scan cheap.
pub const MAX_PATTERN_SIDE: usize = 64;

/// One cell in a match/replacement pattern.
///
/// - `Undefined`: `?` — ignore this cell while matching; leave it unchanged
///   while replacing.
/// - `Present`: `#` — the glyph must have a pixel here; paint one here.
/// - `Absent`: `-` — the glyph must not have a pixel here; erase one here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CellState {
    #[default]
    Undefined,
    Present,
    Absent,
}

impl CellState {
    pub fn symbol(self) -> char {
        match self {
            Self::Undefined => '?',
            Self::Present => '#',
            Self::Absent => '-',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Undefined => "未定义",
            Self::Present => "有",
            Self::Absent => "无",
        }
    }

    fn from_byte(byte: u8) -> Self {
        match byte {
            b'#' => Self::Present,
            b'-' => Self::Absent,
            _ => Self::Undefined,
        }
    }
}

/// A rectangular bitmap pattern. Rows use `?`, `#` and `-`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    #[serde(default)]
    pub rows: Vec<String>,
}

impl Default for Pattern {
    fn default() -> Self {
        Self::new(8, 8)
    }
}

impl Pattern {
    pub fn new(width: usize, height: usize) -> Self {
        let width = width.clamp(1, MAX_PATTERN_SIDE);
        let height = height.clamp(1, MAX_PATTERN_SIDE);
        Self {
            rows: vec!["?".repeat(width); height],
        }
    }

    #[cfg(test)]
    pub fn from_rows(rows: &[&str]) -> Self {
        let mut pattern = Self {
            rows: rows.iter().map(|row| (*row).to_owned()).collect(),
        };
        pattern.sanitize();
        pattern
    }

    pub fn width(&self) -> usize {
        self.rows.iter().map(String::len).max().unwrap_or(0).max(1)
    }

    pub fn height(&self) -> usize {
        self.rows.len().max(1)
    }

    pub fn cell(&self, x: usize, y: usize) -> CellState {
        self.rows
            .get(y)
            .and_then(|row| row.as_bytes().get(x))
            .copied()
            .map(CellState::from_byte)
            .unwrap_or(CellState::Undefined)
    }

    pub fn set_cell(&mut self, x: usize, y: usize, state: CellState) {
        if x >= MAX_PATTERN_SIDE || y >= MAX_PATTERN_SIDE {
            return;
        }
        if self.rows.len() <= y {
            self.rows.resize(y + 1, String::new());
        }
        let width = self.width().max(x + 1);
        for row in &mut self.rows {
            if row.len() < width {
                row.push_str(&"?".repeat(width - row.len()));
            }
        }
        let row = &mut self.rows[y];
        let mut bytes = row.as_bytes().to_vec();
        bytes[x] = state.symbol() as u8;
        *row = String::from_utf8(bytes).expect("pattern rows are ASCII");
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        let width = width.clamp(1, MAX_PATTERN_SIDE);
        let height = height.clamp(1, MAX_PATTERN_SIDE);
        let mut rows = Vec::with_capacity(height);
        for y in 0..height {
            let mut row = String::with_capacity(width);
            for x in 0..width {
                row.push(self.cell(x, y).symbol());
            }
            rows.push(row);
        }
        self.rows = rows;
    }

    /// Repair patterns loaded from a hand-edited settings file: normalize
    /// unknown characters, make every row the same width and enforce size caps.
    pub fn sanitize(&mut self) {
        if self.rows.is_empty() {
            *self = Self::new(1, 1);
            return;
        }
        let width = self.width().clamp(1, MAX_PATTERN_SIDE);
        let height = self.rows.len().clamp(1, MAX_PATTERN_SIDE);
        let mut rows = Vec::with_capacity(height);
        for y in 0..height {
            let mut row = String::with_capacity(width);
            for x in 0..width {
                row.push(self.cell(x, y).symbol());
            }
            rows.push(row);
        }
        self.rows = rows;
    }

    /// A pattern must have at least one positive pixel to anchor the scan.
    /// Otherwise a pattern full of `-` would match every position of every
    /// glyph (including blank glyphs), which is never useful.
    pub fn has_anchor(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.bytes().any(|byte| byte == b'#'))
    }

    pub fn has_effect(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.bytes().any(|byte| byte != b'?'))
    }

    pub fn clear(&mut self) {
        let width = self.width();
        let height = self.height();
        *self = Self::new(width, height);
    }

    fn matches_at(&self, glyph: &Glyph, start_x: i32, start_y: i32) -> bool {
        for y in 0..self.height() {
            for x in 0..self.width() {
                match self.cell(x, y) {
                    CellState::Undefined => {}
                    CellState::Present => {
                        if !glyph_pixel(glyph, start_x + x as i32, start_y + y as i32) {
                            return false;
                        }
                    }
                    CellState::Absent => {
                        if glyph_pixel(glyph, start_x + x as i32, start_y + y as i32) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
}

/// A source pattern plus the replacement painted at every match.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplacementPair {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source: Pattern,
    #[serde(default)]
    pub target: Pattern,
}

impl ReplacementPair {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: Pattern::new(8, 8),
            target: Pattern::new(8, 8),
        }
    }

    pub fn display_name(&self) -> &str {
        let name = self.name.trim();
        if name.is_empty() {
            "未命名替换对"
        } else {
            name
        }
    }

    pub fn sanitize(&mut self) {
        self.source.sanitize();
        self.target.sanitize();
    }

    pub fn can_apply(&self) -> bool {
        self.source.has_anchor() && self.target.has_effect()
    }
}

pub struct AppliedGlyph {
    pub glyph: Glyph,
    pub matches: usize,
}

/// Count every matching top-left position, mirroring the original
/// transform_unifont.ts scan. Matches are found against the original glyph;
/// replacements from all matches are combined into one result.
pub fn match_count(glyph: &Glyph, pair: &ReplacementPair) -> usize {
    if !pair.can_apply() {
        return 0;
    }
    let mut count = 0;
    for_each_match(glyph, pair, |_, _| count += 1);
    count
}

pub fn apply_pair(glyph: &Glyph, pair: &ReplacementPair) -> Option<AppliedGlyph> {
    if !pair.can_apply() {
        return None;
    }

    let mut matches = Vec::new();
    for_each_match(glyph, pair, |x, y| matches.push((x, y)));
    if matches.is_empty() {
        return None;
    }

    let original_w = glyph.width as i32;
    let original_h = glyph.height as i32;
    let mut min_x = 0;
    let mut min_y = 0;
    let mut max_x = original_w - 1;
    let mut max_y = original_h - 1;
    let mut writes: Vec<(i32, i32, bool)> = Vec::new();

    for &(start_x, start_y) in &matches {
        for y in 0..pair.target.height() {
            for x in 0..pair.target.width() {
                let state = pair.target.cell(x, y);
                if state == CellState::Undefined {
                    continue;
                }
                let gx = start_x + x as i32;
                let gy = start_y + y as i32;
                min_x = min_x.min(gx);
                min_y = min_y.min(gy);
                max_x = max_x.max(gx);
                max_y = max_y.max(gy);
                writes.push((gx, gy, state == CellState::Present));
            }
        }
    }

    if writes.is_empty() {
        return None;
    }

    let width = (max_x - min_x + 1).max(1) as usize;
    let height = (max_y - min_y + 1).max(1) as usize;
    let mut data = vec![false; width * height];
    for y in 0..glyph.height {
        for x in 0..glyph.width {
            if glyph.data[y * glyph.width + x] {
                let nx = x as i32 - min_x;
                let ny = y as i32 - min_y;
                data[ny as usize * width + nx as usize] = true;
            }
        }
    }
    for (x, y, value) in writes {
        let nx = (x - min_x) as usize;
        let ny = (y - min_y) as usize;
        if nx < width && ny < height {
            data[ny * width + nx] = value;
        }
    }

    let mut result = Glyph {
        advance: glyph.advance,
        top: glyph.top + min_y,
        left: glyph.left + min_x,
        width,
        height,
        data,
    };
    result.normalize();
    Some(AppliedGlyph {
        glyph: result,
        matches: matches.len(),
    })
}

fn for_each_match(glyph: &Glyph, pair: &ReplacementPair, mut visit: impl FnMut(i32, i32)) {
    let source_w = pair.source.width() as i32;
    let source_h = pair.source.height() as i32;
    let glyph_w = glyph.width as i32;
    let glyph_h = glyph.height as i32;
    // Only positions where the pattern overlaps the original bitmap are
    // considered. Cells outside the bitmap count as empty.
    for start_y in -(source_h - 1)..=(glyph_h - 1) {
        for start_x in -(source_w - 1)..=(glyph_w - 1) {
            if pair.source.matches_at(glyph, start_x, start_y) {
                visit(start_x, start_y);
            }
        }
    }
}

fn glyph_pixel(glyph: &Glyph, x: i32, y: i32) -> bool {
    if x < 0 || y < 0 || x >= glyph.width as i32 || y >= glyph.height as i32 {
        return false;
    }
    glyph.data[y as usize * glyph.width + x as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(rows: &[&str]) -> Glyph {
        let width = rows.iter().map(|row| row.len()).max().unwrap_or(0);
        let mut data = vec![false; width * rows.len()];
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.bytes().enumerate() {
                data[y * width + x] = ch == b'#';
            }
        }
        Glyph {
            advance: width as i32,
            top: 3,
            left: 1,
            width,
            height: rows.len(),
            data,
        }
    }

    #[test]
    fn matching_honours_undefined_present_and_absent() {
        let glyph = glyph(&["#.."]);
        let pair = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["#-", "??"]),
            target: Pattern::from_rows(&["#"]),
        };
        assert_eq!(match_count(&glyph, &pair), 1);

        let pair_reject = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["##", "??"]),
            target: Pattern::from_rows(&["#"]),
        };
        assert_eq!(match_count(&glyph, &pair_reject), 0);
    }

    #[test]
    fn replacement_sets_clears_and_leaves_undefined_cells() {
        let glyph = glyph(&["#.", ".."]);
        let pair = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["#-"]),
            target: Pattern::from_rows(&["-#", "#?"]),
        };
        let applied = apply_pair(&glyph, &pair).expect("match");
        assert_eq!(applied.matches, 1);
        assert_eq!(applied.glyph.to_text(), "2 3 1\n #\n#");
    }

    #[test]
    fn replacement_can_expand_the_bitmap() {
        let glyph = glyph(&["#"]);
        let pair = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["#"]),
            target: Pattern::from_rows(&["#", "#"]),
        };
        let applied = apply_pair(&glyph, &pair).expect("match");
        assert_eq!(applied.glyph.to_text(), "1 3 1\n#\n#");
    }

    #[test]
    fn all_wildcard_or_noop_pairs_are_rejected() {
        let empty = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["?"]),
            target: Pattern::from_rows(&["#"]),
        };
        assert!(!empty.can_apply());
        let noop = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["#"]),
            target: Pattern::from_rows(&["?"]),
        };
        assert!(!noop.can_apply());
        let absent_only = ReplacementPair {
            name: "t".into(),
            source: Pattern::from_rows(&["-"]),
            target: Pattern::from_rows(&["#"]),
        };
        assert!(!absent_only.can_apply());
    }
}
