use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyph {
    pub advance: i32,
    pub top: i32,
    pub left: i32,
    pub width: usize,
    pub height: usize,
    pub data: Vec<bool>,
}

impl Glyph {
    pub fn new_blank(advance: i32) -> Self {
        Self {
            advance,
            top: 0,
            left: 0,
            width: 0,
            height: 0,
            data: Vec::new(),
        }
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        Self::from_text(&text)
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let lines: Vec<&str> = text.lines().collect();
        let header = lines.first().ok_or("empty glyph file")?;
        let numbers: Vec<i32> = header
            .trim()
            .split_whitespace()
            .filter_map(|part| part.parse().ok())
            .collect();
        if numbers.len() < 3 {
            return Err(format!("invalid glyph header: {header}"));
        }
        let advance = numbers[0];
        let top = numbers[1];
        let left = numbers[2];
        let rows = &lines[1..];
        let width = rows
            .iter()
            .map(|row| row.chars().count())
            .max()
            .unwrap_or(0);
        let height = rows.len();
        let mut data = vec![false; width * height];
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if ch == '#' {
                    data[y * width + x] = true;
                }
            }
        }
        Ok(Self {
            advance,
            top,
            left,
            width,
            height,
            data,
        })
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{} {} {}", self.advance, self.top, self.left);
        for y in 0..self.height {
            let mut line = String::with_capacity(self.width);
            for x in 0..self.width {
                line.push(if self.data[y * self.width + x] {
                    '#'
                } else {
                    ' '
                });
            }
            out.push('\n');
            out.push_str(line.trim_end());
        }
        // Match the existing glyph files: no trailing newline at EOF.
        out
    }

    pub fn get_pixel(&self, x: i32, y: i32) -> bool {
        let local_x = x - self.left;
        let local_y = y - self.top;
        local_x >= 0
            && local_y >= 0
            && (local_x as usize) < self.width
            && (local_y as usize) < self.height
            && self.data[local_y as usize * self.width + local_x as usize]
    }

    /// Set a pixel in absolute line-box coordinates. Enabling a pixel outside
    /// the current bitmap expands the glyph bitmap (and its top/left offsets).
    pub fn set_pixel(&mut self, x: i32, y: i32, value: bool) {
        if x < 0 || y < 0 {
            return;
        }
        if !value {
            let local_x = x - self.left;
            let local_y = y - self.top;
            if local_x >= 0
                && local_y >= 0
                && (local_x as usize) < self.width
                && (local_y as usize) < self.height
            {
                self.data[local_y as usize * self.width + local_x as usize] = false;
            }
            return;
        }

        if self.get_pixel(x, y) {
            return;
        }

        if self.width == 0 || self.height == 0 {
            self.left = x;
            self.top = y;
            self.width = 1;
            self.height = 1;
            self.data = vec![true];
            return;
        }

        let new_left = self.left.min(x);
        let new_top = self.top.min(y);
        let new_right = (self.left + self.width as i32 - 1).max(x);
        let new_bottom = (self.top + self.height as i32 - 1).max(y);
        let new_width = (new_right - new_left + 1) as usize;
        let new_height = (new_bottom - new_top + 1) as usize;
        let mut new_data = vec![false; new_width * new_height];
        let offset_x = (self.left - new_left) as usize;
        let offset_y = (self.top - new_top) as usize;
        for old_y in 0..self.height {
            for old_x in 0..self.width {
                if self.data[old_y * self.width + old_x] {
                    new_data[(old_y + offset_y) * new_width + old_x + offset_x] = true;
                }
            }
        }
        new_data[(y - new_top) as usize * new_width + (x - new_left) as usize] = true;
        self.left = new_left;
        self.top = new_top;
        self.width = new_width;
        self.height = new_height;
        self.data = new_data;
    }

    /// Crop transparent margins and rewrite top/left so the stored bitmap is
    /// the exact ink bounding box (the PBF builder expects this).
    pub fn normalize(&mut self) {
        let Some((min_x, min_y, max_x, max_y)) = self.ink_bounds() else {
            self.top = 0;
            self.left = 0;
            self.width = 0;
            self.height = 0;
            self.data.clear();
            return;
        };
        let new_width = max_x - min_x + 1;
        let new_height = max_y - min_y + 1;
        if new_width == self.width && new_height == self.height {
            return;
        }
        let mut new_data = vec![false; new_width * new_height];
        for y in 0..new_height {
            for x in 0..new_width {
                new_data[y * new_width + x] = self.data[(y + min_y) * self.width + x + min_x];
            }
        }
        self.left += min_x as i32;
        self.top += min_y as i32;
        self.width = new_width;
        self.height = new_height;
        self.data = new_data;
    }

    fn ink_bounds(&self) -> Option<(usize, usize, usize, usize)> {
        let mut min_x = self.width;
        let mut min_y = self.height;
        let mut max_x = None;
        let mut max_y = None;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.data[y * self.width + x] {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = Some(max_x.map_or(x, |m: usize| m.max(x)));
                    max_y = Some(max_y.map_or(y, |m: usize| m.max(y)));
                }
            }
        }
        Some((min_x, min_y, max_x?, max_y?))
    }
}

