mod brush;
mod candidates;
mod git;
mod ignore;
mod model;
mod pages;
mod regional;
mod replacement;
mod scripts;

use brush::Brush;
use candidates::CandidateStore;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use git::{GitCommit, GitFileChange, GitStatusEntry};
use model::{FontProject, Glyph, ProjectEntry, find_project_root, scan_projects};
use pages::{Page, PageCategory, load_pages};
use regional::RegionalMapping;
use replacement::{CellState, Pattern, ReplacementPair, apply_pair, match_count};
use scripts::ScriptStore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

const ACCENT: Color32 = Color32::from_rgb(43, 108, 176);
const GREEN: Color32 = Color32::from_rgb(38, 145, 84);
const ORANGE: Color32 = Color32::from_rgb(196, 124, 28);
const RED: Color32 = Color32::from_rgb(190, 70, 70);
const MUTED: Color32 = Color32::from_rgb(110, 116, 128);
const SCRIPT_MARK: Color32 = Color32::from_rgb(105, 88, 190);
const BOOKMARK: Color32 = Color32::from_rgb(196, 148, 30);
const WEAK_MISSING: Color32 = Color32::from_rgb(122, 143, 160);

#[derive(Default, Serialize, Deserialize)]
struct UiPrefs {
    #[serde(default)]
    show_phantom: bool,
    #[serde(default)]
    replacements: HashMap<String, Vec<ReplacementPair>>,
    #[serde(default)]
    active_replacements: HashMap<String, usize>,
    #[serde(default)]
    bookmarks: HashMap<String, BTreeSet<u32>>,
    #[serde(default)]
    brushes: HashMap<String, Vec<Brush>>,
    #[serde(default)]
    active_brushes: HashMap<String, usize>,
}

#[derive(Clone)]
struct EditorView {
    zoom: f32,
    pan: Vec2,
}

#[derive(Clone, Debug)]
struct LastGlyph {
    project: String,
    page: usize,
    codepoint: u32,
}

impl Default for EditorView {
    fn default() -> Self {
        Self {
            zoom: 20.0,
            pan: Vec2::new(24.0, 24.0),
        }
    }
}

struct TumbledApp {
    root: PathBuf,
    projects: Vec<ProjectEntry>,
    pages: Vec<Page>,
    thumb_scale: u32,
    regional: RegionalMapping,
    region: String,
    phantom_fonts: HashSet<String>,
    show_phantom: bool,
    current: Option<FontProject>,
    candidates: CandidateStore,
    scripts: ScriptStore,
    active_script: Option<String>,
    only_marked: bool,
    script_page_marks: HashMap<(String, String, String, usize), HashSet<u32>>,
    glyph_clipboard: Option<Glyph>,
    editor_views: HashMap<String, EditorView>,
    last_glyph: Option<LastGlyph>,
    goto_input: String,
    replacements: HashMap<String, Vec<ReplacementPair>>,
    active_replacements: HashMap<String, usize>,
    bookmarks: HashMap<String, BTreeSet<u32>>,
    only_bookmarks: bool,
    brushes: HashMap<String, Vec<Brush>>,
    active_brushes: HashMap<String, usize>,
    replacement_dialog: Option<ReplacementDialog>,
    brush_dialog: Option<BrushDialog>,
    batch_confirm: Option<BatchConfirm>,
    git_dialog: Option<GitDialog>,
    git_restore_confirm: Option<GitRestoreConfirm>,
    current_page: usize,
    editor: Option<GlyphEditor>,
    status: String,
}

#[derive(Clone)]
struct HistorySnapshot {
    glyph: Glyph,
    dirty: bool,
}

#[derive(Clone)]
struct EditorSnapshot {
    glyph: Glyph,
    dirty: bool,
    show_grid: bool,
    show_phantom: bool,
    undo_stack: Vec<HistorySnapshot>,
    redo_stack: Vec<HistorySnapshot>,
}

