use crate::model::Glyph;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// One candidate set: e.g. cands/TUMBLED_24/unifont_t-18.0.01/TC/*.txt
#[derive(Clone, Debug)]
pub struct CandidateSet {
    pub source: String,
    pub suffix: String,
    pub glyphs: BTreeMap<u32, Glyph>,
}

#[derive(Clone, Debug, Default)]
pub struct CandidateStore {
    pub sets: Vec<CandidateSet>,
}

impl CandidateStore {
    /// Scan cands/<project>/<source>/<suffix>/<codepoint>.txt.
    /// The candidate tree is deliberately outside fonts/; build tools never
    /// see it and the font preview page does not count it.
    pub fn load(root: &Path, project: &str) -> Self {
        let dir = root.join("cands").join(project);
        let mut sets = Vec::new();
        if !dir.is_dir() {
            return Self::default();
        }

        let Ok(source_entries) = fs::read_dir(&dir) else {
            return Self::default();
        };
        for source_entry in source_entries.flatten() {
            let source_path = source_entry.path();
            if !source_path.is_dir() {
                continue;
            }
            let Some(source) = source_path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Ok(suffix_entries) = fs::read_dir(&source_path) else {
                continue;
            };
            for suffix_entry in suffix_entries.flatten() {
                let suffix_path = suffix_entry.path();
                if !suffix_path.is_dir() {
                    continue;
                }
                let Some(suffix) = suffix_path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let Ok(entries) = fs::read_dir(&suffix_path) else {
                    continue;
                };
                let mut glyphs = BTreeMap::new();
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
                        continue;
                    }
                    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                        continue;
                    };
                    let Ok(codepoint) = stem.parse::<u32>() else {
                        continue;
                    };
                    match Glyph::from_file(&path) {
                        Ok(glyph) => {
                            glyphs.insert(codepoint, glyph);
                        }
                        Err(err) => eprintln!("Skipping candidate {err}"),
                    }
                }
                if !glyphs.is_empty() {
                    sets.push(CandidateSet {
                        source: source.to_owned(),
                        suffix: suffix.to_owned(),
                        glyphs,
                    });
                }
            }
        }

        sets.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.suffix.cmp(&b.suffix))
        });
        Self { sets }
    }

    pub fn find(&self, codepoint: u32, suffix: Option<&str>) -> Vec<(String, Glyph)> {
        let Some(suffix) = suffix else {
            return Vec::new();
        };
        self.sets
            .iter()
            .filter_map(|set| {
                if set.suffix != suffix {
                    return None;
                }
                set.glyphs
                    .get(&codepoint)
                    .map(|glyph| (set.source.clone(), glyph.clone()))
            })
            .collect()
    }

    pub fn source_count(&self) -> usize {
        self.sets.len()
    }
}