#[derive(Clone, Debug)]
pub struct ProjectEntry {
    pub name: String,
    pub dir: PathBuf,
    pub height: i32,
    pub glyph_count: usize,
}

#[derive(Clone, Debug)]
pub struct FontProject {
    pub dir: PathBuf,
    pub name: String,
    pub height: i32,
    pub wildcard_codepoint: u32,
    pub ref_top: i32,
    pub glyphs: BTreeMap<u32, Glyph>,
    /// Glyphs stored as <codepoint>-<region suffix>.txt.
    pub regional_glyphs: BTreeMap<(u32, String), Glyph>,
    pub default_advance: i32,
}

impl FontProject {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let font_json = dir.join("font.json");
        let raw: Value = serde_json::from_str(
            &fs::read_to_string(&font_json)
                .map_err(|err| format!("{}: {err}", font_json.display()))?,
        )
        .map_err(|err| format!("{}: {err}", font_json.display()))?;
        let name = raw
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                dir.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let height = raw.get("height").and_then(Value::as_i64).unwrap_or(16) as i32;
        let wildcard_codepoint = raw
            .get("wildcardCodepoint")
            .and_then(Value::as_u64)
            .unwrap_or(9647) as u32;
        let ref_top = raw
            .get("refTop")
            .or_else(|| raw.get("ref_top"))
            .or_else(|| raw.get("ref top"))
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32;

        let mut glyphs = BTreeMap::new();
        let mut regional_glyphs = BTreeMap::new();
        let glyph_dir = dir.join("glyphs");
        if glyph_dir.is_dir() {
            let entries = fs::read_dir(&glyph_dir)
                .map_err(|err| format!("{}: {err}", glyph_dir.display()))?;
            for entry in entries {
                let entry = entry.map_err(|err| err.to_string())?;
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                let mut parts = stem.splitn(2, '-');
                let Some(codepoint_text) = parts.next() else {
                    continue;
                };
                let Ok(codepoint) = codepoint_text.parse::<u32>() else {
                    continue;
                };
                let suffix = parts.next();
                match Glyph::from_file(&path) {
                    Ok(glyph) => {
                        if let Some(suffix) = suffix {
                            regional_glyphs.insert((codepoint, suffix.to_owned()), glyph);
                        } else {
                            glyphs.insert(codepoint, glyph);
                        }
                    }
                    Err(err) => eprintln!("Skipping {err}"),
                }
            }
        }