#[derive(Clone, Copy, Debug)]
struct SelectionRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl SelectionRect {
    fn new(x0: usize, y0: usize, x1: usize, y1: usize) -> Self {
        Self {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    fn width(self) -> usize {
        self.x1 - self.x0 + 1
    }

    fn height(self) -> usize {
        self.y1 - self.y0 + 1
    }
}

#[derive(Clone, Debug)]
struct GlyphReference {
    codepoint: u32,
    region: String,
    glyph: Glyph,
    selection: SelectionRect,
    drag_start: Option<(usize, usize)>,
}

impl GlyphReference {
    fn new(codepoint: u32, region: String, glyph: Glyph) -> Self {
        let width = glyph.width.max(1);
        let height = glyph.height.max(1);
        Self {
            codepoint,
            region,
            glyph,
            selection: SelectionRect::new(0, 0, width - 1, height - 1),
            drag_start: None,
        }
    }

    fn select_all(&mut self) {
        self.selection = SelectionRect::new(
            0,
            0,
            self.glyph.width.max(1) - 1,
            self.glyph.height.max(1) - 1,
        );
        self.drag_start = None;
    }

    fn pattern_from_selection(&self) -> Pattern {
        let selected = self.selection;
        let mut pattern = Pattern::new(selected.width(), selected.height());
        for y in 0..selected.height() {
            for x in 0..selected.width() {
                let gx = selected.x0 + x;
                let gy = selected.y0 + y;
                let present = gx < self.glyph.width
                    && gy < self.glyph.height
                    && self.glyph.data[gy * self.glyph.width + gx];
                pattern.set_cell(
                    x,
                    y,
                    if present {
                        CellState::Present
                    } else {
                        CellState::Absent
                    },
                );
            }
        }
        pattern
    }
}

struct ReplacementDialog {
    project: String,
    pairs: Vec<ReplacementPair>,
    selected: usize,
    brush: CellState,
    reference: Option<GlyphReference>,
    dirty: bool,
    needs_save: bool,
}

struct BrushDialog {
    project: String,
    brushes: Vec<Brush>,
    selected: usize,
    name: String,
    reference: GlyphReference,
    dirty: bool,
    needs_save: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct BatchStats {
    glyphs: usize,
    matches: usize,
}

impl BatchStats {
    fn add(&mut self, matches: usize) {
        if matches > 0 {
            self.glyphs += 1;
            self.matches += matches;
        }
    }
}

struct BatchConfirm {
    project: String,
    pair: ReplacementPair,
    base: BatchStats,
    regional: BatchStats,
    include_regional: bool,
}

#[derive(Clone, Debug)]
struct GitScope {
    path: String,
    codepoint: u32,
    suffix: Option<String>,
}

struct GitDialog {
    project: String,
    repo: PathBuf,
    scope: Option<GitScope>,
    path_filter: Option<String>,
    head: git::GitHead,
    status: Vec<GitStatusEntry>,
    commits: Vec<GitCommit>,
    selected_commit: usize,
    changes: Vec<GitFileChange>,
    selected_change: usize,
    current_bytes: Option<Vec<u8>>,
    version_bytes: Option<Vec<u8>>,
    load_error: Option<String>,
}

impl GitDialog {
    fn open(
        project: String,
        repo: PathBuf,
        scope: Option<GitScope>,
        path_filter: Option<String>,
    ) -> Result<Self, String> {
        let head = git::head(&repo)?;
        let mut status = git::status(&repo)?;
        if let Some(filter) = path_filter.as_deref() {
            let prefix = format!("{filter}/");
            status.retain(|entry| {
                entry.path == filter
                    || entry.path.starts_with(&prefix)
                    || entry
                        .original_path
                        .as_deref()
                        .is_some_and(|original| original == filter || original.starts_with(&prefix))
            });
        }
        let commits = git::log(&repo, path_filter.as_deref(), 200)?;
        let mut dialog = Self {
            project,
            repo,
            scope,
            path_filter,
            head,
            status,
            commits,
            selected_commit: 0,
            changes: Vec::new(),
            selected_change: 0,
            current_bytes: None,
            version_bytes: None,
            load_error: None,
        };
        dialog.reload_commit()?;
        Ok(dialog)
    }

    fn selected_commit(&self) -> Option<&GitCommit> {
        self.commits.get(self.selected_commit)
    }

    fn selected_path(&self) -> Option<&str> {
        if let Some(scope) = &self.scope {
            Some(&scope.path)
        } else {
            self.changes
                .get(self.selected_change)
                .map(|change| change.path.as_str())
        }
    }

    fn reload_commit(&mut self) -> Result<(), String> {
        self.changes = if let Some(scope) = &self.scope {
            vec![GitFileChange {
                status: String::new(),
                path: scope.path.clone(),
                original_path: None,
            }]
        } else if let Some(commit) = self.selected_commit() {
            let mut changes = git::changed_files(&self.repo, &commit.hash)?;
            if let Some(filter) = &self.path_filter {
                let prefix = format!("{filter}/");
                changes.retain(|change| {
                    change.path == *filter
                        || change.path.starts_with(&prefix)
                        || change.original_path.as_deref().is_some_and(|original| {
                            original == filter || original.starts_with(&prefix)
                        })
                });
            }
            // Put glyph files first so the project history lands on a bitmap
            // comparison rather than font.json whenever possible.
            changes.sort_by_key(|change| git::parse_glyph_path(&change.path).is_none());
            changes
        } else {
            Vec::new()
        };
        self.selected_change = 0;
        self.load_preview()
    }

    fn load_preview(&mut self) -> Result<(), String> {
        self.current_bytes = None;
        self.version_bytes = None;
        let Some(path) = self.selected_path().map(str::to_owned) else {
            return Ok(());
        };
        self.current_bytes = git::current_file(&self.repo, &path)?;
        if let Some(commit) = self.selected_commit() {
            self.version_bytes = git::file_at(&self.repo, &commit.hash, &path)?;
        }
        Ok(())
    }
}

#[derive(Clone)]
struct GitRestoreRequest {
    project: String,
    rel_path: String,
    short: String,
    bytes: Vec<u8>,
}

struct GitRestoreConfirm {
    project: String,
    project_dir: PathBuf,
    repo: PathBuf,
    rel_path: String,
    commit: String,
    short: String,
    error: Option<String>,
}

struct GlyphEditor {
    codepoint: u32,
    region: String,
    suffix: Option<String>,
    candidate_source: Option<String>,
    glyph: Glyph,
    states: HashMap<Option<String>, EditorSnapshot>,
    zoom: f32,
    pan: Vec2,
    show_grid: bool,
    show_phantom: bool,
    dirty: bool,
    drag_value: Option<bool>,
    last_cell: Option<(i32, i32)>,
    panning: bool,
    brush_mode: bool,
    last_brush_cell: Option<(i32, i32)>,
    undo_stack: Vec<HistorySnapshot>,
    redo_stack: Vec<HistorySnapshot>,
}

impl GlyphEditor {
    fn new(
        codepoint: u32,
        region: String,
        suffix: Option<String>,
        glyph: Glyph,
        show_phantom: bool,
    ) -> Self {
        Self {
            codepoint,
            region,
            suffix,
            glyph,
            states: HashMap::new(),
            candidate_source: None,
            zoom: 20.0,
            pan: Vec2::new(24.0, 24.0),
            show_grid: true,
            show_phantom,
            dirty: false,
            drag_value: None,
            last_cell: None,
            panning: false,
            brush_mode: false,
            last_brush_cell: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            glyph: self.glyph.clone(),
            dirty: self.dirty,
            show_grid: self.show_grid,
            show_phantom: self.show_phantom,
            undo_stack: self.undo_stack.clone(),
            redo_stack: self.redo_stack.clone(),
        }
    }

    fn restore(&mut self, snapshot: EditorSnapshot) {
        self.glyph = snapshot.glyph;
        self.dirty = snapshot.dirty;
        self.show_grid = snapshot.show_grid;
        self.show_phantom = snapshot.show_phantom;
        self.undo_stack = snapshot.undo_stack;
        self.redo_stack = snapshot.redo_stack;
        self.drag_value = None;
        self.last_cell = None;
        self.last_brush_cell = None;
        self.panning = false;
    }

    fn history_snapshot(&self) -> HistorySnapshot {
        HistorySnapshot {
            glyph: self.glyph.clone(),
            dirty: self.dirty,
        }
    }

    /// Record the state before one user edit. Consecutive identical snapshots
    /// are dropped and history is capped so a long drawing session stays small.
    fn push_history(&mut self, snapshot: HistorySnapshot) {
        if self
            .undo_stack
            .last()
            .is_some_and(|last| last.glyph == snapshot.glyph && last.dirty == snapshot.dirty)
        {
            return;
        }
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn record_history(&mut self) {
        let snapshot = self.history_snapshot();
        self.push_history(snapshot);
    }

    fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn undo(&mut self) -> bool {
        let Some(previous) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.history_snapshot());
        self.glyph = previous.glyph;
        self.dirty = previous.dirty;
        self.drag_value = None;
        self.last_cell = None;
        self.last_brush_cell = None;
        self.panning = false;
        true
    }

    fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.history_snapshot());
        self.glyph = next.glyph;
        self.dirty = next.dirty;
        self.drag_value = None;
        self.last_cell = None;
        self.last_brush_cell = None;
        self.panning = false;
        true
    }

    fn save_all_dirty(&mut self, project: &mut FontProject) -> Result<usize, String> {
        let mut saved = 0;
        let suffixes: Vec<Option<String>> = self.states.keys().cloned().collect();
        for suffix in suffixes {
            if let Some(snapshot) = self.states.get_mut(&suffix) {
                if snapshot.dirty {
                    project.save_glyph(
                        self.codepoint,
                        suffix.as_deref(),
                        snapshot.glyph.clone(),
                    )?;
                    snapshot.dirty = false;
                    saved += 1;
                }
            }
        }
        if self.dirty {
            project.save_glyph(self.codepoint, self.suffix.as_deref(), self.glyph.clone())?;
            self.dirty = false;
            saved += 1;
        }
        Ok(saved)
    }

    /// Switch the editing region. Regions sharing the same mapping suffix share
    /// one editor state; other suffixes keep their own unsaved state in memory.
    fn switch_region(
        &mut self,
        new_region: &str,
        project: &FontProject,
        mapping: &RegionalMapping,
    ) {
        let new_suffix = mapping
            .suffix_for(self.codepoint, new_region, project.height)
            .map(str::to_owned);
        if new_suffix == self.suffix {
            self.region = new_region.to_owned();
            return;
        }

        self.candidate_source = None;
        let old = self.snapshot();
        self.states.insert(self.suffix.clone(), old);
        let fallback = new_suffix
            .as_deref()
            .and_then(|suffix| project.regional_glyph(self.codepoint, suffix))
            .or_else(|| project.glyph(self.codepoint))
            .cloned()
            .unwrap_or_else(|| Glyph::new_blank(project.default_advance));

        self.suffix = new_suffix.clone();
        self.region = new_region.to_owned();
        if let Some(snapshot) = self.states.remove(&new_suffix) {
            self.restore(snapshot);
        } else {
            self.glyph = fallback;
            self.dirty = false;
            self.drag_value = None;
            self.last_cell = None;
            self.panning = false;
            self.undo_stack.clear();
            self.redo_stack.clear();
        }
    }
}

impl TumbledApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        let root = find_project_root();
        let projects = scan_projects(&root);
        let catalog = load_pages();
        let pages = catalog.pages;
        let regional =
            RegionalMapping::load(&root.join("regional_mapping.json")).unwrap_or_else(|err| {
                eprintln!("regional_mapping.json: {err}");
                RegionalMapping::default()
            });
        let region = regional.base.clone();
        let phantom_fonts = load_phantom_fonts(&cc.egui_ctx, &root);
        let mut prefs = load_prefs(&root);
        let show_phantom = prefs.show_phantom;
        for pairs in prefs.replacements.values_mut() {
            for pair in pairs {
                pair.sanitize();
            }
        }
        let replacements = prefs.replacements;
        let active_replacements = prefs.active_replacements;
        let bookmarks = prefs.bookmarks;
        for brushes in prefs.brushes.values_mut() {
            for brush in brushes {
                brush.sanitize();
            }
        }
        let brushes = prefs.brushes;
        let active_brushes = prefs.active_brushes;
        let status = if projects.is_empty() {
            format!("在 {} 下没有找到字体项目", root.display())
        } else {
            format!("{} 个字体项目 · {} 个 page", projects.len(), pages.len())
        };
        let scripts = ScriptStore::load(&root);
        Self {
            root,
            projects,
            pages,
            thumb_scale: 2,
            regional,
            region,
            phantom_fonts,
            show_phantom,
            current: None,
            candidates: CandidateStore::default(),
            scripts,
            active_script: None,
            only_marked: false,
            script_page_marks: HashMap::new(),
            glyph_clipboard: None,
            editor_views: HashMap::new(),
            last_glyph: None,
            goto_input: String::new(),
            replacements,
            active_replacements,
            bookmarks,
            only_bookmarks: false,
            brushes,
            active_brushes,
            replacement_dialog: None,
            brush_dialog: None,
            batch_confirm: None,
            git_dialog: None,
            git_restore_confirm: None,
            current_page: 0,
            editor: None,
            status,
        }
    }

    fn open_project(&mut self, entry: &ProjectEntry) {
        match FontProject::load(&entry.dir) {
            Ok(project) => {
                self.candidates = CandidateStore::load(&self.root, &project.name);
                self.status = format!(
                    "已打开 {}：{} 个字形 · {} 组候选",
                    project.name,
                    project.glyphs.len(),
                    self.candidates.source_count()
                );
                self.current = Some(project);
                self.current_page = 0;
                self.only_bookmarks = false;
                self.editor = None;
                self.goto_input.clear();
                self.script_page_marks.clear();
            }
            Err(err) => self.status = format!("打开项目失败：{err}"),
        }
    }

    fn open_glyph(&mut self, codepoint: u32) {
        let region = self.region.clone();
        let Some(project) = &self.current else {
            return;
        };
        let suffix = self
            .regional
            .suffix_for(codepoint, &region, project.height)
            .map(str::to_owned);
        let glyph = suffix
            .as_deref()
            .and_then(|suffix| project.regional_glyph(codepoint, suffix))
            .or_else(|| project.glyph(codepoint))
            .cloned()
            .unwrap_or_else(|| Glyph::new_blank(project.default_advance));
        let view = self
            .editor_views
            .get(&project.name)
            .cloned()
            .unwrap_or_default();
        let mut editor = GlyphEditor::new(codepoint, region, suffix, glyph, self.show_phantom);
        editor.zoom = view.zoom;
        editor.pan = view.pan;
        self.editor = Some(editor);
        self.last_glyph = Some(LastGlyph {
            project: project.name.clone(),
            page: self.current_page,
            codepoint,
        });
    }

    fn page_index_for_codepoint(&self, codepoint: u32) -> Option<usize> {
        if self
            .pages
            .get(self.current_page)
            .is_some_and(|page| page.codepoints.contains(&codepoint))
        {
            return Some(self.current_page);
        }
        self.pages
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, page)| page.codepoints.contains(&codepoint))
            .map(|(index, _)| index)
            .or_else(|| {
                self.pages
                    .iter()
                    .position(|page| page.codepoints.contains(&codepoint))
            })
    }

    /// Switch the editor to another glyph. Unsaved edits are saved first, using
    /// the same rule as leaving the editor; on failure the old editor is kept.
    fn goto_glyph(&mut self, codepoint: u32) -> Result<(), String> {
        if let Some(mut editor) = self.editor.take() {
            let Some(project) = &mut self.current else {
                self.editor = Some(editor);
                return Err("没有打开字体项目".to_owned());
            };
            if let Err(err) = editor.save_all_dirty(project) {
                self.editor = Some(editor);
                return Err(err);
            }
            self.editor_views.insert(
                project.name.clone(),
                EditorView {
                    zoom: editor.zoom,
                    pan: editor.pan,
                },
            );
        }
        if let Some(index) = self.page_index_for_codepoint(codepoint) {
            self.current_page = index;
        }
        self.open_glyph(codepoint);
        Ok(())
    }

    /// Resolve the goto field and open the requested glyph.
    fn submit_goto(&mut self) -> Result<(), String> {
        let query = self.goto_input.trim().to_owned();
        let Some(codepoint) = parse_codepoint_query(&query) else {
            return Err("无法识别跳转目标：请输入字符、U+XXXX 或十进制码位".to_owned());
        };
        let in_pages = self
            .pages
            .iter()
            .any(|page| page.codepoints.contains(&codepoint));
        let has_glyph = self.current.as_ref().is_some_and(|project| {
            project.glyph(codepoint).is_some()
                || project
                    .regional_glyphs
                    .keys()
                    .any(|(cp, _)| *cp == codepoint)
        });
        if !in_pages && !has_glyph {
            return Err(format!(
                "U+{codepoint:04X} {} 不在当前 page set 中",
                char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
            ));
        }
        self.goto_glyph(codepoint)?;
        self.goto_input.clear();
        self.status = format!(
            "跳转到 U+{codepoint:04X} {}",
            char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
        );
        Ok(())
    }

    fn save_ui_prefs(&self) -> Result<(), String> {
        save_prefs(
            &self.root,
            &UiPrefs {
                show_phantom: self.show_phantom,
                replacements: self.replacements.clone(),
                active_replacements: self.active_replacements.clone(),
                bookmarks: self.bookmarks.clone(),
                brushes: self.brushes.clone(),
                active_brushes: self.active_brushes.clone(),
            },
        )
    }

    fn active_pair_index(&self, project: &str, pair_count: usize) -> Option<usize> {
        if pair_count == 0 {
            None
        } else {
            Some(
                self.active_replacements
                    .get(project)
                    .copied()
                    .unwrap_or(0)
                    .min(pair_count - 1),
            )
        }
    }

    fn active_pair(&self, project: &str) -> Option<ReplacementPair> {
        let pairs = self.replacements.get(project)?;
        let index = self.active_pair_index(project, pairs.len())?;
        pairs.get(index).cloned()
    }

    fn active_brush_index(&self, project: &str, brush_count: usize) -> Option<usize> {
        if brush_count == 0 {
            None
        } else {
            Some(
                self.active_brushes
                    .get(project)
                    .copied()
                    .unwrap_or(0)
                    .min(brush_count - 1),
            )
        }
    }

    fn open_replacement_dialog(&mut self, project: &str, reference: Option<GlyphReference>) {
        let mut pairs = self.replacements.get(project).cloned().unwrap_or_default();
        let mut selected = self.active_pair_index(project, pairs.len()).unwrap_or(0);
        let mut dirty = false;
        if reference.is_some() && pairs.is_empty() {
            pairs.push(ReplacementPair::new(next_pair_name(&pairs)));
            selected = 0;
            dirty = true;
        }
        self.replacement_dialog = Some(ReplacementDialog {
            project: project.to_owned(),
            pairs,
            selected,
            brush: CellState::Present,
            reference,
            dirty,
            needs_save: false,
        });
    }

    fn open_brush_dialog(&mut self) {
        let Some(project) = self.current.as_ref() else {
            return;
        };
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let brushes = self.brushes.get(&project.name).cloned().unwrap_or_default();
        let selected = self
            .active_brush_index(&project.name, brushes.len())
            .unwrap_or(0);
        let name = brushes
            .get(selected)
            .map(|brush| brush.name.clone())
            .unwrap_or_else(|| next_brush_name(&brushes));
        let reference = GlyphReference::new(
            editor.codepoint,
            editor.region.clone(),
            editor.glyph.clone(),
        );
        self.brush_dialog = Some(BrushDialog {
            project: project.name.clone(),
            brushes,
            selected,
            name,
            reference,
            dirty: false,
            needs_save: false,
        });
    }

    fn open_batch_confirm(&mut self, project: &str) {
        let Some(pair) = self.active_pair(project) else {
            self.status = "没有可用的替换对".to_owned();
            return;
        };
        let Some(project_data) = self.current.as_ref() else {
            return;
        };
        let base = batch_stats(project_data.glyphs.values(), &pair);
        let regional = batch_stats(project_data.regional_glyphs.values(), &pair);
        self.batch_confirm = Some(BatchConfirm {
            project: project.to_owned(),
            pair,
            base,
            regional,
            include_regional: true,
        });
    }

    fn open_project_git_dialog(&mut self) {
        let Some(project) = self.current.as_ref() else {
            return;
        };
        let project_name = project.name.clone();
        let result = git::discover(&project.dir).and_then(|repo| {
            let path_filter = git::relative_path(&repo, &project.dir)?;
            GitDialog::open(project_name, repo, None, Some(path_filter))
        });
        match result {
            Ok(dialog) => {
                self.status = "已打开 Git 历史".to_owned();
                self.git_dialog = Some(dialog);
            }
            Err(err) => self.status = format!("打开 Git 历史失败：{err}"),
        }
    }

    fn open_editor_git_dialog(&mut self) {
        let Some(project) = self.current.as_ref() else {
            return;
        };
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let path = match editor.suffix.as_deref() {
            Some(suffix) => project.regional_glyph_path(editor.codepoint, suffix),
            None => project.glyph_path(editor.codepoint),
        };
        let result = git::discover(&project.dir).and_then(|repo| {
            let rel_path = git::relative_path(&repo, &path)?;
            let filter = rel_path.clone();
            let scope = GitScope {
                path: rel_path,
                codepoint: editor.codepoint,
                suffix: editor.suffix.clone(),
            };
            GitDialog::open(project.name.clone(), repo, Some(scope), Some(filter))
        });
        match result {
            Ok(dialog) => {
                self.status = format!("已打开 U+{:04X} 的 Git 历史", editor.codepoint);
                self.git_dialog = Some(dialog);
            }
            Err(err) => self.status = format!("打开 Git 历史失败：{err}"),
        }
    }

    fn region_for_glyph_suffix(&self, codepoint: u32, suffix: &str, height: i32) -> String {
        for region in ["SC", "TC", "HC", "J", "K"] {
            if self
                .regional
                .suffix_for(codepoint, region, height)
                .is_some_and(|value| value == suffix)
            {
                return region.to_owned();
            }
        }
        suffix.to_owned()
    }

    fn restore_git_to_editor(&mut self, request: &GitRestoreRequest) -> Result<(), String> {
        let Some(project) = self.current.as_ref() else {
            return Err("没有打开的字体项目".to_owned());
        };
        if project.name != request.project {
            return Err("当前字体项目已经切换".to_owned());
        }
        let project_name = project.name.clone();
        let project_height = project.height;
        let info = git::parse_glyph_path(&request.rel_path)
            .ok_or_else(|| format!("不是字形文件：{}", request.rel_path))?;
        let text = std::str::from_utf8(&request.bytes)
            .map_err(|err| format!("历史字形不是 UTF-8：{err}"))?;
        let glyph = Glyph::from_text(text)?;
        let had_editor = self.editor.is_some();

        if let Some(editor) = self.editor.as_mut() {
            if editor.codepoint != info.codepoint || editor.suffix != info.suffix {
                return Err("当前编辑器打开的是另一个字形".to_owned());
            }
            editor.record_history();
            editor.glyph = glyph.clone();
            editor.dirty = true;
        } else {
            let region = match info.suffix.as_deref() {
                None => self.regional.base.clone(),
                Some(suffix) => {
                    self.region_for_glyph_suffix(info.codepoint, suffix, project_height)
                }
            };
            let mut editor = GlyphEditor::new(
                info.codepoint,
                region,
                info.suffix.clone(),
                glyph,
                self.show_phantom,
            );
            editor.dirty = true;
            self.editor = Some(editor);
            if let Some((index, _)) = self
                .pages
                .iter()
                .enumerate()
                .find(|(_, page)| page.codepoints.contains(&info.codepoint))
            {
                self.current_page = index;
            }
        }
        self.last_glyph = Some(LastGlyph {
            project: project_name,
            page: self.current_page,
            codepoint: info.codepoint,
        });
        self.status = if had_editor {
            format!(
                "已将 {} 的 {} 版本载入编辑器（Ctrl+Z 可撤销；保存或关闭时写入）",
                request.rel_path, request.short
            )
        } else {
            format!(
                "已用 {} 的 {} 版本打开编辑器（保存或关闭时写入）",
                request.rel_path, request.short
            )
        };
        Ok(())
    }

    fn restore_git_to_disk(&mut self, request: &GitRestoreConfirm) -> Result<(), String> {
        if self.editor.is_some() {
            return Err("请先返回字体页面，再直接恢复文件".to_owned());
        }
        let bytes = git::file_at(&request.repo, &request.commit, &request.rel_path)?
            .ok_or_else(|| format!("{} 在 {} 中不存在", request.rel_path, request.short))?;
        git::restore_file(&request.repo, &request.rel_path, &bytes)?;
        if self
            .current
            .as_ref()
            .is_some_and(|project| project.name == request.project)
        {
            let reloaded = FontProject::load(&request.project_dir)?;
            self.current = Some(reloaded);
            self.projects = scan_projects(&self.root);
        }
        if request.rel_path == "regional_mapping.json" {
            self.regional = RegionalMapping::load(&self.root.join("regional_mapping.json"))
                .unwrap_or_else(|err| {
                    eprintln!("regional_mapping.json: {err}");
                    RegionalMapping::default()
                });
        }
        self.script_page_marks.clear();
        self.status = format!(
            "已恢复 {} 到 {} 版本（工作区）",
            request.rel_path, request.short
        );
        Ok(())
    }

    fn page_coverage(&self, project: &FontProject, page: &Page) -> usize {
        page.codepoints
            .iter()
            .filter(|codepoint| {
                let suffix = self
                    .regional
                    .suffix_for(**codepoint, &self.region, project.height);
                project.is_covered(**codepoint, suffix)
            })
            .count()
    }

    fn apply_cli(&mut self) {
        let args: Vec<String> = std::env::args().collect();
        if let Some(index) = args.iter().position(|arg| arg == "--project") {
            if let Some(name) = args.get(index + 1) {
                if let Some(entry) = self
                    .projects
                    .iter()
                    .find(|entry| &entry.name == name)
                    .cloned()
                {
                    self.open_project(&entry);
                }
            }
        }
        if let Some(index) = args.iter().position(|arg| arg == "--page") {
            if let Some(value) = args.get(index + 1) {
                if let Ok(page) = value.parse::<usize>() {
                    self.current_page = page;
                }
            }
        }
        if let Some(index) = args.iter().position(|arg| arg == "--region") {
            if let Some(value) = args.get(index + 1) {
                if ["SC", "TC", "HC", "J", "K"].contains(&value.as_str()) {
                    self.region = value.clone();
                }
            }
        }
        if let Some(index) = args.iter().position(|arg| arg == "--script") {
            if let Some(value) = args.get(index + 1) {
                if self.scripts.names().iter().any(|name| name == value) {
                    self.active_script = Some(value.clone());
                }
            }
        }
        if args.iter().any(|arg| arg == "--only-marked") {
            self.only_marked = true;
        }
        if let Some(index) = args.iter().position(|arg| arg == "--glyph") {
            if let Some(value) = args.get(index + 1) {
                if let Ok(codepoint) = value.parse::<u32>() {
                    self.open_glyph(codepoint);
                }
            }
        }
        if args.iter().any(|arg| arg == "--phantom") {
            self.show_phantom = true;
            let _ = self.save_ui_prefs();
            if let Some(editor) = &mut self.editor {
                editor.show_phantom = true;
            }
        }
    }

    fn draw_home(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(24.0);
                    ui.label(
                        RichText::new("TUMBLED")
                            .monospace()
                            .color(ACCENT)
                            .size(15.0),
                    );
                    ui.heading("Bitmap Font Editor");
                    ui.label(
                        RichText::new("选择字体项目开始编辑点阵字形。")
                            .size(16.0)
                            .color(MUTED),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("项目根目录：{}", self.root.display()))
                            .monospace()
                            .size(11.0)
                            .color(MUTED),
                    );
                    ui.add_space(22.0);

                    let mut open: Option<ProjectEntry> = None;
                    if self.projects.is_empty() {
                        ui.group(|ui| {
                            ui.label("没有找到 fonts/TUMBLED_* 字体项目。");
                            if ui.button("重新扫描").clicked() {
                                self.projects = scan_projects(&self.root);
                                self.status = format!("扫描到 {} 个字体项目", self.projects.len());
                            }
                        });
                    } else {
                        egui::Grid::new("project_grid")
                            .num_columns(3)
                            .spacing([14.0, 14.0])
                            .show(ui, |ui| {
                                for (index, project) in self.projects.iter().enumerate() {
                                    let frame = egui::Frame::group(ui.style()).fill(Color32::WHITE);
                                    frame.show(ui, |ui| {
                                        ui.set_width(270.0);
                                        ui.add_space(4.0);
                                        ui.heading(&project.name);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} px  ·  {} glyphs",
                                                project.height, project.glyph_count
                                            ))
                                            .color(MUTED),
                                        );
                                        ui.add_space(8.0);
                                        if ui
                                            .add_sized(
                                                [ui.available_width(), 30.0],
                                                egui::Button::new(
                                                    RichText::new("打开项目").strong(),
                                                )
                                                .fill(ACCENT),
                                            )
                                            .clicked()
                                        {
                                            open = Some(project.clone());
                                        }
                                        ui.add_space(2.0);
                                    });
                                    if (index + 1) % 3 == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    }

                    if let Some(project) = open {
                        self.open_project(&project);
                    }

                    ui.add_space(24.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "Pages: {} 个（来自 PebbleFontTool/data/pages）",
                            self.pages.len()
                        ))
                        .small()
                        .color(MUTED),
                    );
                    ui.label(RichText::new(&self.status).small().color(MUTED));
                });
        });
    }

    fn draw_project(&mut self, ui: &mut egui::Ui) {
        let mut go_home = false;
        let mut select_page: Option<usize> = None;
        let mut ref_message: Option<String> = None;
        let mut new_region: Option<String> = None;
        let modal_open = self.replacement_dialog.is_some()
            || self.batch_confirm.is_some()
            || self.brush_dialog.is_some()
            || self.git_dialog.is_some()
            || self.git_restore_confirm.is_some();
        let region_key = if modal_open || ui.ctx().egui_wants_keyboard_input() {
            None
        } else {
            ui.input(|i| {
                [
                    (egui::Key::Num1, "SC"),
                    (egui::Key::Num2, "TC"),
                    (egui::Key::Num3, "HC"),
                    (egui::Key::Num4, "J"),
                    (egui::Key::Num5, "K"),
                ]
                .into_iter()
                .find_map(|(key, region)| i.key_pressed(key).then_some(region))
            })
        };
        if let Some(region) = region_key {
            self.region = region.to_owned();
        }
        let current_region = self.region.clone();
        let script_names = self.scripts.names();
        let mut selected_script = self.active_script.clone();
        let mut only_marked = self.only_marked;
        let project_name = self
            .current
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_default();
        let replacement_pairs = self
            .replacements
            .get(&project_name)
            .cloned()
            .unwrap_or_default();
        let mut selected_replacement = self
            .active_pair_index(&project_name, replacement_pairs.len())
            .unwrap_or(0);
        let previous_replacement = selected_replacement;
        let mut open_replacements = false;
        let mut request_batch = false;
        let mut open_git = false;
        let mut goto_input = self.goto_input.clone();
        let mut goto_submit = false;
        let goto_shortcut = !modal_open
            && ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::G));

        if let Some(project) = &mut self.current {
            egui::Panel::top("project_header").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("← 字体列表").clicked() {
                        go_home = true;
                    }
                    ui.separator();
                    ui.heading(&project.name);
                    ui.label(RichText::new(format!("{} px", project.height)).color(MUTED));
                    ui.label(
                        RichText::new(format!("{} glyphs", project.glyphs.len())).color(MUTED),
                    );
                    ui.label(
                        RichText::new(format!("wildcard U+{:04X}", project.wildcard_codepoint))
                            .color(MUTED),
                    );
                    ui.separator();
                    ui.label("Ref top");
                    let response = ui.add(
                        egui::DragValue::new(&mut project.ref_top)
                            .speed(1.0)
                            .range(-32..=project.height * 3),
                    );
                    if response.changed() {
                        ref_message = Some(match project.save_ref_top() {
                            Ok(()) => format!("refTop = {}，已保存到 font.json", project.ref_top),
                            Err(err) => format!("保存 refTop 失败：{err}"),
                        });
                    }
                    ui.separator();
                    ui.label("Region");
                    for region in ["SC", "TC", "HC", "J", "K"] {
                        if ui
                            .selectable_label(current_region == region, region)
                            .clicked()
                        {
                            new_region = Some(region.to_owned());
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("跳转");
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut goto_input)
                            .hint_text("字符 / U+4E00 / 20013")
                            .desired_width(160.0),
                    );
                    if goto_shortcut {
                        response.request_focus();
                    }
                    if response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        goto_submit = true;
                    }
                    if ui.button("Go").clicked() {
                        goto_submit = true;
                    }
                    ui.label(
                        RichText::new("Ctrl+G · 输入字符或码位")
                            .small()
                            .color(MUTED),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("标记脚本");
                    if ui
                        .selectable_label(selected_script.is_none(), "无")
                        .clicked()
                    {
                        selected_script = None;
                    }
                    for name in &script_names {
                        if ui
                            .selectable_label(
                                selected_script.as_deref() == Some(name.as_str()),
                                name,
                            )
                            .clicked()
                        {
                            selected_script = Some(name.clone());
                        }
                    }
                    if script_names.is_empty() {
                        ui.label(RichText::new("（script/ 下没有脚本）").small().color(MUTED));
                    } else if selected_script.is_some() {
                        ui.checkbox(&mut only_marked, "只看标记");
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("替换对");
                    if replacement_pairs.is_empty() {
                        ui.label(RichText::new("（无）").small().color(MUTED));
                    } else {
                        egui::ComboBox::from_id_salt("active_replacement_pair")
                            .selected_text(replacement_pairs[selected_replacement].display_name())
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                for (index, pair) in replacement_pairs.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut selected_replacement,
                                        index,
                                        pair.display_name(),
                                    );
                                }
                            });
                    }
                    if ui.button("编辑替换对…").clicked() {
                        open_replacements = true;
                    }
                    if ui
                        .add_enabled(
                            !replacement_pairs.is_empty(),
                            egui::Button::new("对全部替换…"),
                        )
                        .clicked()
                    {
                        request_batch = true;
                    }
                    ui.label(
                        RichText::new("编辑器中按 T 应用到当前字形")
                            .small()
                            .color(MUTED),
                    );
                    ui.separator();
                    if ui
                        .button("Git 历史…")
                        .on_hover_text("查看工作区状态、提交历史，并恢复历史版本")
                        .clicked()
                    {
                        open_git = true;
                    }
                });
                ui.add_space(4.0);
            });
        }

        if let Some(region) = new_region {
            self.region = region;
        }
        self.active_script = selected_script;
        self.only_marked = self.active_script.is_some() && only_marked;
        if !replacement_pairs.is_empty() && selected_replacement != previous_replacement {
            self.active_replacements
                .insert(project_name.clone(), selected_replacement);
            if let Err(err) = self.save_ui_prefs() {
                self.status = format!("保存用户设置失败：{err}");
            }
        }
        if open_replacements {
            self.open_replacement_dialog(&project_name, None);
        }
        if request_batch {
            self.open_batch_confirm(&project_name);
        }
        if open_git {
            self.open_project_git_dialog();
        }

        if let Some(project) = &self.current {
            egui::Panel::left("page_list")
                .default_size(340.0)
                .min_size(260.0)
                .resizable(true)
                .show(ui, |ui| {
                    ui.add_space(8.0);
                    ui.heading("Pages");
                    ui.label(
                        RichText::new("每个 page 显示字体覆盖 (exists / total)")
                            .small()
                            .color(MUTED),
                    );
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut last_category: Option<PageCategory> = None;
                            for (index, page) in self.pages.iter().enumerate() {
                                if last_category != Some(page.category) {
                                    if last_category.is_some() {
                                        ui.add_space(10.0);
                                    }
                                    ui.label(
                                        RichText::new(page.category.label()).strong().color(ACCENT),
                                    );
                                    last_category = Some(page.category);
                                }
                                let covered = self.page_coverage(project, page);
                                let total = page.codepoints.len();
                                let color = coverage_color(covered, total);
                                let label = format!("{}   ({}/{})", page.title, covered, total);
                                let selected = index == self.current_page;
                                let response = ui.add_sized(
                                    [ui.available_width(), 28.0],
                                    egui::Button::selectable(
                                        selected,
                                        RichText::new(label).color(color),
                                    ),
                                );
                                if response.clicked() {
                                    select_page = Some(index);
                                }
                            }
                        });
                });
        }

        egui::Panel::bottom("project_status").show(ui, |ui| {
            ui.label(RichText::new(&self.status).small().color(MUTED));
        });

        egui::CentralPanel::default().show(ui, |ui| {
            self.draw_page(ui);
        });

        if let Some(message) = ref_message {
            self.status = message;
        }
        if let Some(index) = select_page {
            self.current_page = index;
        }
        self.goto_input = goto_input;
        if go_home {
            self.current = None;
            self.current_page = 0;
            self.editor = None;
        } else if goto_submit && let Err(err) = self.submit_goto() {
            self.status = err;
        }
    }

    fn draw_page(&mut self, ui: &mut egui::Ui) {
        let mut thumb_scale = self.thumb_scale;
        let Some(project) = &self.current else {
            return;
        };
        let Some(page) = self.pages.get(self.current_page) else {
            ui.label("没有 page");
            return;
        };
        let covered = self.page_coverage(project, page);
        let total = page.codepoints.len();
        let bookmarks = self
            .bookmarks
            .get(&project.name)
            .cloned()
            .unwrap_or_default();
        let page_bookmark_count = page
            .codepoints
            .iter()
            .filter(|codepoint| bookmarks.contains(codepoint))
            .count();
        let mut only_bookmarks = self.only_bookmarks;
        let script_for_page = self.active_script.clone();
        let mut visible_codepoints = page.codepoints.clone();
        if self.only_marked {
            if let Some(script) = script_for_page.as_deref() {
                let cache_key = (
                    project.name.clone(),
                    script.to_owned(),
                    self.region.clone(),
                    self.current_page,
                );
                let marks = if let Some(marks) = self.script_page_marks.get(&cache_key) {
                    marks.clone()
                } else {
                    let marks: HashSet<u32> = page
                        .codepoints
                        .iter()
                        .copied()
                        .filter(|codepoint| {
                            script_marked(
                                project,
                                &self.regional,
                                &self.scripts,
                                *codepoint,
                                script,
                                &self.region,
                            )
                        })
                        .collect();
                    self.script_page_marks.insert(cache_key, marks.clone());
                    marks
                };
                visible_codepoints = page
                    .codepoints
                    .iter()
                    .copied()
                    .filter(|codepoint| marks.contains(codepoint))
                    .collect();
            }
        }
        if only_bookmarks {
            visible_codepoints.retain(|codepoint| bookmarks.contains(codepoint));
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.heading(&page.title);
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("{covered}/{total}"))
                    .size(20.0)
                    .strong()
                    .color(coverage_color(covered, total)),
            );
            ui.label(RichText::new(page.category.label()).small().color(MUTED));
            ui.label(
                RichText::new(format!("Region {}", self.region))
                    .strong()
                    .color(ACCENT),
            );
            if let Some(script) = self.active_script.as_deref() {
                ui.label(
                    RichText::new(format!("Script {script}"))
                        .small()
                        .color(SCRIPT_MARK),
                );
            }
            if self.only_marked && script_for_page.is_some() {
                ui.label(
                    RichText::new(format!("标记 {}/{}", visible_codepoints.len(), total))
                        .small()
                        .color(SCRIPT_MARK),
                );
            }
            ui.checkbox(
                &mut only_bookmarks,
                format!("只看书签 ({page_bookmark_count})"),
            );
            if only_bookmarks {
                ui.label(
                    RichText::new(format!("书签 {}/{}", visible_codepoints.len(), total))
                        .small()
                        .color(ACCENT),
                );
            }
            ui.separator();
            ui.label(RichText::new("缩略图").small().color(MUTED));
            if ui.button("−").clicked() {
                thumb_scale = thumb_scale.saturating_sub(1).max(1);
            }
            ui.label(
                RichText::new(format!("{thumb_scale}x"))
                    .small()
                    .color(MUTED),
            );
            if ui.button("+").clicked() {
                thumb_scale = (thumb_scale + 1).min(8);
            }
        });
        self.only_bookmarks = only_bookmarks;
        ui.label(
            RichText::new(format!(
                "U+{:04X} 起 · 点击任意字符进入点阵编辑器",
                visible_codepoints.first().copied().unwrap_or(0)
            ))
            .small()
            .color(MUTED),
        );
        ui.add_space(6.0);
        ui.separator();

        if page.codepoints.is_empty() {
            ui.label("这个 page 没有字符。");
            return;
        }
        if self.only_marked && script_for_page.is_some() && visible_codepoints.is_empty() {
            ui.label("当前脚本没有标记任何字符。");
            return;
        }
        if only_bookmarks && visible_codepoints.is_empty() {
            ui.label("当前 page 没有书签。");
            return;
        }

        let ppp = ui.ctx().pixels_per_point();
        let thumb_scale_f = thumb_scale as f32;
        let logical_h = (project.height + project.height / 2) as f32;
        // Keep the thumbnail cell and its padding in physical pixels; egui
        // coordinates are logical points and must be divided by the display
        // scale factor (e.g. 1.7 on a 170% monitor).
        let cell = ((logical_h * thumb_scale_f + 12.0) / ppp).max(30.0 / ppp);
        let gap = 6.0 / ppp;
        let available = ui.available_width().max(cell + gap);
        let columns = (((available + gap) / (cell + gap)).floor() as usize).max(1);
        let rows = visible_codepoints.len().div_ceil(columns);
        let last_codepoint = self
            .last_glyph
            .as_ref()
            .filter(|last| last.project == project.name && last.page == self.current_page)
            .map(|last| last.codepoint);
        let mut open: Option<u32> = None;
        let scripts = &self.scripts;
        let regional = &self.regional;
        let active_script = self.active_script.clone();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, cell + gap, rows, |ui, row_range| {
                ui.spacing_mut().item_spacing.x = gap;
                for row in row_range {
                    ui.horizontal(|ui| {
                        for column in 0..columns {
                            let index = row * columns + column;
                            let Some(&codepoint) = visible_codepoints.get(index) else {
                                break;
                            };
                            let suffix =
                                self.regional
                                    .suffix_for(codepoint, &self.region, project.height);
                            let (glyph, regional_missing) =
                                project.display_glyph(codepoint, suffix);
                            let weak_missing = suffix.is_none()
                                && self
                                    .regional
                                    .weak_suffix_for(codepoint, &self.region, project.height)
                                    .is_some_and(|target| {
                                        project.regional_glyph(codepoint, target).is_none()
                                    });
                            let marked = if let Some(script) = active_script.as_deref() {
                                script_marked(
                                    project,
                                    regional,
                                    scripts,
                                    codepoint,
                                    script,
                                    &self.region,
                                )
                            } else {
                                false
                            };
                            let bookmarked = bookmarks.contains(&codepoint);
                            let response = draw_char_cell(
                                ui,
                                project,
                                codepoint,
                                glyph,
                                regional_missing,
                                weak_missing,
                                marked,
                                last_codepoint == Some(codepoint),
                                bookmarked,
                                cell,
                                thumb_scale_f,
                            );
                            if response.clicked() {
                                open = Some(codepoint);
                            }
                        }
                    });
                }
            });

        self.thumb_scale = thumb_scale;
        if let Some(codepoint) = open {
            self.open_glyph(codepoint);
        }
    }

    fn draw_editor(&mut self, ui: &mut egui::Ui) {
        let Some(mut editor) = self.editor.take() else {
            return;
        };
        let project_name = self
            .current
            .as_ref()
            .map(|project| project.name.clone())
            .unwrap_or_default();
        let replacement_pairs = self
            .replacements
            .get(&project_name)
            .cloned()
            .unwrap_or_default();
        let mut selected_replacement = self
            .active_pair_index(&project_name, replacement_pairs.len())
            .unwrap_or(0);
        let initial_replacement = selected_replacement;
        let mut active_replacement = replacement_pairs.get(selected_replacement).cloned();
        let brush_list = self.brushes.get(&project_name).cloned().unwrap_or_default();
        let mut selected_brush = self
            .active_brush_index(&project_name, brush_list.len())
            .unwrap_or(0);
        let initial_brush = selected_brush;
        let mut open_brush_editor = false;
        let mut open_pair_editor = false;
        let mut open_git = false;
        let mut bookmark_toggle = false;
        let bookmarked = self
            .bookmarks
            .get(&project_name)
            .is_some_and(|set| set.contains(&editor.codepoint));
        let modal_open = self.replacement_dialog.is_some()
            || self.batch_confirm.is_some()
            || self.brush_dialog.is_some()
            || self.git_dialog.is_some()
            || self.git_restore_confirm.is_some();
        let mut goto_input = self.goto_input.clone();
        let mut goto_submit = false;
        let goto_shortcut = !modal_open
            && ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::G));
        let Some(project) = self.current.as_mut() else {
            self.editor = Some(editor);
            return;
        };

        let mut close = false;
        let mut save = false;
        let mut ref_message: Option<String> = None;
        let mut phantom_changed = false;
        let mut prefs_dirty = false;
        let mut switch_region: Option<String> = None;
        let region_key = if modal_open || ui.ctx().egui_wants_keyboard_input() {
            None
        } else {
            ui.input(|i| {
                [
                    (egui::Key::Num1, "SC"),
                    (egui::Key::Num2, "TC"),
                    (egui::Key::Num3, "HC"),
                    (egui::Key::Num4, "J"),
                    (egui::Key::Num5, "K"),
                ]
                .into_iter()
                .find_map(|(key, region)| i.key_pressed(key).then_some(region))
            })
        };
        if let Some(region) = region_key {
            switch_region = Some(region.to_owned());
        }
        if let Some(region) = switch_region.take() {
            editor.switch_region(&region, project, &self.regional);
            self.region = editor.region.clone();
        }
        let mut editor_region = editor.region.clone();
        let mut phantom_available = self.phantom_fonts.contains(&editor_region);
        let mut candidate_options = self
            .candidates
            .find(editor.codepoint, editor.suffix.as_deref());
        if candidate_options.is_empty() {
            editor.candidate_source = None;
        } else if !candidate_options
            .iter()
            .any(|(source, _)| editor.candidate_source.as_deref() == Some(source.as_str()))
        {
            editor.candidate_source = Some(candidate_options[0].0.clone());
        }

        egui::Panel::top("editor_header").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("← 返回页面").clicked() {
                    close = true;
                }
                ui.separator();
                ui.heading(format!(
                    "U+{:04X}  {}",
                    editor.codepoint,
                    char::from_u32(editor.codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
                ));
                ui.label(RichText::new(&project.name).color(MUTED));
                ui.label(RichText::new(format!("Region {}", editor.region)).color(ACCENT));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            editor.dirty,
                            egui::Button::new(RichText::new("保存字形 (Ctrl+S)").strong())
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui
                        .button("Git 历史…")
                        .on_hover_text("查看当前字形的提交历史，并恢复历史版本")
                        .clicked()
                    {
                        open_git = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label("跳转");
                let response = ui.add(
                    egui::TextEdit::singleline(&mut goto_input)
                        .hint_text("字符 / U+4E00 / 20013")
                        .desired_width(160.0),
                );
                if goto_shortcut {
                    response.request_focus();
                }
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    goto_submit = true;
                }
                if ui.button("Go").clicked() {
                    goto_submit = true;
                }
                ui.label(
                    RichText::new("Ctrl+G · 输入字符或码位")
                        .small()
                        .color(MUTED),
                );
            });
            ui.label(
                RichText::new(format!(
                    "保存文件：fonts/{}/glyphs/{}",
                    project.name,
                    glyph_save_file(&editor)
                ))
                .monospace()
                .small()
                .color(MUTED),
            );
            ui.add_space(4.0);
        });

        egui::Panel::bottom("editor_status").show(ui, |ui| {
            ui.label(RichText::new(&self.status).small().color(MUTED));
        });

        egui::Panel::right("editor_controls")
            .default_size(310.0)
            .min_size(300.0)
            .max_size(380.0)
            .resizable(false)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        ui.heading("Glyph");
                        ui.horizontal(|ui| {
                            ui.label("Region 1-5");
                            for region in ["SC", "TC", "HC", "J", "K"] {
                                if ui
                                    .selectable_label(editor.region == region, region)
                                    .clicked()
                                {
                                    switch_region = Some(region.to_owned());
                                }
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {}×{}",
                                char::from_u32(editor.codepoint)
                                    .unwrap_or(char::REPLACEMENT_CHARACTER),
                                editor.glyph.width,
                                editor.glyph.height
                            ))
                            .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(editor.can_undo(), egui::Button::new("撤销"))
                                .clicked()
                            {
                                if editor.undo() {
                                    self.status = "已撤销".to_owned();
                                }
                            }
                            if ui
                                .add_enabled(editor.can_redo(), egui::Button::new("重做"))
                                .clicked()
                            {
                                if editor.redo() {
                                    self.status = "已重做".to_owned();
                                }
                            }
                            ui.label(RichText::new("Ctrl+Z / Ctrl+Shift+Z").small().color(MUTED));
                        });
                        if let Some(value) =
                            self.regional.value_for(editor.codepoint, &editor.region)
                        {
                            ui.label(
                                RichText::new(format!("mapping：{value}"))
                                    .small()
                                    .color(MUTED),
                            );
                        }
                        ui.horizontal(|ui| {
                            ui.label("替换对");
                            if replacement_pairs.is_empty() {
                                ui.label(RichText::new("（无）").small().color(MUTED));
                            } else {
                                egui::ComboBox::from_id_salt("editor_active_replacement")
                                    .selected_text(
                                        replacement_pairs[selected_replacement].display_name(),
                                    )
                                    .width(105.0)
                                    .show_ui(ui, |ui| {
                                        for (index, pair) in replacement_pairs.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut selected_replacement,
                                                index,
                                                pair.display_name(),
                                            );
                                        }
                                    });
                            }
                            if ui
                                .button("编辑…")
                                .on_hover_text("编辑替换对，可从当前字形框选")
                                .clicked()
                            {
                                open_pair_editor = true;
                            }
                        });
                        if let Some(pair) = &active_replacement {
                            ui.label(
                                RichText::new(format!(
                                    "T：应用「{}」到当前字形",
                                    pair.display_name()
                                ))
                                .small()
                                .color(MUTED),
                            );
                        } else {
                            ui.label(RichText::new("T：没有可应用的替换对").small().color(MUTED));
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("笔刷");
                            if brush_list.is_empty() {
                                ui.label(RichText::new("（无）").small().color(MUTED));
                            } else {
                                egui::ComboBox::from_id_salt("editor_active_brush")
                                    .selected_text(brush_list[selected_brush].display_name())
                                    .width(105.0)
                                    .show_ui(ui, |ui| {
                                        for (index, brush) in brush_list.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut selected_brush,
                                                index,
                                                format!(
                                                    "{}  {}×{}",
                                                    brush.display_name(),
                                                    brush.width,
                                                    brush.height
                                                ),
                                            );
                                        }
                                    });
                            }
                            if ui
                                .button("管理…")
                                .on_hover_text("从当前字形框选并保存为笔刷")
                                .clicked()
                            {
                                open_brush_editor = true;
                            }
                        });
                        if let Some(brush) = brush_list.get(selected_brush) {
                            ui.checkbox(
                                &mut editor.brush_mode,
                                format!(
                                    "笔刷模式 [B] · {}×{} · 左键盖章",
                                    brush.width, brush.height
                                ),
                            );
                            ui.label(
                                RichText::new("笔刷只绘制黑色像素；空白单元格保持原样。")
                                    .small()
                                    .color(MUTED),
                            );
                        } else {
                            ui.label(
                                RichText::new("还没有笔刷，点击「管理…」从当前字形框选。")
                                    .small()
                                    .color(MUTED),
                            );
                        }
                        if ui
                            .button(if bookmarked {
                                "★ 已在书签"
                            } else {
                                "☆ 加入书签"
                            })
                            .clicked()
                        {
                            bookmark_toggle = true;
                        }
                        if editor.suffix.is_some() && !candidate_options.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("候选字形").strong());
                                if candidate_options.len() > 1 {
                                    for (source, _) in &candidate_options {
                                        if ui
                                            .selectable_label(
                                                editor.candidate_source.as_deref()
                                                    == Some(source.as_str()),
                                                source,
                                            )
                                            .clicked()
                                        {
                                            editor.candidate_source = Some(source.clone());
                                        }
                                    }
                                } else {
                                    ui.label(
                                        RichText::new(&candidate_options[0].0).small().color(MUTED),
                                    );
                                }
                            });
                            let active_source = editor
                                .candidate_source
                                .clone()
                                .unwrap_or_else(|| candidate_options[0].0.clone());
                            let candidate_glyph = candidate_options
                                .iter()
                                .find(|(source, _)| source == &active_source)
                                .map(|(_, glyph)| glyph.clone());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    draw_char_cell(
                                        ui,
                                        project,
                                        editor.codepoint,
                                        Some(&editor.glyph),
                                        false,
                                        false,
                                        false,
                                        false,
                                        false,
                                        76.0,
                                        3.0,
                                    );
                                    ui.label(RichText::new("当前").small().color(MUTED));
                                });
                                ui.vertical(|ui| {
                                    if let Some(glyph) = &candidate_glyph {
                                        draw_char_cell(
                                            ui,
                                            project,
                                            editor.codepoint,
                                            Some(glyph),
                                            false,
                                            false,
                                            false,
                                            false,
                                            false,
                                            76.0,
                                            3.0,
                                        );
                                    }
                                    ui.label(
                                        RichText::new(format!("候选 · {active_source}"))
                                            .small()
                                            .color(MUTED),
                                    );
                                });
                            });
                            ui.label(RichText::new("C：用候选替换当前字形").small().color(MUTED));
                            ui.add_space(6.0);
                            ui.separator();
                        }
                        ui.add_space(8.0);
                        egui::Grid::new("glyph_metrics")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Advance");
                                let before_advance = editor.history_snapshot();
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.advance)
                                            .speed(1.0)
                                            .range(1..=256),
                                    )
                                    .changed()
                                {
                                    editor.push_history(before_advance);
                                    editor.dirty = true;
                                }
                                ui.end_row();
                                ui.label("Top");
                                let before_top = editor.history_snapshot();
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.top)
                                            .speed(1.0)
                                            .range(-128..=128),
                                    )
                                    .changed()
                                {
                                    editor.push_history(before_top);
                                    editor.dirty = true;
                                }
                                ui.end_row();
                                ui.label("Left");
                                let before_left = editor.history_snapshot();
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.left)
                                            .speed(1.0)
                                            .range(-128..=128),
                                    )
                                    .changed()
                                {
                                    editor.push_history(before_left);
                                    editor.dirty = true;
                                }
                                ui.end_row();
                                ui.label("Ref top");
                                let response = ui.add(
                                    egui::DragValue::new(&mut project.ref_top)
                                        .speed(1.0)
                                        .range(-32..=project.height * 3),
                                );
                                if response.changed() {
                                    ref_message = Some(match project.save_ref_top() {
                                        Ok(()) => format!(
                                            "refTop = {}，已保存到 font.json",
                                            project.ref_top
                                        ),
                                        Err(err) => format!("保存 refTop 失败：{err}"),
                                    });
                                }
                                ui.end_row();
                            });

                        ui.add_space(12.0);
                        ui.checkbox(&mut editor.show_grid, "显示网格");
                        if phantom_available {
                            if ui
                                .checkbox(
                                    &mut editor.show_phantom,
                                    format!("显示 Source Han Sans 幻影 ({editor_region}) [P]"),
                                )
                                .changed()
                            {
                                phantom_changed = true;
                            }
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "未找到 Source Han Sans {editor_region} 字体"
                                ))
                                .small()
                                .color(RED),
                            );
                        }
                        ui.label(
                            RichText::new(format!("缩放：{:.1} px / 像素", editor.zoom))
                                .small()
                                .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("重置视图").clicked() {
                                editor.zoom = 20.0;
                                editor.pan = Vec2::new(24.0, 24.0);
                            }
                            ui.label(
                                RichText::new("滚轮 2px · Ctrl 1px · Shift 12px · 中键拖动")
                                    .small()
                                    .color(MUTED),
                            );
                        });
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("左键绘制黑色像素，右键擦除；拖动可连续绘制。")
                                .small()
                                .color(MUTED),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(&self.status).small().color(MUTED));
                    });
            });

        if !replacement_pairs.is_empty() && selected_replacement != initial_replacement {
            self.active_replacements
                .insert(project_name.clone(), selected_replacement);
            active_replacement = replacement_pairs.get(selected_replacement).cloned();
            prefs_dirty = true;
        }
        if !brush_list.is_empty() && selected_brush != initial_brush {
            self.active_brushes
                .insert(project_name.clone(), selected_brush);
            prefs_dirty = true;
        }
        let active_brush = brush_list.get(selected_brush).cloned();
        if bookmark_toggle {
            let set = self.bookmarks.entry(project_name.clone()).or_default();
            if set.remove(&editor.codepoint) {
                self.status = format!("已移除书签：U+{:04X}", editor.codepoint);
            } else {
                set.insert(editor.codepoint);
                self.status = format!("已加入书签：U+{:04X}", editor.codepoint);
            }
            prefs_dirty = true;
        }
        if let Some(region) = switch_region.take() {
            editor.switch_region(&region, project, &self.regional);
            self.region = editor.region.clone();
            editor_region = editor.region.clone();
            phantom_available = self.phantom_fonts.contains(&editor_region);
            candidate_options = self
                .candidates
                .find(editor.codepoint, editor.suffix.as_deref());
            if candidate_options.is_empty() {
                editor.candidate_source = None;
            } else if !candidate_options
                .iter()
                .any(|(source, _)| editor.candidate_source.as_deref() == Some(source.as_str()))
            {
                editor.candidate_source = Some(candidate_options[0].0.clone());
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            draw_editor_canvas(
                ui,
                project,
                &mut editor,
                &editor_region,
                phantom_available,
                !modal_open,
                active_brush.as_ref(),
            );
        });

        if let Some(message) = ref_message {
            self.status = message;
        }

        if !modal_open && !ui.ctx().egui_wants_keyboard_input() {
            let command = ui.input(|i| i.modifiers.command);
            let shift = ui.input(|i| i.modifiers.shift);
            let mut copy_event = false;
            let mut paste_text: Option<String> = None;
            ui.input(|input| {
                for event in &input.events {
                    match event {
                        egui::Event::Copy => copy_event = true,
                        egui::Event::Paste(text) => paste_text = Some(text.clone()),
                        _ => {}
                    }
                }
            });
            if command && ui.input(|i| i.key_pressed(egui::Key::S)) {
                save = true;
            }
            if copy_event || (command && ui.input(|i| i.key_pressed(egui::Key::C))) {
                self.glyph_clipboard = Some(editor.glyph.clone());
                ui.ctx().copy_text(editor.glyph.to_text());
                self.status = format!(
                    "已复制当前字形：U+{:04X} {}×{}",
                    editor.codepoint, editor.glyph.width, editor.glyph.height
                );
            }
            if paste_text.is_some() || (command && ui.input(|i| i.key_pressed(egui::Key::V))) {
                let glyph = paste_text
                    .as_deref()
                    .and_then(|text| Glyph::from_text(text).ok())
                    .or_else(|| self.glyph_clipboard.clone());
                if let Some(glyph) = glyph {
                    editor.record_history();
                    editor.glyph = glyph;
                    editor.glyph.normalize();
                    editor.dirty = true;
                    self.status = format!(
                        "已粘贴整个字形：{}×{}",
                        editor.glyph.width, editor.glyph.height
                    );
                } else {
                    self.status = "剪贴板为空".to_owned();
                }
            }
            if !command && ui.input(|i| i.key_pressed(egui::Key::C)) {
                let active_source = editor
                    .candidate_source
                    .clone()
                    .or_else(|| candidate_options.first().map(|(source, _)| source.clone()));
                if let Some((source, glyph)) = candidate_options
                    .iter()
                    .find(|(source, _)| Some(source) == active_source.as_ref())
                {
                    editor.record_history();
                    editor.glyph = glyph.clone();
                    editor.glyph.normalize();
                    editor.dirty = true;
                    self.status = format!("已用候选替换当前字形：{source}");
                } else {
                    self.status = "当前 region 没有候选字形".to_owned();
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
            if phantom_available && ui.input(|i| i.key_pressed(egui::Key::P)) {
                editor.show_phantom = !editor.show_phantom;
                phantom_changed = true;
            }
            if !command
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::B))
            {
                if active_brush.is_some() {
                    editor.brush_mode = !editor.brush_mode;
                    self.status = if editor.brush_mode {
                        "笔刷模式：左键盖章，右键仍可擦除".to_owned()
                    } else {
                        "已退出笔刷模式".to_owned()
                    };
                } else {
                    self.status = "还没有笔刷，点击「管理…」创建".to_owned();
                }
            }
            if phantom_changed {
                self.show_phantom = editor.show_phantom;
                prefs_dirty = true;
            }

            if !command
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::T))
            {
                if let Some(pair) = &active_replacement {
                    if let Some(applied) = apply_pair(&editor.glyph, pair) {
                        editor.record_history();
                        editor.glyph = applied.glyph;
                        editor.dirty = true;
                        self.status = format!(
                            "替换对「{}」：{} 处匹配",
                            pair.display_name(),
                            applied.matches
                        );
                    } else if pair.can_apply() {
                        self.status = format!("替换对「{}」：没有匹配", pair.display_name());
                    } else {
                        self.status = format!(
                            "替换对「{}」还没有画匹配规则或替换内容",
                            pair.display_name()
                        );
                    }
                } else {
                    self.status = "没有替换对，请在字体页面创建".to_owned();
                }
            }
            if command
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Z))
            {
                if shift {
                    if editor.redo() {
                        self.status = "已重做".to_owned();
                    } else {
                        self.status = "没有可重做的操作".to_owned();
                    }
                } else if editor.undo() {
                    self.status = "已撤销".to_owned();
                } else {
                    self.status = "没有可撤销的操作".to_owned();
                }
            }
            if !command && ui.input(|i| i.key_pressed(egui::Key::Z)) {
                let region = editor.region.clone();
                if region == self.regional.base {
                    self.status = "SC 是基础字形，没有 regional mapping 可以切换".to_owned();
                } else {
                    let old_mapping = self.regional.clone();
                    if let Some(new_value) = self.regional.toggle_weak(editor.codepoint, &region) {
                        if let Err(err) =
                            self.regional.save(&self.root.join("regional_mapping.json"))
                        {
                            self.regional = old_mapping;
                            self.status = format!("保存 mapping 失败：{err}");
                        } else {
                            self.script_page_marks.clear();
                            editor.switch_region(&region, project, &self.regional);
                            self.region = editor.region.clone();
                            candidate_options = self
                                .candidates
                                .find(editor.codepoint, editor.suffix.as_deref());
                            if candidate_options.is_empty() {
                                editor.candidate_source = None;
                            } else if !candidate_options.iter().any(|(source, _)| {
                                editor.candidate_source.as_deref() == Some(source.as_str())
                            }) {
                                editor.candidate_source = Some(candidate_options[0].0.clone());
                            }
                            self.status = format!(
                                "mapping U+{:04X} {} -> {}",
                                editor.codepoint, region, new_value
                            );
                        }
                    } else {
                        self.status =
                            format!("U+{:04X} 没有 {} 的 mapping", editor.codepoint, region);
                    }
                }
            }
        }

        if save {
            match project.save_glyph(
                editor.codepoint,
                editor.suffix.as_deref(),
                editor.glyph.clone(),
            ) {
                Ok(()) => {
                    editor.dirty = false;
                    editor.glyph.normalize();
                    self.script_page_marks.clear();
                    self.status = format!(
                        "已保存 fonts/{}/glyphs/{}{}.txt",
                        project.name,
                        editor.codepoint,
                        editor
                            .suffix
                            .as_deref()
                            .map(|suffix| format!("-{suffix}"))
                            .unwrap_or_default()
                    );
                }
                Err(err) => self.status = format!("保存字形失败：{err}"),
            }
        }

        if close {
            match editor.save_all_dirty(project) {
                Ok(saved) => {
                    if saved > 0 {
                        self.script_page_marks.clear();
                        self.status = format!("已保存 {saved} 个字形");
                    }
                }
                Err(err) => {
                    self.status = format!("保存字形失败：{err}");
                    self.editor = Some(editor);
                    return;
                }
            }
            self.editor_views.insert(
                project.name.clone(),
                EditorView {
                    zoom: editor.zoom,
                    pan: editor.pan,
                },
            );
            if prefs_dirty {
                let _ = self.save_ui_prefs();
            }
            self.editor = None;
            return;
        }

        if open_pair_editor {
            let reference = GlyphReference::new(
                editor.codepoint,
                editor.region.clone(),
                editor.glyph.clone(),
            );
            self.open_replacement_dialog(&project_name, Some(reference));
        }
        if prefs_dirty {
            let _ = self.save_ui_prefs();
        }
        self.editor = Some(editor);
        self.goto_input = goto_input;
        if goto_submit && let Err(err) = self.submit_goto() {
            self.status = err;
        }
        if open_brush_editor {
            self.open_brush_dialog();
        }
        if open_git {
            self.open_editor_git_dialog();
        }
    }

    fn draw_replacement_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.replacement_dialog.take() else {
            return;
        };
        let mut close = false;
        let mut duplicate_selected = false;
        let mut delete_selected = false;
        let project = dialog.project.clone();
        let modal = egui::Modal::new(egui::Id::unique("replacement_dialog")).show(ctx, |ui| {
            ui.set_width(1000.0);
            ui.horizontal(|ui| {
                ui.heading("替换对");
                ui.label(RichText::new(format!("字体：{project}")).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("完成").clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new(
                    "匹配规则：? 未定义（忽略）/ # 有（必须存在）/ - 无（必须为空）。\
                     替换：? 保持 / # 画上 / - 擦除。替换对保存在用户设置中，不入库。",
                )
                .small()
                .color(MUTED),
            );
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    ui.horizontal(|ui| {
                        if ui.button("新建").clicked() {
                            let name = next_pair_name(&dialog.pairs);
                            dialog.pairs.push(ReplacementPair::new(name));
                            dialog.selected = dialog.pairs.len() - 1;
                            dialog.dirty = true;
                        }
                        if ui
                            .add_enabled(!dialog.pairs.is_empty(), egui::Button::new("复制"))
                            .clicked()
                        {
                            duplicate_selected = true;
                        }
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(520.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if dialog.pairs.is_empty() {
                                ui.label(
                                    RichText::new("还没有替换对，点击「新建」开始。")
                                        .small()
                                        .color(MUTED),
                                );
                            }
                            for (index, pair) in dialog.pairs.iter().enumerate() {
                                let label = format!("{}. {}", index + 1, pair.display_name());
                                if ui
                                    .selectable_label(dialog.selected == index, label)
                                    .clicked()
                                {
                                    dialog.selected = index;
                                }
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    if dialog.pairs.is_empty() {
                        ui.add_space(40.0);
                        ui.label(
                            RichText::new("新建一个替换对，然后分别绘制匹配和替换图案。")
                                .color(MUTED),
                        );
                        return;
                    }
                    if dialog.selected >= dialog.pairs.len() {
                        dialog.selected = dialog.pairs.len() - 1;
                    }
                    let mut capture_source = false;
                    let mut capture_target = false;
                    if let Some(reference) = dialog.reference.as_mut() {
                        let captured = draw_glyph_reference_panel(
                            ui,
                            reference,
                            "匹配 ← 选区",
                            Some("替换 ← 选区"),
                        );
                        capture_source = captured.0;
                        capture_target = captured.1;
                        ui.separator();
                    }
                    if capture_source || capture_target {
                        if let Some(reference) = dialog.reference.as_ref() {
                            let pattern = reference.pattern_from_selection();
                            if let Some(pair) = dialog.pairs.get_mut(dialog.selected) {
                                if capture_source {
                                    pair.source = pattern.clone();
                                }
                                if capture_target {
                                    pair.target = pattern;
                                }
                                dialog.dirty = true;
                            }
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.label("名称");
                        let pair = &mut dialog.pairs[dialog.selected];
                        if ui
                            .add(egui::TextEdit::singleline(&mut pair.name).desired_width(260.0))
                            .changed()
                        {
                            dialog.dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("画笔");
                        for state in [CellState::Undefined, CellState::Present, CellState::Absent] {
                            if ui
                                .selectable_label(
                                    dialog.brush == state,
                                    format!("{} {}", state.label(), state.symbol()),
                                )
                                .clicked()
                            {
                                dialog.brush = state;
                            }
                        }
                        ui.label(
                            RichText::new("左键绘制 · 右键恢复未定义")
                                .small()
                                .color(MUTED),
                        );
                    });
                    ui.add_space(8.0);
                    let mut source_changed = false;
                    let mut target_changed = false;
                    {
                        let pair = &mut dialog.pairs[dialog.selected];
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(390.0);
                                source_changed = draw_pattern_editor(
                                    ui,
                                    "匹配规则",
                                    true,
                                    &mut pair.source,
                                    dialog.brush,
                                );
                            });
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.set_width(390.0);
                                target_changed = draw_pattern_editor(
                                    ui,
                                    "替换为",
                                    false,
                                    &mut pair.target,
                                    dialog.brush,
                                );
                            });
                        });
                    }
                    if source_changed || target_changed {
                        dialog.dirty = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let pair = &mut dialog.pairs[dialog.selected];
                        if ui.button("清空匹配").clicked() {
                            pair.source.clear();
                            dialog.dirty = true;
                        }
                        if ui.button("清空替换").clicked() {
                            pair.target.clear();
                            dialog.dirty = true;
                        }
                        if ui.button(RichText::new("删除替换对").color(RED)).clicked() {
                            delete_selected = true;
                        }
                    });
                    let pair = &dialog.pairs[dialog.selected];
                    ui.label(
                        RichText::new(format!(
                            "当前：{}×{} → {}×{} · {}",
                            pair.source.width(),
                            pair.source.height(),
                            pair.target.width(),
                            pair.target.height(),
                            if pair.can_apply() {
                                "可以应用"
                            } else {
                                "匹配规则至少需要一个 #，替换内容也要有定义"
                            }
                        ))
                        .small()
                        .color(MUTED),
                    );
                });
            });
        });
        if modal.should_close() {
            close = true;
        }

        if duplicate_selected && let Some(pair) = dialog.pairs.get(dialog.selected).cloned() {
            let mut duplicate = pair;
            duplicate.name = format!("{} 副本", duplicate.display_name());
            dialog.pairs.insert(dialog.selected + 1, duplicate);
            dialog.selected += 1;
            dialog.dirty = true;
        }
        if delete_selected && !dialog.pairs.is_empty() {
            dialog.pairs.remove(dialog.selected);
            dialog.selected = dialog.selected.min(dialog.pairs.len().saturating_sub(1));
            dialog.dirty = true;
        }

        if dialog.dirty {
            if dialog.pairs.is_empty() {
                self.replacements.remove(&project);
                self.active_replacements.remove(&project);
            } else {
                if dialog.selected >= dialog.pairs.len() {
                    dialog.selected = dialog.pairs.len() - 1;
                }
                self.replacements
                    .insert(project.clone(), dialog.pairs.clone());
                self.active_replacements
                    .insert(project.clone(), dialog.selected);
            }
            dialog.dirty = false;
            dialog.needs_save = true;
        }
        if dialog.needs_save && (!ctx.input(|i| i.pointer.any_down()) || close) {
            if let Err(err) = self.save_ui_prefs() {
                self.status = format!("保存用户设置失败：{err}");
            }
            dialog.needs_save = false;
        }
        if close {
            self.replacement_dialog = None;
        } else {
            self.replacement_dialog = Some(dialog);
        }
    }

    fn draw_brush_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.brush_dialog.take() else {
            return;
        };
        let mut close = false;
        let mut create_new = false;
        let mut update_selected = false;
        let mut delete_selected = false;
        let mut brush_changed = false;
        let project = dialog.project.clone();
        let modal = egui::Modal::new(egui::Id::unique("brush_dialog")).show(ctx, |ui| {
            ui.set_width(900.0);
            ui.horizontal(|ui| {
                ui.heading("笔刷");
                ui.label(RichText::new(format!("字体：{project}")).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("完成").clicked() {
                        close = true;
                    }
                });
            });
            ui.label(
                RichText::new(
                    "笔刷保存点阵区域，可重复盖到任意字形上。框选时从当前编辑字形读取（包含未保存修改），空白区域保持透明。",
                )
                .small()
                .color(MUTED),
            );
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    ui.horizontal(|ui| {
                        if ui.button("从选区新建").clicked() {
                            create_new = true;
                        }
                        if ui
                            .add_enabled(!dialog.brushes.is_empty(), egui::Button::new("删除"))
                            .clicked()
                        {
                            delete_selected = true;
                        }
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(470.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if dialog.brushes.is_empty() {
                                ui.label(
                                    RichText::new("还没有笔刷，在右侧框选区域后新建。")
                                        .small()
                                        .color(MUTED),
                                );
                            }
                            for (index, brush) in dialog.brushes.iter().enumerate() {
                                let label = format!(
                                    "{}. {}  {}×{}",
                                    index + 1,
                                    brush.display_name(),
                                    brush.width,
                                    brush.height
                                );
                                if ui
                                    .selectable_label(dialog.selected == index, label)
                                    .clicked()
                                {
                                    dialog.selected = index;
                                    dialog.name = brush.name.clone();
                                    dialog.dirty = true;
                                }
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    if dialog.selected >= dialog.brushes.len() {
                        dialog.selected = dialog.brushes.len().saturating_sub(1);
                    }
                    let action_label = if dialog.brushes.is_empty() {
                        "用选区新建笔刷"
                    } else {
                        "用选区更新当前笔刷"
                    };
                    let captured = draw_glyph_reference_panel(
                        ui,
                        &mut dialog.reference,
                        action_label,
                        None,
                    );
                    if captured.0 {
                        if dialog.brushes.is_empty() {
                            create_new = true;
                        } else {
                            update_selected = true;
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("名称");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut dialog.name)
                                    .desired_width(240.0),
                            )
                            .changed()
                        {
                            if let Some(brush) = dialog.brushes.get_mut(dialog.selected) {
                                brush.name = dialog.name.clone();
                            }
                            dialog.dirty = true;
                        }
                    });
                    if let Some(brush) = dialog.brushes.get_mut(dialog.selected) {
                        if draw_brush_editor(ui, brush, 220.0) {
                            brush_changed = true;
                        }
                        ui.label(
                            RichText::new(format!(
                                "{}×{} · 当前笔刷 · 左键画，右键擦",
                                brush.width, brush.height
                            ))
                            .small()
                            .color(MUTED),
                        );
                    }
                    if brush_changed {
                        dialog.dirty = true;
                    }
                });
            });
        });
        if modal.should_close() {
            close = true;
        }

        if create_new {
            let requested = dialog.name.trim();
            let name = if requested.is_empty()
                || dialog.brushes.iter().any(|brush| brush.name == requested)
            {
                next_brush_name(&dialog.brushes)
            } else {
                requested.to_owned()
            };
            let mut brush = brush_from_reference(&name, &dialog.reference);
            brush.name = name.clone();
            dialog.brushes.push(brush);
            dialog.selected = dialog.brushes.len() - 1;
            dialog.name = name;
            dialog.dirty = true;
        }
        if update_selected {
            let mut brush = brush_from_reference(&dialog.name, &dialog.reference);
            if dialog.name.trim().is_empty() {
                brush.name = next_brush_name(&dialog.brushes);
                dialog.name = brush.name.clone();
            }
            if let Some(existing) = dialog.brushes.get_mut(dialog.selected) {
                *existing = brush;
            } else {
                dialog.brushes.push(brush);
                dialog.selected = dialog.brushes.len() - 1;
            }
            dialog.dirty = true;
        }
        if delete_selected && !dialog.brushes.is_empty() {
            dialog.brushes.remove(dialog.selected);
            dialog.selected = dialog.selected.min(dialog.brushes.len().saturating_sub(1));
            dialog.name = dialog
                .brushes
                .get(dialog.selected)
                .map(|brush| brush.name.clone())
                .unwrap_or_else(|| next_brush_name(&dialog.brushes));
            dialog.dirty = true;
        }

        if dialog.dirty {
            if dialog.brushes.is_empty() {
                self.brushes.remove(&project);
                self.active_brushes.remove(&project);
                if let Some(editor) = self.editor.as_mut() {
                    editor.brush_mode = false;
                }
            } else {
                if dialog.selected >= dialog.brushes.len() {
                    dialog.selected = dialog.brushes.len() - 1;
                }
                self.brushes.insert(project.clone(), dialog.brushes.clone());
                self.active_brushes.insert(project.clone(), dialog.selected);
            }
            dialog.dirty = false;
            dialog.needs_save = true;
        }
        if dialog.needs_save && (!ctx.input(|i| i.pointer.any_down()) || close) {
            if let Err(err) = self.save_ui_prefs() {
                self.status = format!("保存用户设置失败：{err}");
            }
            dialog.needs_save = false;
        }
        if close {
            self.brush_dialog = None;
        } else {
            self.brush_dialog = Some(dialog);
        }
    }

    fn draw_batch_confirm(&mut self, ctx: &egui::Context) {
        let Some(mut confirm) = self.batch_confirm.take() else {
            return;
        };
        let mut close = false;
        let mut apply = false;
        let modal = egui::Modal::new(egui::Id::unique("batch_confirm")).show(ctx, |ui| {
            ui.set_width(540.0);
            ui.heading("对全部替换");
            ui.label(format!("替换对：{}", confirm.pair.display_name()));
            ui.label(
                RichText::new("将直接写入字体 glyph 文件，不能撤销。")
                    .small()
                    .color(RED),
            );
            ui.separator();
            ui.checkbox(
                &mut confirm.include_regional,
                "同时替换地区变体（TC/HC/J/K 等）",
            );
            ui.label(format!(
                "基础字形：{} 个字形，{} 处匹配",
                confirm.base.glyphs, confirm.base.matches
            ));
            if confirm.include_regional {
                ui.label(format!(
                    "地区变体：{} 个字形，{} 处匹配",
                    confirm.regional.glyphs, confirm.regional.matches
                ));
            } else {
                ui.label(RichText::new("地区变体不替换").small().color(MUTED));
            }
            let total = total_batch_stats(confirm.base, confirm.regional, confirm.include_regional);
            ui.label(
                RichText::new(format!(
                    "合计：{} 个字形，{} 处匹配",
                    total.glyphs, total.matches
                ))
                .strong()
                .color(if total.matches > 0 { ORANGE } else { MUTED }),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("取消").clicked() {
                    close = true;
                }
                if ui
                    .add_enabled(
                        total.matches > 0,
                        egui::Button::new(RichText::new("确认全部替换").strong()).fill(RED),
                    )
                    .clicked()
                {
                    apply = true;
                }
            });
        });
        if modal.should_close() {
            close = true;
        }
        if apply {
            let result = match self.current.as_mut() {
                Some(project) if project.name == confirm.project => {
                    apply_pair_to_project(project, &confirm.pair, confirm.include_regional)
                }
                _ => Err("当前字体项目已经切换".to_owned()),
            };
            match result {
                Ok(stats) => {
                    self.script_page_marks.clear();
                    self.status = format!(
                        "替换对「{}」：{} 个字形，{} 处匹配",
                        confirm.pair.display_name(),
                        stats.glyphs,
                        stats.matches
                    );
                    close = true;
                }
                Err(err) => {
                    self.status = format!("批量替换失败：{err}");
                }
            }
        }
        if close {
            self.batch_confirm = None;
        } else {
            self.batch_confirm = Some(confirm);
        }
    }

    fn draw_git_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.git_dialog.take() else {
            return;
        };
        let project = self
            .current
            .as_ref()
            .filter(|project| project.name == dialog.project);
        let project_dir = self
            .current
            .as_ref()
            .map(|project| project.dir.clone())
            .unwrap_or_default();
        let editor_target = self
            .editor
            .as_ref()
            .map(|editor| (editor.codepoint, editor.suffix.clone()));
        let editor_open = self.editor.is_some();
        let editor_dirty = self.editor.as_ref().is_some_and(|editor| editor.dirty);
        let mut close = false;
        let mut restore_editor: Option<GitRestoreRequest> = None;
        let mut restore_disk: Option<GitRestoreConfirm> = None;

        let modal = egui::Modal::new(egui::Id::unique("git_dialog")).show(ctx, |ui| {
            ui.set_width(1180.0);
            ui.horizontal(|ui| {
                ui.heading("Git 版本");
                ui.label(RichText::new(format!("字体：{}", dialog.project)).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("完成").clicked() {
                        close = true;
                    }
                });
            });
            let commit_text = if dialog.head.short.is_empty() {
                dialog.head.branch.clone()
            } else {
                format!("{} · HEAD {}", dialog.head.branch, dialog.head.short)
            };
            ui.horizontal(|ui| {
                let head_label = ui.label(RichText::new(commit_text).monospace().color(ACCENT));
                if !dialog.head.subject.is_empty() {
                    head_label.on_hover_text(&dialog.head.subject);
                }
                ui.separator();
                ui.label(
                    RichText::new(format!("工作区 {} 个更改", dialog.status.len()))
                        .small()
                        .color(if dialog.status.is_empty() {
                            GREEN
                        } else {
                            ORANGE
                        }),
                );
                if let Some(scope) = &dialog.scope {
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "单字形：U+{:04X}{}",
                            scope.codepoint,
                            scope
                                .suffix
                                .as_deref()
                                .map(|suffix| format!(" · {suffix}"))
                                .unwrap_or_default()
                        ))
                        .small()
                        .color(MUTED),
                    );
                }
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    ui.horizontal(|ui| {
                        ui.heading("工作区");
                        if dialog.status.is_empty() {
                            ui.label(RichText::new("干净").small().color(GREEN));
                        } else {
                            ui.label(
                                RichText::new(format!("{} 个未提交更改", dialog.status.len()))
                                    .small()
                                    .color(ORANGE),
                            );
                        }
                    });
                    if dialog.status.is_empty() {
                        ui.label(RichText::new("没有未提交的文件修改。").small().color(MUTED));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("git_status_scroll")
                            .max_height(100.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for entry in dialog.status.iter().take(200) {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{:>2}", entry.status.trim()))
                                                .monospace()
                                                .strong()
                                                .color(git_status_color(&entry.status)),
                                        );
                                        ui.label(
                                            RichText::new(shorten_text(&entry.path, 46))
                                                .monospace()
                                                .small(),
                                        )
                                        .on_hover_text(&entry.path);
                                    });
                                }
                            });
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.heading("历史提交");
                    if dialog.commits.is_empty() {
                        ui.label(
                            RichText::new("这个文件或仓库还没有提交历史。")
                                .small()
                                .color(MUTED),
                        );
                    }
                    let previous_commit = dialog.selected_commit;
                    egui::ScrollArea::vertical()
                        .id_salt("git_commit_scroll")
                        .max_height(420.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (index, commit) in dialog.commits.iter().enumerate() {
                                let label = format!(
                                    "{}  {}  {}\n{}",
                                    commit.short,
                                    commit.date,
                                    shorten_text(&commit.subject, 30),
                                    commit.author
                                );
                                let response = ui
                                    .add_sized(
                                        [ui.available_width(), 44.0],
                                        egui::Button::selectable(
                                            dialog.selected_commit == index,
                                            RichText::new(label).monospace().size(11.5),
                                        ),
                                    )
                                    .on_hover_text(format!(
                                        "{}\n{}  ·  {}",
                                        commit.subject, commit.author, commit.date
                                    ));
                                if response.clicked() {
                                    dialog.selected_commit = index;
                                }
                            }
                        });
                    if dialog.selected_commit != previous_commit
                        && let Err(err) = dialog.reload_commit()
                    {
                        dialog.load_error = Some(err);
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(780.0);
                    if let Some(commit) = dialog.selected_commit() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&commit.short)
                                    .monospace()
                                    .strong()
                                    .color(ACCENT),
                            );
                            ui.label(RichText::new(&commit.date).small().color(MUTED));
                            ui.label(RichText::new(&commit.author).small().color(MUTED));
                        });
                        ui.label(RichText::new(&commit.subject).strong());
                    } else {
                        ui.label(RichText::new("尚无提交").strong().color(MUTED));
                    }
                    ui.separator();
                    if dialog.scope.is_none() {
                        ui.horizontal(|ui| {
                            ui.heading("提交中的文件");
                            ui.label(
                                RichText::new(format!("{} 个", dialog.changes.len()))
                                    .small()
                                    .color(MUTED),
                            );
                        });
                        if dialog.changes.is_empty() {
                            ui.label(
                                RichText::new("此提交没有文件变更（可能是合并提交）。")
                                    .small()
                                    .color(MUTED),
                            );
                        } else {
                            let previous_file = dialog.selected_change;
                            egui::ScrollArea::vertical()
                                .id_salt("git_changed_files")
                                .max_height(105.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (index, change) in dialog.changes.iter().enumerate() {
                                        let label = format!(
                                            "{}  {}",
                                            change.status.chars().next().unwrap_or(' '),
                                            short_text_path(&change.path, 70)
                                        );
                                        let response = ui
                                            .add_sized(
                                                [ui.available_width(), 24.0],
                                                egui::Button::selectable(
                                                    dialog.selected_change == index,
                                                    RichText::new(label).monospace().small(),
                                                ),
                                            )
                                            .on_hover_text(match &change.original_path {
                                                Some(original) => {
                                                    format!("{} → {}", original, change.path)
                                                }
                                                None => change.path.clone(),
                                            });
                                        if response.clicked() {
                                            dialog.selected_change = index;
                                        }
                                    }
                                });
                            if dialog.selected_change != previous_file
                                && let Err(err) = dialog.load_preview()
                            {
                                dialog.load_error = Some(err);
                            }
                        }
                        ui.separator();
                    }

                    if let Some(error) = &dialog.load_error {
                        ui.label(RichText::new(error).small().color(RED));
                    }
                    let Some(path) = dialog.selected_path().map(str::to_owned) else {
                        ui.label(RichText::new("选择一条提交和文件以查看版本。").color(MUTED));
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&path).monospace().small().color(MUTED));
                    });
                    if editor_open && editor_dirty {
                        ui.label(
                            RichText::new(
                                "编辑器有未保存修改；左侧“当前工作区”显示磁盘文件，不是编辑器缓冲区。",
                            )
                            .small()
                            .color(ORANGE),
                        );
                    }
                    let glyph_info = git::parse_glyph_path(&path);
                    if let Some(info) = glyph_info.as_ref() {
                        let current_glyph = parse_glyph_bytes(dialog.current_bytes.as_deref());
                        let version_glyph = parse_glyph_bytes(dialog.version_bytes.as_deref());
                        let scale = (190.0
                            / (project.map(|p| p.height).unwrap_or(16) as f32 * 1.5))
                            .floor()
                            .clamp(2.0, 9.0);
                        if let Some(project) = project {
                            ui.columns(2, |columns| {
                                draw_git_glyph_column(
                                    &mut columns[0],
                                    project,
                                    "当前工作区",
                                    "",
                                    info.codepoint,
                                    current_glyph.as_ref(),
                                    350.0,
                                    scale,
                                );
                                let version_label = dialog
                                    .selected_commit()
                                    .map(|commit| format!("版本 {}", commit.short))
                                    .unwrap_or_else(|| "历史版本".to_owned());
                                draw_git_glyph_column(
                                    &mut columns[1],
                                    project,
                                    &version_label,
                                    "",
                                    info.codepoint,
                                    version_glyph.as_ref(),
                                    350.0,
                                    scale,
                                );
                            });
                        }
                        if let (Some(current), Some(version)) =
                            (current_glyph.as_ref(), version_glyph.as_ref())
                        {
                            let different = glyph_pixel_diff(current, version);
                            ui.label(
                                RichText::new(if different == 0 {
                                    "当前工作区与所选版本像素一致".to_owned()
                                } else {
                                    format!("当前工作区与所选版本相差 {different} 个像素")
                                })
                                .small()
                                .color(if different == 0 {
                                    GREEN
                                } else {
                                    ORANGE
                                }),
                            );
                        }
                    } else {
                        let current_text = bytes_text(dialog.current_bytes.as_deref());
                        let version_text = bytes_text(dialog.version_bytes.as_deref());
                        ui.columns(2, |columns| {
                            draw_git_text_column(
                                &mut columns[0],
                                "当前工作区",
                                current_text.as_deref(),
                                "git_current_text",
                            );
                            let version_label = dialog
                                .selected_commit()
                                .map(|commit| format!("版本 {}", commit.short))
                                .unwrap_or_else(|| "历史版本".to_owned());
                            draw_git_text_column(
                                &mut columns[1],
                                &version_label,
                                version_text.as_deref(),
                                "git_version_text",
                            );
                        });
                    }
                    ui.add_space(8.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let compatible = glyph_info.as_ref().is_some_and(|info| {
                            editor_target.as_ref().is_none_or(|(codepoint, suffix)| {
                                *codepoint == info.codepoint && *suffix == info.suffix
                            })
                        });
                        let can_restore =
                            glyph_info.is_some() && dialog.version_bytes.is_some() && compatible;
                        let restore_button = ui
                            .add_enabled(
                                can_restore,
                                egui::Button::new(if editor_open {
                                    "恢复到编辑器（可撤销）"
                                } else {
                                    "恢复到编辑器"
                                }),
                            )
                            .on_hover_text(if !compatible {
                                "当前编辑器打开的是另一个字形"
                            } else if dialog.version_bytes.is_none() {
                                "此版本没有文件内容"
                            } else if editor_open {
                                "覆盖当前编辑内容，可用 Ctrl+Z 撤销；保存或关闭时写入"
                            } else {
                                "用这个历史版本打开编辑器；保存或关闭时写入"
                            });
                        if restore_button.clicked()
                            && let (Some(_), Some(bytes), Some(commit)) = (
                                glyph_info.as_ref(),
                                dialog.version_bytes.clone(),
                                dialog.selected_commit(),
                            )
                        {
                            restore_editor = Some(GitRestoreRequest {
                                project: dialog.project.clone(),
                                rel_path: path.clone(),
                                short: commit.short.clone(),
                                bytes,
                            });
                        }
                        if dialog.scope.is_none()
                            && !editor_open
                            && dialog.version_bytes.is_some()
                            && ui
                                .button(RichText::new("恢复此文件到磁盘…").color(RED))
                                .clicked()
                            && let Some(commit) = dialog.selected_commit()
                        {
                            restore_disk = Some(GitRestoreConfirm {
                                project: dialog.project.clone(),
                                project_dir: project_dir.clone(),
                                repo: dialog.repo.clone(),
                                rel_path: path.clone(),
                                commit: commit.hash.clone(),
                                short: commit.short.clone(),
                                error: None,
                            });
                        }
                    });
                    if editor_open {
                        ui.label(
                            RichText::new("恢复到编辑器会覆盖当前编辑内容，但会记录撤销历史。")
                                .small()
                                .color(MUTED),
                        );
                    } else {
                        ui.label(
                            RichText::new("恢复到编辑器会用历史版本打开字形，保存或关闭时写入。")
                                .small()
                                .color(MUTED),
                        );
                        if dialog.scope.is_none() {
                            ui.label(
                                RichText::new("“恢复此文件到磁盘”会直接覆盖工作区文件，且不可撤销。")
                                    .small()
                                    .color(RED),
                            );
                        }
                    }
                });
            });
        });
        if modal.should_close() {
            close = true;
        }
        if let Some(request) = restore_editor {
            match self.restore_git_to_editor(&request) {
                Ok(()) => close = true,
                Err(err) => self.status = format!("恢复历史版本失败：{err}"),
            }
        }
        if let Some(request) = restore_disk {
            self.git_restore_confirm = Some(request);
        }
        if close {
            self.git_dialog = None;
        } else {
            self.git_dialog = Some(dialog);
        }
    }

    fn draw_git_restore_confirm(&mut self, ctx: &egui::Context) {
        let Some(mut confirm) = self.git_restore_confirm.take() else {
            return;
        };
        let mut close = false;
        let mut apply = false;
        let modal = egui::Modal::new(egui::Id::unique("git_restore_confirm")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading("恢复文件到工作区");
            ui.label(
                RichText::new(format!(
                    "将 {} 恢复到 {} 版本。",
                    confirm.rel_path, confirm.short
                ))
                .monospace(),
            );
            ui.label(
                RichText::new("这会覆盖工作区中的当前文件内容，且不能撤销。")
                    .strong()
                    .color(RED),
            );
            if let Some(error) = &confirm.error {
                ui.label(RichText::new(error).small().color(RED));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("取消").clicked() {
                    close = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("确认恢复").strong().color(Color32::WHITE))
                            .fill(RED),
                    )
                    .clicked()
                {
                    apply = true;
                }
            });
        });
        if modal.should_close() {
            close = true;
        }
        if apply {
            match self.restore_git_to_disk(&confirm) {
                Ok(()) => {
                    close = true;
                    self.git_dialog = None;
                }
                Err(err) => confirm.error = Some(err),
            }
        }
        if close {
            self.git_restore_confirm = None;
        } else {
            self.git_restore_confirm = Some(confirm);
        }
    }
}

