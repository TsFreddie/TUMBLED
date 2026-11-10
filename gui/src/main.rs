mod candidates;
mod ignore;
mod model;
mod pages;
mod regional;
mod scripts;

use candidates::CandidateStore;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use model::{FontProject, Glyph, ProjectEntry, find_project_root, scan_projects};
use pages::{Page, PageCategory, load_pages};
use regional::RegionalMapping;
use scripts::ScriptStore;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const ACCENT: Color32 = Color32::from_rgb(43, 108, 176);
const GREEN: Color32 = Color32::from_rgb(38, 145, 84);
const ORANGE: Color32 = Color32::from_rgb(196, 124, 28);
const RED: Color32 = Color32::from_rgb(190, 70, 70);
const MUTED: Color32 = Color32::from_rgb(110, 116, 128);
const SCRIPT_MARK: Color32 = Color32::from_rgb(105, 88, 190);

#[derive(Default, Serialize, Deserialize)]
struct UiPrefs {
    show_phantom: bool,
}

#[derive(Clone)]
struct EditorView {
    zoom: f32,
    pan: Vec2,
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
    script_page_marks: HashMap<(String, String, usize), HashSet<u32>>,
    glyph_clipboard: Option<Glyph>,
    editor_views: HashMap<String, EditorView>,
    current_page: usize,
    editor: Option<GlyphEditor>,
    status: String,
}

