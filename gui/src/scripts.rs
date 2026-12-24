use rhai::{AST, Dynamic, Engine, Scope};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptKind {
    Indicate,
}

pub struct ScriptEntry {
    pub name: String,
    pub kind: ScriptKind,
    ast: AST,
}

pub struct ScriptStore {
    engine: Engine,
    entries: Vec<ScriptEntry>,
    cache: RefCell<HashMap<String, bool>>,
}

impl ScriptStore {
    pub fn load(root: &Path) -> Self {
        let mut engine = Engine::new();
        engine.set_max_operations(1_000_000);
        let mut entries = Vec::new();
        let dir = root.join("script");
        if let Ok(read_dir) = fs::read_dir(&dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("rhai") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                // Files may be called foo.indicate.rhai or just foo.rhai.
                let (name, kind) = if let Some(name) = stem.strip_suffix(".indicate") {
                    (name.to_owned(), ScriptKind::Indicate)
                } else {
                    (stem.to_owned(), ScriptKind::Indicate)
                };
                match engine.compile_file(path.clone()) {
                    Ok(ast) => entries.push(ScriptEntry { name, kind, ast }),
                    Err(err) => eprintln!("script {}: {err}", path.display()),
                }
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            engine,
            entries,
            cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn names(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == ScriptKind::Indicate)
            .map(|entry| entry.name.clone())
            .collect()
    }

    /// Run an indicator script for one codepoint.
    ///
    /// The script function is:
    ///   fn indicate(unicode, mapping, text) -> bool
    /// mapping is a Rhai map of region -> target suffix; text is the
    /// self-contained text format of the glyph for the selected region.
    pub fn indicate(
        &self,
        script: &str,
        codepoint: u32,
        mapping: &BTreeMap<String, String>,
        text: &str,
    ) -> bool {
        let key = format!("{script}{codepoint}{mapping:?}{text}");
        if let Some(result) = self.cache.borrow().get(&key) {
            return *result;
        }

        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.name == script && entry.kind == ScriptKind::Indicate)
        else {
            return false;
        };
        let mut mapping_map = rhai::Map::new();
        for (region, target) in mapping {
            mapping_map.insert(region.clone().into(), Dynamic::from(target.clone()));
        }
        let mut scope = Scope::new();
        let result = self
            .engine
            .call_fn::<bool>(
                &mut scope,
                &entry.ast,
                "indicate",
                (codepoint as i64, mapping_map, text.to_owned()),
            )
            .unwrap_or_else(|err| {
                eprintln!("script {script} indicate U+{codepoint:04X}: {err}");
                false
            });
        self.cache.borrow_mut().insert(key, result);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baogai_script_if_present() {
        let root = Path::new("..");
        if !root.join("script/baogai.rhai").exists() {
            return;
        }
        let store = ScriptStore::load(root);
        assert!(store.names().iter().any(|name| name == "baogai"));
        let mapping = BTreeMap::new();
        assert!(store.indicate("baogai", 0x5B81, &mapping, ""));
        assert!(store.indicate("baogai", 0x7A92, &mapping, ""));
        assert!(!store.indicate("baogai", 0x4E00, &mapping, ""));
    }

    #[test]
    fn erdao_script_if_present() {
        let root = Path::new("..");
        if !root.join("script/erdao.rhai").exists() {
            return;
        }
        let store = ScriptStore::load(root);
        let mapping = BTreeMap::new();
        assert!(store.indicate("erdao", 0x9648, &mapping, ""));
        assert!(store.indicate("erdao", 0x90E8, &mapping, ""));
        assert!(store.indicate("erdao", 0x9633, &mapping, ""));
        assert!(!store.indicate("erdao", 0x4E00, &mapping, ""));
    }

    #[test]
    fn shui_and_jiaosi_if_present() {
        let root = Path::new("..");
        if !root.join("script/shui.rhai").exists() {
            return;
        }
        let store = ScriptStore::load(root);
        let mapping = BTreeMap::new();
        assert!(store.indicate("shui", 0x6C5F, &mapping, ""));
        assert!(store.indicate("shui", 0x51B0, &mapping, ""));
        assert!(!store.indicate("shui", 0x4E00, &mapping, ""));
        if root.join("script/jiaosi.rhai").exists() {
            assert!(store.indicate("jiaosi", 0x7EA2, &mapping, ""));
            assert!(store.indicate("jiaosi", 0x7EAA, &mapping, ""));
            assert!(!store.indicate("jiaosi", 0x4E00, &mapping, ""));
        }
        if root.join("script/che.rhai").exists() {
            assert!(store.indicate("che", 0x8F66, &mapping, ""));
            assert!(store.indicate("che", 0x8ECA, &mapping, ""));
            assert!(!store.indicate("che", 0x4E00, &mapping, ""));
        }
    }
}