impl eframe::App for TumbledApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.editor.is_some() {
            self.draw_editor(ui);
        } else if self.current.is_some() {
            self.draw_project(ui);
        } else {
            self.draw_home(ui);
        }
        self.draw_replacement_modal(ui.ctx());
        self.draw_brush_modal(ui.ctx());
        self.draw_batch_confirm(ui.ctx());
        self.draw_git_modal(ui.ctx());
        self.draw_git_restore_confirm(ui.ctx());
    }

    fn on_exit(&mut self) {
        let _ = self.save_ui_prefs();
    }
}

fn glyph_save_file(editor: &GlyphEditor) -> String {
    format!(
        "{}{}.txt",
        editor.codepoint,
        editor
            .suffix
            .as_deref()
            .map(|suffix| format!("-{suffix}"))
            .unwrap_or_default()
    )
}

/// Parse the goto field. Accepts a single literal character, `U+XXXX`, `0xXXXX`,
/// or a decimal codepoint (the glyph filename format). Bare hexadecimal is
/// accepted when it contains A-F, so `4E00` works as well as `U+4E00`.
fn parse_codepoint_query(input: &str) -> Option<u32> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() == 1 {
        return Some(chars[0] as u32);
    }
    let lower = text.to_ascii_lowercase();
    if let Some(hex) = lower
        .strip_prefix("u+")
        .or_else(|| lower.strip_prefix("0x"))
    {
        return u32::from_str_radix(hex, 16)
            .ok()
            .filter(|codepoint| char::from_u32(*codepoint).is_some());
    }
    if text.chars().all(|ch| ch.is_ascii_digit())
        && let Ok(codepoint) = text.parse::<u32>()
        && char::from_u32(codepoint).is_some()
    {
        return Some(codepoint);
    }
    if text.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return u32::from_str_radix(text, 16)
            .ok()
            .filter(|codepoint| char::from_u32(*codepoint).is_some());
    }
    None
}