        let default_advance = most_common_advance(&glyphs).unwrap_or(height.max(1));
        Ok(Self {
            dir: dir.to_path_buf(),
            name,
            height,
            wildcard_codepoint,
            ref_top,
            glyphs,
            regional_glyphs,
            default_advance,
        })
    }

    pub fn glyph(&self, codepoint: u32) -> Option<&Glyph> {
        self.glyphs.get(&codepoint)
    }

    pub fn regional_glyph(&self, codepoint: u32, suffix: &str) -> Option<&Glyph> {
        self.regional_glyphs.get(&(codepoint, suffix.to_owned()))
    }

    pub fn has_glyph(&self, codepoint: u32) -> bool {
        self.glyphs.contains_key(&codepoint)
    }

    /// Resolve what to show for a region. A missing regional glyph falls back
    /// to the SC glyph for display, and the returned flag marks that the
    /// regional variant itself still needs to be supplied. The suffix comes
    /// from `suffix_for`, which returns None for weak `-` mappings at 24px and
    /// below, so those cells are never marked missing.
    pub fn display_glyph(&self, codepoint: u32, suffix: Option<&str>) -> (Option<&Glyph>, bool) {
        if let Some(suffix) = suffix {
            if let Some(glyph) = self.regional_glyph(codepoint, suffix) {
                (Some(glyph), false)
            } else {
                (self.glyph(codepoint), true)
            }
        } else {
            (self.glyph(codepoint), false)
        }
    }

    /// Whether the selected region has an actual glyph for this codepoint.
    /// Unmapped codepoints fall back to the base glyph and are not regional
    /// gaps; mapped codepoints need a regional file of their own.
    pub fn is_covered(&self, codepoint: u32, suffix: Option<&str>) -> bool {
        if let Some(suffix) = suffix {
            self.regional_glyphs
                .contains_key(&(codepoint, suffix.to_owned()))
        } else {
            self.has_glyph(codepoint)
        }
    }

    pub fn glyph_path(&self, codepoint: u32) -> PathBuf {
        self.dir.join("glyphs").join(format!("{codepoint}.txt"))
    }

    pub fn regional_glyph_path(&self, codepoint: u32, suffix: &str) -> PathBuf {
        self.dir
            .join("glyphs")
            .join(format!("{codepoint}-{suffix}.txt"))
    }

    pub fn save_glyph(
        &mut self,
        codepoint: u32,
        suffix: Option<&str>,
        mut glyph: Glyph,
    ) -> Result<(), String> {
        glyph.normalize();
        let path = match suffix {
            Some(suffix) => self.regional_glyph_path(codepoint, suffix),
            None => self.glyph_path(codepoint),
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        fs::write(&path, glyph.to_text()).map_err(|err| format!("{}: {err}", path.display()))?;
        if let Some(suffix) = suffix {
            self.regional_glyphs
                .insert((codepoint, suffix.to_owned()), glyph);
        } else {
            self.glyphs.insert(codepoint, glyph);
        }
        Ok(())
    }

    pub fn save_ref_top(&self) -> Result<(), String> {
        let path = self.dir.join("font.json");
        let text = fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        let mut raw: Value =
            serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        raw["refTop"] = serde_json::json!(self.ref_top);
        let output = serde_json::to_string_pretty(&raw).map_err(|err| err.to_string())?;
        fs::write(&path, format!("{output}\n")).map_err(|err| format!("{}: {err}", path.display()))
    }
}

fn most_common_advance(glyphs: &BTreeMap<u32, Glyph>) -> Option<i32> {
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for glyph in glyphs.values() {
        if glyph.advance > 0 {
            *counts.entry(glyph.advance).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(advance, _)| advance)
}

pub fn scan_projects(root: &Path) -> Vec<ProjectEntry> {
    let fonts_dir = root.join("fonts");
    let Ok(entries) = fs::read_dir(&fonts_dir) else {
        return Vec::new();
    };
    let mut projects = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || !path.join("font.json").is_file() {
            continue;
        }
        let Some(dir_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !dir_name.starts_with("TUMBLED_") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path.join("font.json")) else {
            continue;
        };
        let Ok(raw_json) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let height = raw_json.get("height").and_then(Value::as_i64).unwrap_or(0) as i32;
        let glyph_count = fs::read_dir(path.join("glyphs"))
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| {
                        let path = entry.path();
                        path.extension().and_then(|ext| ext.to_str()) == Some("txt")
                            && path
                                .file_stem()
                                .and_then(|stem| stem.to_str())
                                .is_some_and(|stem| stem.parse::<u32>().is_ok())
                    })
                    .count()
            })
            .unwrap_or(0);
        projects.push(ProjectEntry {
            name: dir_name.to_owned(),
            dir: path,
            height,
            glyph_count,
        });
    }
    projects.sort_by(|a, b| a.name.cmp(&b.name));
    projects
}

pub fn find_project_root() -> PathBuf {
    if let Ok(root) = std::env::var("TUMBLED_ROOT") {
        return PathBuf::from(root);
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("fonts").is_dir() {
                return ancestor.to_path_buf();
            }
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(parent) = manifest_dir.parent() {
        if parent.join("fonts").is_dir() {
            return parent.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