#[derive(Clone)]
struct EditorSnapshot {
    glyph: Glyph,
    dirty: bool,
    show_grid: bool,
    show_phantom: bool,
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
        }
    }

    fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            glyph: self.glyph.clone(),
            dirty: self.dirty,
            show_grid: self.show_grid,
            show_phantom: self.show_phantom,
        }
    }

    fn restore(&mut self, snapshot: EditorSnapshot) {
        self.glyph = snapshot.glyph;
        self.dirty = snapshot.dirty;
        self.show_grid = snapshot.show_grid;
        self.show_phantom = snapshot.show_phantom;
        self.drag_value = None;
        self.last_cell = None;
        self.panning = false;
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
        let show_phantom = load_prefs(&root).show_phantom;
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
                self.editor = None;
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
            let _ = save_prefs(&self.root, &UiPrefs { show_phantom: true });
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
        let region_key = ui.input(|i| {
            [
                (egui::Key::Num1, "SC"),
                (egui::Key::Num2, "TC"),
                (egui::Key::Num3, "HC"),
                (egui::Key::Num4, "J"),
                (egui::Key::Num5, "K"),
            ]
            .into_iter()
            .find_map(|(key, region)| i.key_pressed(key).then_some(region))
        });
        if let Some(region) = region_key {
            self.region = region.to_owned();
        }
        let current_region = self.region.clone();
        let script_names = self.scripts.names();
        let mut selected_script = self.active_script.clone();
        let mut only_marked = self.only_marked;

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
                ui.add_space(4.0);
            });
        }

        if let Some(region) = new_region {
            self.region = region;
        }
        self.active_script = selected_script;
        self.only_marked = self.active_script.is_some() && only_marked;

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

        egui::CentralPanel::default().show(ui, |ui| {
            self.draw_page(ui);
        });

        if let Some(message) = ref_message {
            self.status = message;
        }
        if let Some(index) = select_page {
            self.current_page = index;
        }
        if go_home {
            self.current = None;
            self.current_page = 0;
            self.editor = None;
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
        let script_for_page = self.active_script.clone();
        let mut visible_codepoints = page.codepoints.clone();
        if self.only_marked {
            if let Some(script) = script_for_page.as_deref() {
                let cache_key = (project.name.clone(), script.to_owned(), self.current_page);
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
                            let marked = if let Some(script) = active_script.as_deref() {
                                let mapping = regional.variants_for(codepoint);
                                let text = project
                                    .glyph(codepoint)
                                    .map(Glyph::to_text)
                                    .unwrap_or_default();
                                scripts.indicate(script, codepoint, &mapping, &text)
                            } else {
                                false
                            };
                            let response = draw_char_cell(
                                ui,
                                project,
                                codepoint,
                                glyph,
                                regional_missing,
                                marked,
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
        let Some(project) = self.current.as_mut() else {
            self.editor = Some(editor);
            return;
        };

        let mut close = false;
        let mut save = false;
        let mut ref_message: Option<String> = None;
        let mut phantom_changed = false;
        let mut switch_region: Option<String> = None;
        let region_key = ui.input(|i| {
            [
                (egui::Key::Num1, "SC"),
                (egui::Key::Num2, "TC"),
                (egui::Key::Num3, "HC"),
                (egui::Key::Num4, "J"),
                (egui::Key::Num5, "K"),
            ]
            .into_iter()
            .find_map(|(key, region)| i.key_pressed(key).then_some(region))
        });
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
                });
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
                        if let Some(value) =
                            self.regional.value_for(editor.codepoint, &editor.region)
                        {
                            ui.label(
                                RichText::new(format!("mapping：{value}"))
                                    .small()
                                    .color(MUTED),
                            );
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
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.advance)
                                            .speed(1.0)
                                            .range(1..=256),
                                    )
                                    .changed()
                                {
                                    editor.dirty = true;
                                }
                                ui.end_row();
                                ui.label("Top");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.top)
                                            .speed(1.0)
                                            .range(-128..=128),
                                    )
                                    .changed()
                                {
                                    editor.dirty = true;
                                }
                                ui.end_row();
                                ui.label("Left");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut editor.glyph.left)
                                            .speed(1.0)
                                            .range(-128..=128),
                                    )
                                    .changed()
                                {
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
            draw_editor_canvas(ui, project, &mut editor, &editor_region, phantom_available);
        });

        if let Some(message) = ref_message {
            self.status = message;
        }

        let command = ui.input(|i| i.modifiers.command);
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
        if phantom_changed {
            self.show_phantom = editor.show_phantom;
            let _ = save_prefs(
                &self.root,
                &UiPrefs {
                    show_phantom: self.show_phantom,
                },
            );
        }

        if !command && ui.input(|i| i.key_pressed(egui::Key::Z)) {
            let region = editor.region.clone();
            if region == self.regional.base {
                self.status = "SC 是基础字形，没有 regional mapping 可以切换".to_owned();
            } else {
                let old_mapping = self.regional.clone();
                if let Some(new_value) = self.regional.toggle_weak(editor.codepoint, &region) {
                    if let Err(err) = self.regional.save(&self.root.join("regional_mapping.json")) {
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
                    self.status = format!("U+{:04X} 没有 {} 的 mapping", editor.codepoint, region);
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
            self.editor = None;
            return;
        }

        self.editor = Some(editor);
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

fn coverage_color(covered: usize, total: usize) -> Color32 {
    if total > 0 && covered == total {
        GREEN
    } else if covered == 0 {
        RED
    } else {
        ORANGE
    }
}

fn script_marked(
    project: &FontProject,
    regional: &RegionalMapping,
    scripts: &ScriptStore,
    codepoint: u32,
    script: &str,
) -> bool {
    let mapping = regional.variants_for(codepoint);
    let text = project
        .glyph(codepoint)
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
    marked: bool,
    size: f32,
    scale: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    let ppp = ui.ctx().pixels_per_point();
    let border = if let Some(glyph) = glyph {
        let background = if regional_missing {
            Color32::from_rgb(255, 243, 224)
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
        }
        if marked {
            SCRIPT_MARK
        } else if regional_missing {
            ORANGE
        } else {
            Color32::from_rgb(220, 230, 220)
        }
    } else {
        painter.rect_filled(rect, 4.0, Color32::from_rgb(252, 240, 240));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "·",
            FontId::proportional(size * 0.45),
            Color32::from_rgb(190, 170, 170),
        );
        Color32::from_rgb(240, 220, 220)
    };
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, border), StrokeKind::Inside);
    let mut title = if regional_missing {
        format!(
            "U+{:04X}  {} · 该地区字形缺失，当前显示 SC 版本",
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
    response.on_hover_text(title)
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
) {
    let units_h = (project.height + project.height / 2).max(1) as f32;
    let min_w = (project.default_advance + 8).max(project.height).max(16) as f32;
    let glyph_right = (editor.glyph.left + editor.glyph.width as i32 + 2).max(0) as f32;
    let units_w = min_w.max(glyph_right);

    // The canvas is a fixed viewport. The Scene-like pan/zoom is done by hand
    // so the mouse wheel can zoom around the cursor and the middle button can
    // drag the view without any scrollbars.
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());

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

    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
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
        }
    }

    let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let secondary_pressed = ui.input(|i| i.pointer.secondary_pressed());
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let secondary_down = ui.input(|i| i.pointer.secondary_down());
    let active_down = primary_down || secondary_down;

    if let Some((x, y)) = hover_cell {
        if (primary_pressed || secondary_pressed)
            && x >= 0
            && y >= 0
            && (x as f32) < units_w
            && (y as f32) < units_h
        {
            let value = if secondary_pressed {
                false
            } else {
                !editor.glyph.get_pixel(x, y)
            };
            editor.drag_value = Some(value);
            editor.last_cell = None;
            editor.dirty = true;
        }
        if active_down {
            if let Some(value) = editor.drag_value {
                if editor.last_cell != Some((x, y)) {
                    editor.glyph.set_pixel(x, y, value);
                    editor.last_cell = Some((x, y));
                    editor.dirty = true;
                }
            }
        }
    }
    if !active_down {
        editor.drag_value = None;
        editor.last_cell = None;
    }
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