fn coverage_color(covered: usize, total: usize) -> Color32 {
    if total > 0 && covered == total {
        GREEN
    } else if covered == 0 {
        RED
    } else {
        ORANGE
    }
}

/// Whether an indicator script matches the glyph text for the selected region
/// (the base glyph in SC, otherwise its regional variant with base fallback).
fn script_marked(
    project: &FontProject,
    regional: &RegionalMapping,
    scripts: &ScriptStore,
    codepoint: u32,
    script: &str,
    region: &str,
) -> bool {
    let mapping = regional.variants_for(codepoint);
    let suffix = regional.suffix_for(codepoint, region, project.height);
    let text = project
        .display_glyph(codepoint, suffix)
        .0
        .map(Glyph::to_text)
        .unwrap_or_default();
    scripts.indicate(script, codepoint, &mapping, &text)
}

fn draw_char_cell(
    ui: &mut egui::Ui,
    project: &FontProject,
    codepoint: u32,
    glyph: Option<&Glyph>,
    regional_missing: bool,
    weak_missing: bool,
    marked: bool,
    last_edited: bool,
    bookmarked: bool,
    size: f32,
    scale: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    let ppp = ui.ctx().pixels_per_point();
    let border = if let Some(glyph) = glyph {
        let background = if regional_missing {
            Color32::from_rgb(255, 243, 224)
        } else if weak_missing {
            Color32::from_rgb(240, 246, 250)
        } else if last_edited {
            Color32::from_rgb(230, 242, 255)
        } else if bookmarked {
            Color32::from_rgb(255, 248, 222)
        } else if marked {
            Color32::from_rgb(238, 235, 255)
        } else {
            Color32::WHITE
        };
        painter.rect_filled(rect, 4.0, background);
        paint_glyph_pixel_perfect(
            painter,
            rect.shrink(5.0 / ppp),
            project,
            glyph,
            scale,
            ppp,
            if regional_missing {
                Color32::from_rgb(95, 75, 35)
            } else if weak_missing {
                Color32::from_rgb(70, 88, 102)
            } else {
                Color32::BLACK
            },
        );
        if marked {
            painter.circle_filled(
                egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
                3.0,
                SCRIPT_MARK,
            );
        }
        if regional_missing {
            painter.text(
                egui::pos2(rect.right() - 3.0, rect.top() + 1.0),
                Align2::RIGHT_TOP,
                "!",
                FontId::proportional(size * 0.25),
                ORANGE,
            );
        } else if weak_missing {
            painter.text(
                egui::pos2(rect.right() - 3.0, rect.top() + 1.0),
                Align2::RIGHT_TOP,
                "~",
                FontId::proportional(size * 0.25),
                WEAK_MISSING,
            );
        }
        if last_edited {
            painter.circle_filled(
                egui::pos2(rect.right() - 6.0, rect.bottom() - 6.0),
                3.0,
                ACCENT,
            );
        }
        if bookmarked {
            painter.text(
                egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0),
                Align2::LEFT_BOTTOM,
                "★",
                FontId::proportional(size * 0.24),
                BOOKMARK,
            );
        }
        if last_edited {
            ACCENT
        } else if bookmarked {
            BOOKMARK
        } else if marked {
            SCRIPT_MARK
        } else if regional_missing {
            ORANGE
        } else if weak_missing {
            WEAK_MISSING
        } else {
            Color32::from_rgb(220, 230, 220)
        }
    } else {
        painter.rect_filled(
            rect,
            4.0,
            if last_edited {
                Color32::from_rgb(230, 242, 255)
            } else {
                Color32::from_rgb(252, 240, 240)
            },
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "·",
            FontId::proportional(size * 0.45),
            Color32::from_rgb(190, 170, 170),
        );
        if bookmarked {
            painter.text(
                egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0),
                Align2::LEFT_BOTTOM,
                "★",
                FontId::proportional(size * 0.24),
                BOOKMARK,
            );
        }
        if last_edited {
            painter.circle_filled(
                egui::pos2(rect.right() - 6.0, rect.bottom() - 6.0),
                3.0,
                ACCENT,
            );
            ACCENT
        } else if bookmarked {
            BOOKMARK
        } else {
            Color32::from_rgb(240, 220, 220)
        }
    };
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(if last_edited { 2.0 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    let mut title = if regional_missing {
        format!(
            "U+{:04X}  {} · 该地区字形缺失，当前显示 SC 版本",
            codepoint,
            char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
        )
    } else if weak_missing {
        format!(
            "U+{:04X}  {} · 弱区域差异在 24px 及以下忽略，当前显示 SC 版本",
            codepoint,
            char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
        )
    } else {
        format!(
            "U+{:04X}  {}",
            codepoint,
            char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
        )
    };
    if marked {
        title.push_str(" · 脚本标记");
    }
    if last_edited {
        title.push_str(" · 上次编辑");
    }
    if bookmarked {
        title.push_str(" · 书签");
    }
    response.on_hover_text(title)
}

fn shorten_text(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut shortened: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        shortened.push('…');
        shortened
    }
}

