use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RegionalMapping {
    #[serde(default = "default_base")]
    pub base: String,
    #[serde(default)]
    pub variants: BTreeMap<String, BTreeMap<String, String>>,
}

fn default_base() -> String {
    "SC".to_owned()
}

impl Default for RegionalMapping {
    fn default() -> Self {
        Self {
            base: default_base(),
            variants: BTreeMap::new(),
        }
    }
}

impl RegionalMapping {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))?;
        serde_json::from_str(&text).map_err(|err| format!("{}: {err}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        // Keep the generator's region order (TC, HC, J, K) instead of the
        // alphabetical BTreeMap order, so a Z toggle does not rewrite every
        // entry in regional_mapping.json just to reorder its keys.
        let mut out = String::new();
        out.push_str("{\n  \"base\": ");
        out.push_str(&serde_json::to_string(&self.base).map_err(|err| err.to_string())?);
        out.push_str(",\n  \"variants\": {");
        if self.variants.is_empty() {
            out.push_str("}\n}\n");
        } else {
            out.push('\n');
            let entries: Vec<_> = self.variants.iter().collect();
            let region_order = ["TC", "HC", "J", "K"];
            for (index, (codepoint, regions)) in entries.iter().enumerate() {
                out.push_str("    ");
                out.push_str(&serde_json::to_string(codepoint).map_err(|err| err.to_string())?);
                out.push_str(": {\n");
                let mut keys: Vec<&String> = regions.keys().collect();
                keys.sort_by_key(|key| {
                    region_order
                        .iter()
                        .position(|region| *region == key.as_str())
                        .unwrap_or(usize::MAX)
                });
                for (key_index, key) in keys.iter().enumerate() {
                    out.push_str("      ");
                    out.push_str(&serde_json::to_string(key).map_err(|err| err.to_string())?);
                    out.push_str(": ");
                    out.push_str(
                        &serde_json::to_string(&regions[*key]).map_err(|err| err.to_string())?,
                    );
                    if key_index + 1 < keys.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str("    }");
                if index + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str("  }\n}\n");
        }
        fs::write(path, out).map_err(|err| format!("{}: {err}", path.display()))
    }

    pub fn value_for(&self, codepoint: u32, region: &str) -> Option<&str> {
        self.raw_value(codepoint, region)
    }

    pub fn variants_for(&self, codepoint: u32) -> BTreeMap<String, String> {
        self.variants
            .get(&codepoint.to_string())
            .cloned()
            .unwrap_or_default()
    }

    fn raw_value(&self, codepoint: u32, region: &str) -> Option<&str> {
        self.variants
            .get(&codepoint.to_string())
            .and_then(|regions| regions.get(region))
            .map(String::as_str)
    }

    fn target_text(raw: &str) -> &str {
        raw.strip_suffix('-').unwrap_or(raw)
    }

    /// The suffix a region should read at this font height.
    ///
    /// A mapping value ending in '-' is a weak regional difference: it is
    /// ignored for 24px and smaller fonts, but still used by 28px and 36px
    /// fonts. Ignoring it also means the page is not marked as missing.
    pub fn suffix_for(&self, codepoint: u32, region: &str, height: i32) -> Option<&str> {
        if region == self.base {
            return None;
        }
        let raw = self.raw_value(codepoint, region)?;
        let target = Self::target_text(raw);
        if target == self.base {
            return None;
        }
        if raw.ends_with('-') && height <= 24 {
            return None;
        }
        Some(target)
    }

    /// The target suffix of a weak mapping that is ignored at this height.
    /// The glyph is not needed there, but the GUI still marks the cell with
    /// a distinct weak-missing style rather than hiding it completely.
    pub fn weak_suffix_for(&self, codepoint: u32, region: &str, height: i32) -> Option<&str> {
        if region == self.base {
            return None;
        }
        let raw = self.raw_value(codepoint, region)?;
        let target = Self::target_text(raw);
        if target == self.base || !raw.ends_with('-') || height > 24 {
            return None;
        }
        Some(target)
    }

    /// Resolve the effective target through mapping chains, ignoring the
    /// weak-mapping dash. Used only for the Z toggle's group operation.
    fn effective_target(&self, codepoint: u32, region: &str) -> Option<String> {
        let mut current = region.to_owned();
        let mut seen = Vec::new();
        loop {
            if seen.iter().any(|item| item == &current) {
                return Some(current);
            }
            seen.push(current.clone());
            let raw = self.raw_value(codepoint, &current)?;
            let target = Self::target_text(raw);
            if target == self.base || target == current {
                return Some(target.to_owned());
            }
            if self.raw_value(codepoint, target).is_some() {
                current = target.to_owned();
            } else {
                return Some(target.to_owned());
            }
        }
    }

    /// Toggle every region sharing the same effective target between a normal
    /// mapping and its weak form. For example, when TC and HC both target TC,
    /// pressing Z on either one changes both to TC- (or back to TC).
    pub fn toggle_weak(&mut self, codepoint: u32, region: &str) -> Option<String> {
        if region == self.base {
            return None;
        }
        let current_raw = self.raw_value(codepoint, region)?.to_owned();
        let current_target = self.effective_target(codepoint, region)?;
        let make_weak = !current_raw.ends_with('-');
        let new_value = if make_weak {
            format!("{current_target}-")
        } else {
            current_target.clone()
        };

        let key = codepoint.to_string();
        let regions: Vec<String> = self
            .variants
            .get(&key)?
            .keys()
            .filter(|other| {
                self.effective_target(codepoint, other).as_deref() == Some(current_target.as_str())
            })
            .cloned()
            .collect();
        let variants = self.variants.get_mut(&key)?;
        if regions.is_empty() {
            variants.insert(region.to_owned(), new_value.clone());
        } else {
            for other in regions {
                variants.insert(other, new_value.clone());
            }
        }
        Some(new_value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping() -> RegionalMapping {
        let json = r#"{
            "base": "SC",
            "variants": {
                "20013": { "TC": "TC", "HC": "TC", "J": "J", "K": "J" },
                "20154": { "TC": "TC" }
            }
        }"#;
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn weak_mapping_is_ignored_at_24_and_below() {
        let mut m = mapping();
        assert_eq!(m.suffix_for(20013, "TC", 24), Some("TC"));
        assert_eq!(m.toggle_weak(20013, "TC"), Some("TC-".to_owned()));
        assert_eq!(m.suffix_for(20013, "TC", 14), None);
        assert_eq!(m.suffix_for(20013, "TC", 18), None);
        assert_eq!(m.suffix_for(20013, "TC", 24), None);
        assert_eq!(m.suffix_for(20013, "TC", 28), Some("TC"));
        assert_eq!(m.suffix_for(20013, "HC", 24), None);
        assert_eq!(m.suffix_for(20013, "HC", 36), Some("TC"));
        assert_eq!(m.weak_suffix_for(20013, "TC", 24), Some("TC"));
        assert_eq!(m.weak_suffix_for(20013, "TC", 14), Some("TC"));
        assert_eq!(m.weak_suffix_for(20013, "TC", 28), None);
    }

    #[test]
    fn toggle_groups_shared_targets_and_restores() {
        let mut m = mapping();
        assert_eq!(m.toggle_weak(20013, "TC"), Some("TC-".to_owned()));
        assert_eq!(m.variants["20013"]["TC"], "TC-");
        assert_eq!(m.variants["20013"]["HC"], "TC-");
        assert_eq!(m.variants["20013"]["J"], "J");
        assert_eq!(m.toggle_weak(20013, "HC"), Some("TC".to_owned()));
        assert_eq!(m.variants["20013"]["TC"], "TC");
        assert_eq!(m.variants["20013"]["HC"], "TC");
    }
}
