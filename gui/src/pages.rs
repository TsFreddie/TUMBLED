use crate::ignore::is_ignored;
use include_dir::{Dir, include_dir};
use std::collections::HashSet;

static PAGES_DIR: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/assets/pages");
static TARGET_PAGES: &str = include_str!("../assets/pages.txt");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum PageCategory {
    All,
    Standards,
    Extra,
    Others,
}

impl PageCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "总页 / All",
            Self::Standards => "标准 / Standards",
            Self::Extra => "扩展 / Extra",
            Self::Others => "其他 / Others",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "standards" => Some(Self::Standards),
            "extra" => Some(Self::Extra),
            "others" => Some(Self::Others),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Page {
    pub category: PageCategory,
    pub title: String,
    pub codepoints: Vec<u32>,
}

pub struct PageCatalog {
    pub pages: Vec<Page>,
}

/// Parse one page with the same ignore rules as combine.ts. Only codepoints in
/// the combine output (assets/pages.txt) are part of the page; the rest are
/// outside the font's coverage and intentionally not shown/editable.
fn parse_page(contents: &str, target: &HashSet<u32>) -> Vec<u32> {
    let mut seen = HashSet::new();
    let mut codepoints = Vec::new();
    for ch in contents.chars() {
        let codepoint = ch as u32;
        if is_ignored(codepoint) || !target.contains(&codepoint) {
            continue;
        }
        if seen.insert(codepoint) {
            codepoints.push(codepoint);
        }
    }
    codepoints
}

fn load_target() -> HashSet<u32> {
    TARGET_PAGES
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .map(|ch| ch as u32)
        .collect()
}

pub fn load_pages() -> PageCatalog {
    let mut pages = Vec::new();
    let target = load_target();

    for dir in PAGES_DIR.dirs() {
        let Some(category) = dir
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(PageCategory::from_name)
        else {
            continue;
        };

        for file in dir.files() {
            if file.path().extension().and_then(|ext| ext.to_str()) != Some("txt") {
                continue;
            }
            let Some(contents) = file.contents_utf8() else {
                continue;
            };
            let title = file
                .path()
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| file.path().to_string_lossy().into_owned());
            pages.push(Page {
                category,
                title,
                codepoints: parse_page(contents, &target),
            });
        }
    }

    // A synthetic all-characters page, deduplicated across every page above.
    // Keep it sorted by codepoint so the combined view is predictable.
    let mut all = Vec::new();
    let mut seen = HashSet::new();
    for page in &pages {
        for &codepoint in &page.codepoints {
            if seen.insert(codepoint) {
                all.push(codepoint);
            }
        }
    }
    all.sort_unstable();
    pages.insert(
        0,
        Page {
            category: PageCategory::All,
            title: "总页".to_owned(),
            codepoints: all,
        },
    );

    pages.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.title.cmp(&b.title))
    });

    PageCatalog { pages }
}