fn short_text_path(path: &str, max_chars: usize) -> String {
    if path.chars().count() <= max_chars {
        return path.to_owned();
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() >= 2 {
        let tail = format!("…/{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        if tail.chars().count() <= max_chars {
            return tail;
        }
    }
    shorten_text(path, max_chars)
}

fn git_status_color(status: &str) -> Color32 {
    let status = status.trim();
    if status.starts_with("??") {
        GREEN
    } else if status.starts_with('D') {
        RED
    } else if status.starts_with('A') || status.starts_with('R') {
        ACCENT
    } else {
        ORANGE
    }
}

fn parse_glyph_bytes(bytes: Option<&[u8]>) -> Option<Glyph> {
    let text = std::str::from_utf8(bytes?).ok()?;
    Glyph::from_text(text).ok()
}

fn bytes_text(bytes: Option<&[u8]>) -> Option<String> {
    let bytes = bytes?;
    if bytes.contains(&0) {
        return Some("（二进制文件，无法预览）".to_owned());
    }
    let text = String::from_utf8_lossy(bytes);
    let mut shortened: String = text.chars().take(20000).collect();
    if text.chars().count() > 20000 {
        shortened.push_str("\n…（预览已截断）");
    }
    Some(shortened)
}

fn glyph_pixel_diff(a: &Glyph, b: &Glyph) -> usize {
    let min_x = a.left.min(b.left).min(0);
    let min_y = a.top.min(b.top).min(0);
    let max_x = (a.left + a.width as i32)
        .max(b.left + b.width as i32)
        .max(min_x + 1);
    let max_y = (a.top + a.height as i32)
        .max(b.top + b.height as i32)
        .max(min_y + 1);
    let mut changed = 0;
    for y in min_y..max_y {
        for x in min_x..max_x {
            if a.get_pixel(x, y) != b.get_pixel(x, y) {
                changed += 1;
            }
        }
    }
    changed
}

fn draw_git_glyph_column(
    ui: &mut egui::Ui,
    project: &FontProject,
    title: &str,
    subtitle: &str,
    codepoint: u32,
    glyph: Option<&Glyph>,
    width: f32,
    scale: f32,
) {
    egui::Frame::group(ui.style())
        .fill(Color32::WHITE)
        .show(ui, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong());
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).small().color(MUTED));
                    }
                });
            });
            if let Some(glyph) = glyph {
                draw_char_cell(
                    ui,
                    project,
                    codepoint,
                    Some(glyph),
                    false,
                    false,
                    false,
                    false,
                    false,
                    width - 16.0,
                    scale,
                );
                ui.label(
                    RichText::new(format!(
                        "advance {} · top {} · left {} · {}×{}",
                        glyph.advance, glyph.top, glyph.left, glyph.width, glyph.height
                    ))
                    .small()
                    .color(MUTED),
                );
            } else {
                ui.allocate_ui(Vec2::new(width - 16.0, 180.0), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new("（此版本没有文件内容）").color(MUTED));
                    });
                });
            }
        });
}

