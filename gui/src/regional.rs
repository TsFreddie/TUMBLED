use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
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

    /// The regional glyph file suffix for this codepoint, if this region has a
    /// regional variant. SC and unmapped codepoints return None (use the base).
    pub fn suffix_for(&self, codepoint: u32, region: &str) -> Option<&str> {
        if region == self.base {
            return None;
        }
        match self
            .variants
            .get(&codepoint.to_string())
            .and_then(|regions| regions.get(region))
            .map(String::as_str)
        {
            Some(suffix) if suffix != self.base => Some(suffix),
            _ => None,
        }
    }
}
