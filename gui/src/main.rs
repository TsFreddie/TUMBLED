mod ignore;
mod model;
mod pages;

use eframe::egui::{
    self, Align, Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use model::{FontProject, Glyph, ProjectEntry, find_project_root, scan_projects};
use pages::{Page, PageCategory, load_pages};
use std::path::PathBuf;

const ACCENT: Color32 = Color32::from_rgb(43, 108, 176);
const GREEN: Color32 = Color32::from_rgb(38, 145, 84);
const ORANGE: Color32 = Color32::from_rgb(196, 124, 28);
const RED: Color32 = Color32::from_rgb(190, 70, 70);
const MUTED: Color32 = Color32::from_rgb(110, 116, 128);

struct TumbledApp {
    root: PathBuf,
    projects: Vec<ProjectEntry>,
    pages: Vec<Page>,
    thumb_scale: u32,
    current: Option<FontProject>,
    current_page: usize,
    editor: Option<GlyphEditor>,
    status: String,
}

struct GlyphEditor {
    codepoint: u32,
    glyph: Glyph,
    zoom: f32,
    pan: Vec2,
    show_grid: bool,
    dirty: bool,
    drag_value: Option<bool>,
    last_cell: Option<(i32, i32)>,
    panning: bool,
}

impl GlyphEditor {
    fn new(codepoint: u32, glyph: Glyph) -> Self {
        Self {
            codepoint,
            glyph,
            zoom: 20.0,
            pan: Vec2::new(24.0, 24.0),
            show_grid: true,
            dirty: false,
            drag_value: None,
            last_cell: None,
            panning: false,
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
        let status = if projects.is_empty() {
            format!("在 {} 下没有找到字体项目", root.display())
        } else {
            format!("{} 个字体项目 · {} 个 page", projects.len(), pages.len())
        };
        Self {
            root,
            projects,
            pages,
            thumb_scale: 2,
            current: None,
            current_page: 0,
            editor: None,
            status,
        }
    }

    fn open_project(&mut self, entry: &ProjectEntry) {
        match FontProject::load(&entry.dir) {
            Ok(project) => {
                self.status = format!("已打开 {}：{} 个字形", project.name, project.glyphs.len());
                self.current = Some(project);
                self.current_page = 0;
                self.editor = None;
            }
            Err(err) => self.status = format!("打开项目失败：{err}"),
        }
    }

    fn open_glyph(&mut self, codepoint: u32) {
        let Some(project) = &self.current else {
            return;
        };
        let glyph = project
            .glyph(codepoint)
            .cloned()
            .unwrap_or_else(|| Glyph::new_blank(project.default_advance));
        self.editor = Some(GlyphEditor::new(codepoint, glyph));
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
        if let Some(index) = args.iter().position(|arg| arg == "--glyph") {
            if let Some(value) = args.get(index + 1) {
                if let Ok(codepoint) = value.parse::<u32>() {
                    self.open_glyph(codepoint);
                }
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
                });
                ui.add_space(4.0);
            });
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
                                let covered = project.coverage(page);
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
        let covered = project.coverage(page);
        let total = page.codepoints.len();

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
                page.codepoints.first().copied().unwrap_or(0)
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
        let rows = page.codepoints.len().div_ceil(columns);
        let mut open: Option<u32> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, cell + gap, rows, |ui, row_range| {
                ui.spacing_mut().item_spacing.x = gap;
                for row in row_range {
                    ui.horizontal(|ui| {
                        for column in 0..columns {
                            let index = row * columns + column;
                            let Some(&codepoint) = page.codepoints.get(index) else {
                                break;
                            };
                            let response =
                                draw_char_cell(ui, project, codepoint, cell, thumb_scale_f);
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
                        ui.label(
                            RichText::new(format!("缩放：{:.0} px / 像素", editor.zoom))
                                .small()
                                .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("重置视图").clicked() {
                                editor.zoom = 20.0;
                                editor.pan = Vec2::new(24.0, 24.0);
                            }
                            ui.label(RichText::new("滚轮缩放 · 中键拖动").small().color(MUTED));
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

        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            draw_editor_canvas(ui, project, &mut editor);
        });

        if let Some(message) = ref_message {
            self.status = message;
        }

        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            save = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }

        if save {
            match project.save_glyph(editor.codepoint, editor.glyph.clone()) {
                Ok(()) => {
                    editor.dirty = false;
                    editor.glyph.normalize();
                    self.status = format!(
                        "已保存 fonts/{}/glyphs/{}.txt",
                        project.name, editor.codepoint
                    );
                }
                Err(err) => self.status = format!("保存字形失败：{err}"),
            }
        }

        if close {
            if editor.dirty {
                match project.save_glyph(editor.codepoint, editor.glyph.clone()) {
                    Ok(()) => {
                        editor.dirty = false;
                        self.status = format!(
                            "已保存 fonts/{}/glyphs/{}.txt",
                            project.name, editor.codepoint
                        );
                    }
                    Err(err) => {
                        self.status = format!("保存字形失败：{err}");
                        self.editor = Some(editor);
                        return;
                    }
                }
            }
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

fn coverage_color(covered: usize, total: usize) -> Color32 {
    if total > 0 && covered == total {
        GREEN
    } else if covered == 0 {
        RED
    } else {
        ORANGE
    }
}

fn draw_char_cell(
    ui: &mut egui::Ui,
    project: &FontProject,
    codepoint: u32,
    size: f32,
    scale: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    let ppp = ui.ctx().pixels_per_point();
    let color = if let Some(glyph) = project.glyph(codepoint) {
        painter.rect_filled(rect, 4.0, Color32::WHITE);
        paint_glyph_pixel_perfect(
            painter,
            rect.shrink(5.0 / ppp),
            project,
            glyph,
            scale,
            ppp,
            Color32::BLACK,
        );
        Color32::from_rgb(220, 230, 220)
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
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    response.on_hover_text(format!(
        "U+{:04X}  {}",
        codepoint,
        char::from_u32(codepoint).unwrap_or(char::REPLACEMENT_CHARACTER)
    ))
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

fn draw_editor_canvas(ui: &mut egui::Ui, project: &FontProject, editor: &mut GlyphEditor) {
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
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let step = if scroll > 0.0 { 1.0 } else { -1.0 };
                let old_zoom = editor.zoom;
                let new_zoom = (old_zoom + step).clamp(6.0, 64.0).round();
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
    let origin = snap_to_pixel(rect.min + editor.pan, ppp);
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