fn draw_git_text_column(ui: &mut egui::Ui, title: &str, text: Option<&str>, id: &str) {
    egui::Frame::group(ui.style())
        .fill(Color32::WHITE)
        .show(ui, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(title).strong());
            if let Some(text) = text {
                egui::ScrollArea::vertical()
                    .id_salt(id)
                    .max_height(310.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(text).monospace().size(10.0))
                                .selectable(true),
                        );
                    });
            } else {
                ui.allocate_ui(Vec2::new(344.0, 180.0), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new("（此版本没有文件内容）").color(MUTED));
                    });
                });
            }
        });
}

/// Snap a point to the physical pixel grid of the monitor. egui coordinates are
/// logical points; at 170% scaling, 1 point is 1.7 physical pixels, so snapping
/// only to whole points would leave pixel edges aligned to 1.7-pixel boundaries.
fn snap_to_pixel(pos: egui::Pos2, ppp: f32) -> egui::Pos2 {
    egui::pos2((pos.x * ppp).round() / ppp, (pos.y * ppp).round() / ppp)
}

/// Draw a glyph thumbnail with an integer pixel scale, snapped to the monitor's
/// physical pixel grid so every source pixel maps to an aligned rectangle.
fn paint_glyph_pixel_perfect(
    painter: &egui::Painter,
    rect: egui::Rect,
    project: &FontProject,
    glyph: &Glyph,
    scale: f32,
    ppp: f32,
    color: Color32,
) {
    if glyph.width == 0 || glyph.height == 0 {
        return;
    }
    let scale_pts = (scale / ppp).max(1.0 / ppp);
    let min_x = glyph.left.min(0);
    let min_y = glyph.top.min(0);
    let logical_w = (glyph.left + glyph.width as i32).max(glyph.advance).max(1) - min_x;
    let logical_h = (glyph.top + glyph.height as i32).max(project.height).max(1) - min_y;
    let base_x = snap_to_pixel(
        egui::pos2(
            rect.left() + ((rect.width() - logical_w as f32 * scale_pts) * 0.5).floor(),
            0.0,
        ),
        ppp,
    )
    .x;
    let base_y = snap_to_pixel(
        egui::pos2(
            0.0,
            rect.top() + ((rect.height() - logical_h as f32 * scale_pts) * 0.5).floor(),
        ),
        ppp,
    )
    .y;
    for y in 0..glyph.height {
        let mut x = 0;
        while x < glyph.width {
            if !glyph.data[y * glyph.width + x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < glyph.width && glyph.data[y * glyph.width + x] {
                x += 1;
            }
            let px = snap_to_pixel(
                egui::pos2(
                    base_x + (glyph.left - min_x + start as i32) as f32 * scale_pts,
                    0.0,
                ),
                ppp,
            )
            .x;
            let py = snap_to_pixel(
                egui::pos2(
                    0.0,
                    base_y + (glyph.top - min_y + y as i32) as f32 * scale_pts,
                ),
                ppp,
            )
            .y;
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(px, py),
                    Vec2::new((x - start) as f32 * scale_pts, scale_pts),
                ),
                0.0,
                color,
            );
        }
    }
}

fn draw_editor_canvas(
    ui: &mut egui::Ui,
    project: &FontProject,
    editor: &mut GlyphEditor,
    region: &str,
    phantom_available: bool,
    interactive: bool,
    brush: Option<&Brush>,
) {
    let units_h = (project.height + project.height / 2).max(1) as f32;
    let min_w = (project.default_advance + 8).max(project.height).max(16) as f32;
    let glyph_right = (editor.glyph.left + editor.glyph.width as i32 + 2).max(0) as f32;
    let units_w = min_w.max(glyph_right);

    // The canvas is a fixed viewport. The Scene-like pan/zoom is done by hand
    // so the mouse wheel can zoom around the cursor and the middle button can
    // drag the view without any scrollbars. While a modal is open the canvas
    // still draws, but must not react to raw pointer events leaking through
    // the modal backdrop.
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), sense);
    if !interactive {
        editor.panning = false;
        editor.drag_value = None;
        editor.last_cell = None;
        editor.last_brush_cell = None;
    } else {
        let middle_pressed = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle));
        let middle_down = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle));
        if middle_pressed && response.contains_pointer() {
            editor.panning = true;
        }
        if middle_down && editor.panning {
            editor.pan += ui.input(|i| i.pointer.delta());
        } else if !middle_down {
            editor.panning = false;
        }

        let ppp = ui.ctx().pixels_per_point();
        if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
            if rect.contains(pointer) {
                // Read the raw wheel events so modifiers are not lost to egui's
                // scroll-axis mapping (Shift becomes horizontal scroll and Ctrl
                // becomes zoom in smooth_scroll_delta).
                let mut wheel_delta = Vec2::ZERO;
                let mut wheel_modifiers = ui.input(|i| i.modifiers);
                ui.input(|i| {
                    for event in &i.events {
                        if let egui::Event::MouseWheel {
                            delta, modifiers, ..
                        } = event
                        {
                            wheel_delta = *delta;
                            wheel_modifiers = *modifiers;
                        }
                    }
                });
                let delta = if wheel_delta.y.abs() >= wheel_delta.x.abs() {
                    wheel_delta.y
                } else {
                    wheel_delta.x
                };
                if delta != 0.0 {
                    // Integer steps only: Ctrl/Cmd is fine (1 px), Shift is fast,
                    // and the normal wheel is a middle step.
                    let step = if wheel_modifiers.shift {
                        12.0
                    } else if wheel_modifiers.ctrl || wheel_modifiers.command {
                        1.0
                    } else {
                        2.0
                    };
                    let direction = delta.signum();
                    let old_zoom = editor.zoom;
                    let new_zoom = (old_zoom + step * direction).clamp(2.0, 128.0).round();
                    if new_zoom != old_zoom {
                        let old_cell = old_zoom / ppp;
                        let new_cell = new_zoom / ppp;
                        let world = (pointer - rect.min - editor.pan) / old_cell;
                        editor.pan = pointer - rect.min - world * new_cell;
                        editor.zoom = new_zoom;
                    }
                }
            }
        }
    }

    let ppp = ui.ctx().pixels_per_point();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(247, 247, 249));

    let cell = editor.zoom / ppp;
    let origin = rect.min + editor.pan;
    let origin_x = 2.0;

    if editor.show_grid {
        for x in 0..=units_w.ceil() as i32 {
            let px = origin.x + x as f32 * cell;
            if px >= rect.left() && px <= rect.right() {
                painter.line_segment(
                    [egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())],
                    Stroke::new(1.0, Color32::from_rgb(225, 225, 228)),
                );
            }
        }
        for y in 0..=units_h.ceil() as i32 {
            let py = origin.y + y as f32 * cell;
            if py >= rect.top() && py <= rect.bottom() {
                painter.line_segment(
                    [egui::pos2(rect.left(), py), egui::pos2(rect.right(), py)],
                    Stroke::new(1.0, Color32::from_rgb(225, 225, 228)),
                );
            }
        }
    }

    for x in [origin_x, origin_x + editor.glyph.advance as f32] {
        let px = origin.x + x * cell;
        if px >= rect.left() && px <= rect.right() {
            painter.line_segment(
                [egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())],
                Stroke::new(2.0, Color32::from_rgb(70, 120, 210)),
            );
        }
    }
    let baseline = origin.y + project.height as f32 * cell;
    if baseline >= rect.top() && baseline <= rect.bottom() {
        painter.line_segment(
            [
                egui::pos2(rect.left(), baseline),
                egui::pos2(rect.right(), baseline),
            ],
            Stroke::new(2.0, Color32::from_rgb(210, 90, 90)),
        );
    }
    if project.ref_top >= 0 && project.ref_top as f32 <= units_h {
        let y = origin.y + project.ref_top as f32 * cell;
        if y >= rect.top() && y <= rect.bottom() {
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                Stroke::new(2.0, GREEN),
            );
            painter.text(
                egui::pos2(rect.right() - 4.0, y - 3.0),
                Align2::RIGHT_BOTTOM,
                "ref top",
                FontId::proportional(11.0),
                GREEN,
            );
        }
    }

    for y in 0..editor.glyph.height {
        let mut x = 0;
        while x < editor.glyph.width {
            if !editor.glyph.data[y * editor.glyph.width + x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < editor.glyph.width && editor.glyph.data[y * editor.glyph.width + x] {
                x += 1;
            }
            let px = origin.x + (origin_x + editor.glyph.left as f32 + start as f32) * cell;
            let py = origin.y + (editor.glyph.top as f32 + y as f32) * cell;
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(px, py),
                    Vec2::new((x - start) as f32 * cell, cell),
                ),
                0.0,
                Color32::BLACK,
            );
        }
    }

    if editor.show_phantom && phantom_available {
        // This text is painted in screen space at a fixed viewport position;
        // panning/zooming moves the bitmap underneath it, not the phantom.
        // Phantom size is fixed in screen space too; canvas zoom must not
        // scale it. 20 physical px per source pixel matches the default view.
        let font_size = (project.height as f32 * 20.0 / ppp).max(8.0);
        painter.text(
            rect.left_top() + Vec2::new(20.0, 20.0),
            Align2::LEFT_TOP,
            char::from_u32(editor.codepoint).unwrap_or(char::REPLACEMENT_CHARACTER),
            FontId::new(
                font_size,
                egui::FontFamily::Name(format!("source-han-{region}").into()),
            ),
            Color32::from_rgba_unmultiplied(35, 85, 210, 120),
        );
    }

    let pointer_pos = if interactive {
        ui.input(|i| i.pointer.hover_pos())
    } else {
        None
    };
    let hover_cell = pointer_pos.and_then(|pos| {
        if !rect.contains(pos) {
            return None;
        }
        let x = ((pos.x - origin.x) / cell).floor() as i32 - origin_x as i32;
        let y = ((pos.y - origin.y) / cell).floor() as i32;
        Some((x, y))
    });
    if let Some((x, y)) = hover_cell {
        if x >= 0 && y >= 0 && (x as f32) < units_w && (y as f32) < units_h {
            let cell_rect = egui::Rect::from_min_size(
                egui::pos2(
                    origin.x + (origin_x + x as f32) * cell,
                    origin.y + y as f32 * cell,
                ),
                Vec2::splat(cell),
            );
            painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            if editor.brush_mode
                && let Some(brush) = brush
            {
                let brush_rect = egui::Rect::from_min_size(
                    cell_rect.min,
                    Vec2::new(brush.width as f32 * cell, brush.height as f32 * cell),
                );
                painter.rect_stroke(
                    brush_rect,
                    0.0,
                    Stroke::new(2.0, ORANGE),
                    StrokeKind::Inside,
                );
            }
        }
    }

    if interactive {
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
        let secondary_pressed = ui.input(|i| i.pointer.secondary_pressed());
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let secondary_down = ui.input(|i| i.pointer.secondary_down());
        let active_down = primary_down || secondary_down;

        if let Some((x, y)) = hover_cell {
            let in_bounds = x >= 0 && y >= 0 && (x as f32) < units_w && (y as f32) < units_h;
            if in_bounds
                && editor.brush_mode
                && let Some(brush) = brush
            {
                if primary_pressed {
                    editor.record_history();
                }
                if primary_pressed || (primary_down && editor.last_brush_cell != Some((x, y))) {
                    brush.stamp(&mut editor.glyph, x, y);
                    editor.last_brush_cell = Some((x, y));
                    editor.dirty = true;
                }
                if secondary_pressed {
                    editor.record_history();
                    editor.glyph.set_pixel(x, y, false);
                    editor.dirty = true;
                }
            } else if in_bounds && (primary_pressed || secondary_pressed) {
                editor.record_history();
                let value = if secondary_pressed {
                    false
                } else {
                    !editor.glyph.get_pixel(x, y)
                };
                editor.drag_value = Some(value);
                editor.last_cell = None;
                editor.dirty = true;
            }
            if in_bounds
                && !editor.brush_mode
                && active_down
                && let Some(value) = editor.drag_value
                && editor.last_cell != Some((x, y))
            {
                editor.glyph.set_pixel(x, y, value);
                editor.last_cell = Some((x, y));
                editor.dirty = true;
            }
        }
        if !primary_down {
            editor.last_brush_cell = None;
        }
        if !active_down {
            editor.drag_value = None;
            editor.last_cell = None;
            editor.last_brush_cell = None;
        }
    } else {
        editor.drag_value = None;
        editor.last_cell = None;
        editor.last_brush_cell = None;
    }
}

fn next_pair_name(pairs: &[ReplacementPair]) -> String {
    for index in 1..=usize::MAX {
        let candidate = format!("替换 {index}");
        if !pairs
            .iter()
            .any(|pair| pair.display_name() == candidate.as_str())
        {
            return candidate;
        }
    }
    "替换".to_owned()
}

fn batch_stats<'a>(glyphs: impl Iterator<Item = &'a Glyph>, pair: &ReplacementPair) -> BatchStats {
    let mut stats = BatchStats::default();
    for glyph in glyphs {
        stats.add(match_count(glyph, pair));
    }
    stats
}

fn total_batch_stats(base: BatchStats, regional: BatchStats, include_regional: bool) -> BatchStats {
    if include_regional {
        BatchStats {
            glyphs: base.glyphs + regional.glyphs,
            matches: base.matches + regional.matches,
        }
    } else {
        base
    }
}

fn apply_pair_to_project(
    project: &mut FontProject,
    pair: &ReplacementPair,
    include_regional: bool,
) -> Result<BatchStats, String> {
    let mut stats = BatchStats::default();
    let base_keys: Vec<u32> = project.glyphs.keys().copied().collect();
    for codepoint in base_keys {
        let Some(glyph) = project.glyphs.get(&codepoint).cloned() else {
            continue;
        };
        if let Some(applied) = apply_pair(&glyph, pair) {
            project.save_glyph(codepoint, None, applied.glyph)?;
            stats.add(applied.matches);
        }
    }
    if include_regional {
        let regional_keys: Vec<(u32, String)> = project.regional_glyphs.keys().cloned().collect();
        for (codepoint, suffix) in regional_keys {
            let Some(glyph) = project
                .regional_glyphs
                .get(&(codepoint, suffix.clone()))
                .cloned()
            else {
                continue;
            };
            if let Some(applied) = apply_pair(&glyph, pair) {
                project.save_glyph(codepoint, Some(&suffix), applied.glyph)?;
                stats.add(applied.matches);
            }
        }
    }
    Ok(stats)
}

fn brush_from_reference(name: &str, reference: &GlyphReference) -> Brush {
    let selection = reference.selection;
    let mut brush = Brush::from_glyph_region(
        &reference.glyph,
        selection.x0,
        selection.y0,
        selection.x1,
        selection.y1,
    );
    brush.name = name.to_owned();
    brush.sanitize();
    brush
}

fn next_brush_name(brushes: &[Brush]) -> String {
    for index in 1..=usize::MAX {
        let candidate = format!("笔刷 {index}");
        if !brushes
            .iter()
            .any(|brush| brush.display_name() == candidate.as_str())
        {
            return candidate;
        }
    }
    "笔刷".to_owned()
}

fn draw_brush_editor(ui: &mut egui::Ui, brush: &mut Brush, max_side: f32) -> bool {
    let cell = (max_side / brush.width.max(brush.height).max(1) as f32)
        .floor()
        .clamp(2.0, 12.0);
    let size = Vec2::new(
        brush.width.max(1) as f32 * cell,
        brush.height.max(1) as f32 * cell,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::WHITE);
    for y in 0..brush.height {
        for x in 0..brush.width {
            let cell_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
                Vec2::splat(cell),
            );
            if brush.pixels[y * brush.width + x] {
                painter.rect_filled(cell_rect, 0.0, Color32::BLACK);
            }
            painter.rect_stroke(
                cell_rect,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(224, 227, 233)),
                StrokeKind::Inside,
            );
        }
    }
    let hovered_cell = ui.input(|i| i.pointer.hover_pos()).and_then(|pos| {
        if !rect.contains(pos) {
            return None;
        }
        let x = ((pos.x - rect.left()) / cell).floor() as usize;
        let y = ((pos.y - rect.top()) / cell).floor() as usize;
        (x < brush.width && y < brush.height).then_some((x, y))
    });
    let mut changed = false;
    if let Some((x, y)) = hovered_cell {
        let primary = response.clicked_by(egui::PointerButton::Primary)
            || (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()));
        let secondary = response.clicked_by(egui::PointerButton::Secondary)
            || (response.is_pointer_button_down_on() && ui.input(|i| i.pointer.secondary_down()));
        if primary && !brush.pixels[y * brush.width + x] {
            brush.pixels[y * brush.width + x] = true;
            changed = true;
        } else if secondary && brush.pixels[y * brush.width + x] {
            brush.pixels[y * brush.width + x] = false;
            changed = true;
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgb(190, 195, 205)),
        StrokeKind::Inside,
    );
    response.on_hover_text("左键绘制，右键擦除");
    changed
}

fn draw_glyph_reference_panel(
    ui: &mut egui::Ui,
    reference: &mut GlyphReference,
    source_label: &str,
    target_label: Option<&str>,
) -> (bool, bool) {
    let mut capture_source = false;
    let mut capture_target = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("当前字形").strong().size(16.0));
        ui.label(
            RichText::new(format!(
                "U+{:04X} {} · Region {} · {}×{}",
                reference.codepoint,
                char::from_u32(reference.codepoint).unwrap_or(char::REPLACEMENT_CHARACTER),
                reference.region,
                reference.glyph.width,
                reference.glyph.height
            ))
            .small()
            .color(MUTED),
        );
    });
    let glyph_width = reference.glyph.width.max(1);
    let glyph_height = reference.glyph.height.max(1);
    let max_side = 240.0;
    let cell = (max_side / glyph_width.max(glyph_height) as f32).clamp(4.0, 16.0);
    let grid_size = Vec2::new(glyph_width as f32 * cell, glyph_height as f32 * cell);
    ui.horizontal_top(|ui| {
        let (rect, response) = ui.allocate_exact_size(grid_size, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        for y in 0..glyph_height {
            for x in 0..glyph_width {
                let cell_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
                    Vec2::splat(cell),
                );
                let present = x < reference.glyph.width
                    && y < reference.glyph.height
                    && reference.glyph.data[y * reference.glyph.width + x];
                painter.rect_filled(
                    cell_rect,
                    0.0,
                    if present {
                        Color32::from_rgb(30, 34, 42)
                    } else {
                        Color32::from_rgb(252, 252, 253)
                    },
                );
                painter.rect_stroke(
                    cell_rect,
                    0.0,
                    Stroke::new(1.0, Color32::from_rgb(222, 225, 231)),
                    StrokeKind::Inside,
                );
            }
        }

        let selection = reference.selection;
        let selection_rect = egui::Rect::from_min_max(
            egui::pos2(
                rect.left() + selection.x0 as f32 * cell,
                rect.top() + selection.y0 as f32 * cell,
            ),
            egui::pos2(
                rect.left() + (selection.x1 + 1) as f32 * cell,
                rect.top() + (selection.y1 + 1) as f32 * cell,
            ),
        );
        painter.rect_filled(
            selection_rect,
            0.0,
            Color32::from_rgba_unmultiplied(43, 108, 176, 24),
        );
        painter.rect_stroke(
            selection_rect,
            0.0,
            Stroke::new(2.0, ACCENT),
            StrokeKind::Inside,
        );

        let hovered_cell = ui.input(|i| i.pointer.hover_pos()).and_then(|pos| {
            if !rect.contains(pos) {
                return None;
            }
            let x = ((pos.x - rect.left()) / cell).floor() as usize;
            let y = ((pos.y - rect.top()) / cell).floor() as usize;
            (x < glyph_width && y < glyph_height).then_some((x, y))
        });
        if let Some((x, y)) = hovered_cell {
            let cell_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
                Vec2::splat(cell),
            );
            painter.rect_stroke(cell_rect, 0.0, Stroke::new(1.0, ORANGE), StrokeKind::Inside);
            let pointer_down_on = response.is_pointer_button_down_on();
            if pointer_down_on && ui.input(|i| i.pointer.primary_pressed()) {
                reference.drag_start = Some((x, y));
                reference.selection = SelectionRect::new(x, y, x, y);
            } else if pointer_down_on && let Some((start_x, start_y)) = reference.drag_start {
                reference.selection = SelectionRect::new(start_x, start_y, x, y);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            reference.drag_start = None;
        }
        response.on_hover_text("拖动框选当前字形中的矩形区域");

        ui.add_space(10.0);
        ui.vertical(|ui| {
            let selection = reference.selection;
            ui.label(RichText::new("拖动框选要取用的区域").small().color(MUTED));
            ui.label(
                RichText::new(format!(
                    "选区 {}×{} @ ({}, {})",
                    selection.width(),
                    selection.height(),
                    selection.x0,
                    selection.y0
                ))
                .small()
                .color(MUTED),
            );
            if ui.button(source_label).clicked() {
                capture_source = true;
            }
            if let Some(label) = target_label
                && ui.button(label).clicked()
            {
                capture_target = true;
            }
            if ui.button("全选").clicked() {
                reference.select_all();
            }
            ui.label(
                RichText::new("从当前编辑缓冲区读取，包含未保存的修改。")
                    .small()
                    .color(MUTED),
            );
        });
    });
    (capture_source, capture_target)
}

fn draw_pattern_editor(
    ui: &mut egui::Ui,
    title: &str,
    matching: bool,
    pattern: &mut Pattern,
    brush: CellState,
) -> bool {
    let mut changed = false;
    ui.label(RichText::new(title).strong().size(16.0));
    ui.label(
        RichText::new(if matching {
            "# 必须有像素 · - 必须为空 · ? 不参与匹配"
        } else {
            "# 画上像素 · - 擦除像素 · ? 保持原样"
        })
        .small()
        .color(MUTED),
    );
    let mut width = pattern.width();
    let mut height = pattern.height();
    ui.horizontal(|ui| {
        ui.label("宽");
        let width_changed = ui
            .add(
                egui::DragValue::new(&mut width)
                    .speed(1.0)
                    .range(1..=replacement::MAX_PATTERN_SIDE),
            )
            .changed();
        ui.label("高");
        let height_changed = ui
            .add(
                egui::DragValue::new(&mut height)
                    .speed(1.0)
                    .range(1..=replacement::MAX_PATTERN_SIDE),
            )
            .changed();
        if width_changed || height_changed {
            pattern.resize(width, height);
            changed = true;
        }
        ui.label(
            RichText::new(format!("{}×{}", pattern.width(), pattern.height()))
                .small()
                .color(MUTED),
        );
    });

    let available = ui.available_width().max(40.0);
    // Keep both dimensions usable inside the modal; patterns can be tall
    // (for example 8×14 component captures), so cap the grid height too.
    let cell = ((available - 2.0) / pattern.width() as f32)
        .min(260.0 / pattern.height() as f32)
        .clamp(3.0, 30.0);
    let size = Vec2::new(
        pattern.width() as f32 * cell,
        pattern.height() as f32 * cell,
    );
    let (outer_rect, response) =
        ui.allocate_exact_size(Vec2::new(available, size.y), Sense::click_and_drag());
    let rect = egui::Rect::from_min_size(
        egui::pos2(
            outer_rect.left() + ((outer_rect.width() - size.x) * 0.5).max(0.0),
            outer_rect.top(),
        ),
        size,
    );
    let painter = ui.painter_at(outer_rect);
    painter.rect_filled(rect, 0.0, Color32::WHITE);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgb(190, 195, 205)),
        StrokeKind::Inside,
    );

    for y in 0..pattern.height() {
        for x in 0..pattern.width() {
            let cell_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
                Vec2::splat(cell),
            );
            let state = pattern.cell(x, y);
            let background = match state {
                CellState::Undefined => Color32::from_rgb(250, 250, 252),
                CellState::Present => Color32::from_rgb(30, 34, 42),
                CellState::Absent => Color32::from_rgb(250, 232, 232),
            };
            painter.rect_filled(cell_rect, 0.0, background);
            if state == CellState::Absent {
                let inset = (cell * 0.22).max(1.0);
                let red = Color32::from_rgb(190, 70, 70);
                painter.line_segment(
                    [
                        cell_rect.left_top() + Vec2::splat(inset),
                        cell_rect.right_bottom() - Vec2::splat(inset),
                    ],
                    Stroke::new(1.0, red),
                );
                painter.line_segment(
                    [
                        cell_rect.right_top() + Vec2::new(-inset, inset),
                        cell_rect.left_bottom() + Vec2::new(inset, -inset),
                    ],
                    Stroke::new(1.0, red),
                );
            }
            painter.rect_stroke(
                cell_rect,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(218, 221, 228)),
                StrokeKind::Inside,
            );
        }
    }

    let hovered_cell = ui.input(|i| i.pointer.hover_pos()).and_then(|pos| {
        if !rect.contains(pos) {
            return None;
        }
        let x = ((pos.x - rect.left()) / cell).floor() as usize;
        let y = ((pos.y - rect.top()) / cell).floor() as usize;
        (x < pattern.width() && y < pattern.height()).then_some((x, y))
    });
    if let Some((x, y)) = hovered_cell {
        let cell_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + x as f32 * cell, rect.top() + y as f32 * cell),
            Vec2::splat(cell),
        );
        painter.rect_stroke(cell_rect, 0.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        let pointer_down_on = response.is_pointer_button_down_on();
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let secondary_down = ui.input(|i| i.pointer.secondary_down());
        let desired = if pointer_down_on && secondary_down {
            Some(CellState::Undefined)
        } else if pointer_down_on && primary_down {
            Some(brush)
        } else {
            None
        };
        if let Some(desired) = desired
            && pattern.cell(x, y) != desired
        {
            pattern.set_cell(x, y, desired);
            changed = true;
        }
    }
    response.on_hover_text("左键使用当前画笔，右键恢复为未定义");
    changed
}

fn load_prefs(root: &Path) -> UiPrefs {
    let path = root.join("gui/.state.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_prefs(root: &Path, prefs: &UiPrefs) -> Result<(), String> {
    let path = root.join("gui/.state.json");
    let text = serde_json::to_string_pretty(prefs).map_err(|err| err.to_string())?;
    std::fs::write(&path, format!("{text}\n")).map_err(|err| format!("{}: {err}", path.display()))
}

fn load_phantom_fonts(ctx: &egui::Context, root: &Path) -> HashSet<String> {
    let mut loaded = HashSet::new();
    let fonts: [(&str, &str); 5] = [
        ("SC", "SourceHanSansSC-VF.ttf"),
        ("TC", "SourceHanSansTC-VF.ttf"),
        ("HC", "SourceHanSansHC-VF.ttf"),
        ("J", "SourceHanSansJ-VF.ttf"),
        ("K", "SourceHanSansK-VF.ttf"),
    ];
    for (region, file) in fonts {
        let path = root.join("gui/assets/fonts").join(file);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = format!("source-han-{region}");
                ctx.add_font(egui::FontInsert::new(
                    &name,
                    egui::FontData::from_owned(bytes),
                    vec![egui::InsertFontFamily {
                        family: egui::FontFamily::Name(name.clone().into()),
                        priority: egui::FontPriority::Highest,
                    }],
                ));
                loaded.insert(region.to_owned());
            }
            Err(err) => eprintln!("phantom font {}: {err}", path.display()),
        }
    }
    loaded
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("Tumbled Font Editor"),
        ..Default::default()
    };
    eframe::run_native(
        "Tumbled Font Editor",
        options,
        Box::new(|cc| {
            let mut app = TumbledApp::new(cc);
            app.apply_cli();
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod replacement_batch_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn solid_glyph() -> Glyph {
        Glyph {
            advance: 4,
            top: 0,
            left: 0,
            width: 2,
            height: 1,
            data: vec![true, false],
        }
    }

    #[test]
    fn batch_apply_updates_base_and_regional_files() {
        let dir = std::env::temp_dir().join(format!(
            "tumbled-gui-replacement-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("glyphs")).unwrap();
        let pair = ReplacementPair {
            name: "test".to_owned(),
            source: Pattern::from_rows(&["#"]),
            target: Pattern::from_rows(&["###"]),
        };
        let mut project = FontProject {
            dir: dir.clone(),
            name: "TUMBLED_TEST".to_owned(),
            height: 16,
            wildcard_codepoint: 9647,
            ref_top: 0,
            glyphs: BTreeMap::from([
                (1, solid_glyph()),
                (
                    2,
                    Glyph {
                        advance: 4,
                        top: 0,
                        left: 0,
                        width: 0,
                        height: 0,
                        data: Vec::new(),
                    },
                ),
            ]),
            regional_glyphs: BTreeMap::from([((3, "TC".to_owned()), solid_glyph())]),
            default_advance: 4,
        };
        let stats = apply_pair_to_project(&mut project, &pair, true).unwrap();
        assert_eq!(stats.glyphs, 2);
        assert_eq!(stats.matches, 2);
        assert_eq!(project.glyphs[&1].width, 3);
        assert!(dir.join("glyphs/1.txt").is_file());
        assert!(!dir.join("glyphs/2.txt").is_file());
        assert!(dir.join("glyphs/3-TC.txt").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn glyph_reference_captures_selected_pixels() {
        let glyph = Glyph {
            advance: 3,
            top: 0,
            left: 0,
            width: 3,
            height: 3,
            data: vec![true, false, false, false, true, true, false, false, false],
        };
        let mut reference = GlyphReference::new(0x4E00, "SC".to_owned(), glyph);
        reference.selection = SelectionRect::new(1, 0, 2, 1);
        let pattern = reference.pattern_from_selection();
        assert_eq!(pattern.width(), 2);
        assert_eq!(pattern.height(), 2);
        assert_eq!(pattern.rows, vec!["--".to_owned(), "##".to_owned()]);
    }

    #[test]
    fn undo_redo_round_trips_glyph_and_dirty() {
        let mut editor =
            GlyphEditor::new(0x4E00, "SC".to_owned(), None, Glyph::new_blank(16), false);
        editor.record_history();
        editor.glyph.set_pixel(1, 1, true);
        editor.dirty = true;
        assert!(editor.can_undo());
        assert!(editor.undo());
        assert_eq!(editor.glyph.width, 0);
        assert!(!editor.dirty);
        assert!(editor.can_redo());
        assert!(editor.redo());
        assert!(editor.glyph.get_pixel(1, 1));
        assert!(editor.dirty);
    }
}

#[cfg(test)]
mod goto_tests {
    use super::*;

    #[test]
    fn parses_goto_queries() {
        assert_eq!(parse_codepoint_query("身"), Some(0x8EAB));
        assert_eq!(parse_codepoint_query("U+8EAB"), Some(0x8EAB));
        assert_eq!(parse_codepoint_query("u+4e00"), Some(0x4E00));
        assert_eq!(parse_codepoint_query("0x4E2D"), Some(0x4E2D));
        assert_eq!(parse_codepoint_query("20013"), Some(0x4E2D));
        assert_eq!(parse_codepoint_query("4E00"), Some(0x4E00));
        assert_eq!(parse_codepoint_query("  8EAB  "), Some(0x8EAB));
        assert_eq!(parse_codepoint_query(""), None);
        assert_eq!(parse_codepoint_query("not-a-codepoint"), None);
        assert_eq!(parse_codepoint_query("U+110000"), None);
    }
}

#[cfg(test)]
mod script_marked_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn glyph(width: usize, data: Vec<bool>) -> Glyph {
        Glyph {
            advance: 4,
            top: 0,
            left: 0,
            width,
            height: 1,
            data,
        }
    }

    #[test]
    fn script_marked_uses_selected_region_variant() {
        let root = std::env::temp_dir().join(format!(
            "tumbled-gui-script-marked-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("script")).unwrap();
        std::fs::write(
            root.join("script/test.rhai"),
            r###"fn indicate(unicode, mapping, text) {
    let lines = text.split("\n");
    lines.len() >= 2 && lines[1] == "##"
}"###,
        )
        .unwrap();
        let scripts = ScriptStore::load(&root);
        let project = FontProject {
            dir: root.clone(),
            name: "TUMBLED_TEST".to_owned(),
            height: 16,
            wildcard_codepoint: 9647,
            ref_top: 0,
            glyphs: BTreeMap::from([(1, glyph(1, vec![true])), (2, glyph(2, vec![true, true]))]),
            regional_glyphs: BTreeMap::from([((1, "TC".to_owned()), glyph(2, vec![true, true]))]),
            default_advance: 4,
        };
        let mut mapping = RegionalMapping::default();
        mapping.variants.insert(
            "1".to_owned(),
            BTreeMap::from([("TC".to_owned(), "TC".to_owned())]),
        );
        assert!(!script_marked(
            &project, &mapping, &scripts, 1, "test", "SC"
        ));
        assert!(script_marked(&project, &mapping, &scripts, 1, "test", "TC"));
        assert!(script_marked(&project, &mapping, &scripts, 2, "test", "SC"));
        assert!(!script_marked(
            &project, &mapping, &scripts, 3, "test", "SC"
        ));
        let _ = std::fs::remove_dir_all(&root);
    }
}
