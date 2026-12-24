use crate::language::tr;
use crate::{
    desk::{Command, Tool, Workspace},
    view::View,
};
use egui::{
    Align2, Button, Color32, FontId, Pos2, Rect, RichText, Stroke, TextureId, Ui, pos2, vec2,
};
pub const STRIP: f32 = 114.;
pub const TOP: f32 = 52.;
pub const BOTTOM: f32 = 32.;
const BG: Color32 = Color32::from_rgb(17, 20, 25);
pub const PANEL: Color32 = Color32::from_rgb(31, 39, 43);
pub const ACCENT: Color32 = Color32::from_rgb(0, 200, 255);
// Default theme in Config.ts and SettingWindow.scss (.switch, --color-primary).
const PRIMARY: Color32 = Color32::from_rgb(10, 178, 255);
const MUTED: Color32 = Color32::from_rgb(163, 175, 191);
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Open,
    Prev,
    Next,
    Fit,
    Actual,
    ZoomIn,
    ZoomOut,
    Rotate,
    Pixel,
    Full,
    Pause,
    Background,
    Help,
    Settings,
    ToggleGpu,
    Tools,
    Details,
    Gallery,
    GallerySort,
    GalleryLayout,
    Pick(usize),
    Dismiss,
    Tool(Tool),
    Run(Command),
    Save,
    MirrorX,
    MirrorY,
    CounterClockwise,
    ResetView,
    Pin,
}
pub struct Panel<'a> {
    pub v: View,
    pub texture: Option<TextureId>,
    pub empty: bool,
    pub message: &'a str,
    pub info: String,
    pub index: String,
    pub backend: &'a str,
    pub animated: bool,
    pub paused: bool,
    pub settings: bool,
    pub menu: bool,
    pub meta: Option<&'a [(String, String)]>,
    pub notice: &'a str,
    pub note: &'a str,
    pub cpu: bool,
    pub software: bool,
    pub full: bool,
    pub light: bool,
    pub help: bool,
    pub hq: bool,
}
fn system_font() -> Option<&'static [u8]> {
    use std::{fs::File, os::windows::fs::OpenOptionsExt, sync::OnceLock};
    // Keep one read-only mapping and guard it against writers for the entire
    // process. FontData::from_owned otherwise copies the full TTC into FontVec.
    static FONT: OnceLock<Option<(File, memmap2::Mmap)>> = OnceLock::new();
    FONT.get_or_init(|| {
        let win = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let dir = std::path::PathBuf::from(win).join("Fonts");
        ["msjh.ttc", "msyh.ttc", "msgothic.ttc"]
            .into_iter()
            .find_map(|name| {
                let file = File::options()
                    .read(true)
                    .share_mode(1 | 4)
                    .open(dir.join(name))
                    .ok()?;
                // FILE_SHARE_READ | FILE_SHARE_DELETE allows font replacement, but
                // no in-place writes to the open file backing this immutable slice.
                let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
                Some((file, map))
            })
    })
    .as_ref()
    .map(|(_, m)| &m[..])
}
pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    if let Some(b) = system_font() {
        f.font_data
            .insert("cjk".into(), egui::FontData::from_static(b).into());
        f.families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .push("cjk".into());
    }
    ctx.set_fonts(f);
    ctx.style_mut(|s| {
        s.animation_time = 0.;
        s.visuals.override_text_color = Some(Color32::from_rgb(226, 232, 236));
        s.visuals.selection.bg_fill = Color32::from_rgb(11, 89, 118);
        s.visuals.widgets.inactive.bg_fill = Color32::from_rgb(42, 54, 61);
        s.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 54, 61);
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(53, 65, 78);
        s.spacing.interact_size.y = 24.;

        s.visuals.widgets.hovered.bg_fill = Color32::from_rgb(53, 65, 78);
        s.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    });
}
fn txt(ui: &Ui, p: Pos2, anchor: Align2, s: &str, size: f32, c: Color32) {
    ui.painter()
        .text(p, anchor, s, FontId::proportional(size), c);
}
fn button(ui: &mut Ui, rect: Rect, s: &str, active: bool, tip: &str) -> bool {
    let b = Button::new(
        RichText::new(s)
            .size(15.)
            .color(if active { BG } else { WHITE }),
    )
    .corner_radius(7.);
    let b = if active {
        b.fill(ACCENT)
    } else {
        b.frame_when_inactive(false)
    };
    ui.put(rect, b).on_hover_text(tip).clicked()
}

pub fn toggle_switch(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    label: &str,
    on: bool,
) -> egui::Response {
    let response = ui
        .interact(rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, label));
    let radius = rect.height() * 0.5;
    if on {
        ui.painter().rect_filled(rect, radius, PRIMARY);
    } else {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, Color32::from_white_alpha(102)),
            egui::StrokeKind::Inside,
        );
    }
    if response.has_focus() || response.hovered() {
        ui.painter().rect_stroke(
            rect.expand(2.),
            radius + 2.,
            Stroke::new(1.0_f32, WHITE),
            egui::StrokeKind::Outside,
        );
    }
    let offset = (rect.width() - rect.height()) * 0.5;
    ui.painter().circle_filled(
        rect.center() + vec2(if on { offset } else { -offset }, 0.),
        radius * 0.5,
        WHITE,
    );
    response
}
impl Panel<'_> {
    pub fn paint(&self, ctx: &egui::Context, mut browser: Option<Workspace<'_>>) -> Option<Action> {
        use crate::desk::Tool as T;
        use Action::*;
        let mut action = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(if self.software {
                Color32::TRANSPARENT
            } else {
                BG
            }))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let w = r.width();
                let h = r.height();
                let canvas = if self.full {
                    r
                } else {
                    Rect::from_min_max(pos2(0., TOP), pos2(w, h - BOTTOM))
                };
                let mut image_canvas = canvas;
                if browser.as_ref().is_some_and(|b| b.gallery.rail) {
                    image_canvas.min.x += STRIP;
                }
                if self.light && !self.software && self.texture.is_some() {
                    ui.painter()
                        .rect_filled(image_canvas, 0., Color32::from_rgb(226, 231, 237));
                }
                if let Some(t) = self.texture {
                    ui.painter().image(
                        t,
                        image_canvas,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                } else if self.empty {
                    let c = canvas.center();
                    let logo = Rect::from_center_size(c - vec2(0., 85.), vec2(82., 64.));
                    ui.painter().rect_filled(
                        logo.translate(vec2(7., -7.)),
                        12.,
                        Color32::from_rgb(22, 73, 94),
                    );
                    ui.painter().rect_filled(logo, 12., ACCENT);
                    let a = logo.left_top();
                    ui.painter().circle_filled(a + vec2(58., 17.), 6., BG);
                    for pts in [
                        [(9., 54.), (30., 21.), (54., 54.)],
                        [(36., 54.), (56., 33.), (73., 54.)],
                    ] {
                        ui.painter().add(egui::Shape::convex_polygon(
                            pts.map(|(x, y)| a + vec2(x, y)).to_vec(),
                            BG,
                            Stroke::NONE,
                        ));
                    }
                    txt(
                        ui,
                        c - vec2(0., 19.),
                        Align2::CENTER_CENTER,
                        "Tiefsee Rust",
                        30.,
                        WHITE,
                    );
                    txt(
                        ui,
                        c + vec2(0., 20.),
                        Align2::CENTER_CENTER,
                        tr("拖放圖片、影片、文件或壓縮檔，或按 O 選擇檔案"),
                        16.,
                        MUTED,
                    );
                    if button(
                        ui,
                        Rect::from_center_size(c + vec2(0., 76.), vec2(146., 40.)),
                        tr("開啟檔案"),
                        true,
                        "O",
                    ) {
                        action = Some(Open)
                    }
                } else {
                    let rect =
                        Rect::from_center_size(canvas.center(), vec2((w - 40.).min(680.), 88.));
                    ui.painter().rect_filled(rect, 12., PANEL);
                    let line = self
                        .message
                        .chars()
                        .take((rect.width() / 16.) as usize)
                        .collect::<String>();
                    txt(
                        ui,
                        rect.center() - vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        &line,
                        15.,
                        WHITE,
                    );
                    txt(
                        ui,
                        rect.center() + vec2(0., 17.),
                        Align2::CENTER_CENTER,
                        tr("O  開啟檔案       ←  →  切換檔案"),
                        13.,
                        MUTED,
                    );
                }
                if !self.full {
                    ui.painter().rect_filled(
                        Rect::from_min_size(Pos2::ZERO, vec2(w, TOP)),
                        0.,
                        PANEL,
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(pos2(0., h - BOTTOM), vec2(w, BOTTOM)),
                        0.,
                        PANEL,
                    );
                    use crate::icons::Icon as I;
                    let file_view = browser
                        .as_ref()
                        .is_some_and(|b| b.desk.doc.is_some() || b.desk.video.is_some());
                    let doc = browser.as_ref().is_some_and(|b| b.desk.doc.is_some());
                    let active = browser.as_ref().and_then(|b| b.desk.tool);
                    let gallery = browser.as_ref().is_some_and(|b| b.gallery.visible);
                    let mut x = 10.;
                    let step = if w < 840. { 32. } else { 37. };
                    let mut toolbar = vec![
                        (I::Menu, Tools, self.menu, tr("功能選單  M / 右鍵")),
                        (
                            I::Panel,
                            Tool(T::Panels),
                            active == Some(T::Panels),
                            tr("檔案與資料夾  F4"),
                        ),
                        (
                            I::Favorite,
                            Tool(T::Favorites),
                            active == Some(T::Favorites),
                            tr("收藏  Ctrl+D"),
                        ),
                        (I::Previous, Prev, false, tr("上一張  ←")),
                        (I::Next, Next, false, tr("下一張  →")),
                        (I::Open, Open, false, tr("開啟檔案  O")),
                        (
                            I::Sort,
                            Tool(T::Sort),
                            active == Some(T::Sort),
                            tr("檔案排序"),
                        ),
                        (
                            I::Copy,
                            Tool(T::Copy),
                            active == Some(T::Copy),
                            tr("複製與剪貼簿"),
                        ),
                        (
                            I::Files,
                            Tool(T::Files),
                            active == Some(T::Files),
                            tr("檔案操作  F2"),
                        ),
                    ];
                    if doc {
                        toolbar.push((I::Save, Save, false, tr("儲存文件  Ctrl+S")))
                    }
                    if !file_view {
                        if w >= 825. {
                            toolbar.push((
                                I::Search,
                                Tool(T::Search),
                                active == Some(T::Search),
                                tr("線上搜圖"),
                            ))
                        }
                        toolbar.extend([
                            (I::Grid, Gallery, gallery, tr("大量瀏覽  G")),
                            (I::Info, Details, self.meta.is_some(), tr("圖片資訊  I")),
                            (I::Turn, Rotate, false, tr("順時針旋轉  R")),
                            (I::Fit, Fit, self.v.fit, tr("符合視窗  0")),
                        ]);
                        if w >= 825. {
                            toolbar.extend([
                                (I::ZoomOut, ZoomOut, false, tr("縮小  −")),
                                (I::ZoomIn, ZoomIn, false, tr("放大  ＋")),
                            ]);
                        }
                        if self.animated && w >= 880. {
                            toolbar.push((
                                if self.paused { I::Play } else { I::Pause },
                                Pause,
                                false,
                                tr("播放 / 暫停  Space"),
                            ))
                        }
                    }
                    if let Some(b) = &browser {
                        b.desk.prefs.controls.organize(&mut toolbar);
                    }
                    for (icon, cmd, selected, tip) in toolbar {
                        if icon.button(
                            ui,
                            Rect::from_min_size(pos2(x, 8.), vec2(step - 2., 36.)),
                            tip,
                            selected,
                        ) {
                            action = Some(cmd)
                        }
                        x += step;
                    }
                    if !file_view
                        && button(
                            ui,
                            Rect::from_min_size(pos2(x + 3., 9.), vec2(78., 34.)),
                            &format!("{:.1}%", self.v.zoom * 100.),
                            false,
                            tr("原始尺寸  1"),
                        )
                    {
                        action = Some(Actual)
                    }
                    for (offset, icon, cmd, on, tip) in [
                        (146., I::Full, Full, false, tr("全螢幕  F11")),
                        (105., I::Settings, Settings, self.settings, tr("設定  S")),
                        (56., I::Help, Help, self.help, tr("快捷鍵  F1")),
                    ] {
                        if icon.button(
                            ui,
                            Rect::from_min_size(pos2(w - offset, 8.), vec2(38., 36.)),
                            tip,
                            on,
                        ) {
                            action = Some(cmd)
                        }
                    }
                    let y = h - BOTTOM * 0.5;
                    txt(
                        ui,
                        pos2(16., y),
                        Align2::LEFT_CENTER,
                        &self.index,
                        13.,
                        ACCENT,
                    );
                    txt(
                        ui,
                        pos2(125., y),
                        Align2::LEFT_CENTER,
                        &self.info,
                        13.,
                        MUTED,
                    );
                    let mode = if self.v.pixel {
                        tr("像素")
                    } else if self.hq {
                        "Lanczos3"
                    } else {
                        tr("即時")
                    };
                    let gpu = if self.software || w > 1040. {
                        self.backend
                    } else {
                        "GPU"
                    };
                    txt(
                        ui,
                        pos2(w - 15., y),
                        Align2::RIGHT_CENTER,
                        &format!("{gpu}    /    {mode}"),
                        12.,
                        MUTED,
                    );
                }
                if let Some(b) = browser.as_mut() {
                    let blocked = self.menu
                        || self.settings
                        || self.meta.is_some()
                        || self.help
                        || b.desk.tool.is_some();
                    action = b.content(ui, canvas, blocked).or(action);
                }
                if let Some(fields) = self.meta {
                    let b = Rect::from_min_max(
                        pos2(canvas.right() - 386., canvas.top() + 8.),
                        canvas.max - vec2(8., 8.),
                    );
                    ui.painter().rect_filled(b, 7., PANEL);
                    txt(
                        ui,
                        b.min + vec2(16., 24.),
                        Align2::LEFT_CENTER,
                        tr("圖片資訊"),
                        18.,
                        WHITE,
                    );
                    if button(
                        ui,
                        Rect::from_min_size(b.min + vec2(320., 8.), vec2(42., 32.)),
                        "×",
                        false,
                        tr("關閉  Esc"),
                    ) {
                        action = Some(Details)
                    }
                    let body = Rect::from_min_max(b.min + vec2(16., 50.), b.max - vec2(14., 16.));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                        ui.set_clip_rect(body);
                        egui::ScrollArea::vertical()
                            .id_salt("info-scroll")
                            .show(ui, |ui| {
                                if fields.is_empty() {
                                    ui.label(tr("讀取中…"));
                                }
                                for (i, (label, value)) in fields.iter().enumerate() {
                                    ui.label(RichText::new(label).size(13.).color(ACCENT));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(value).size(14.).color(WHITE),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                    if label == "GPS 座標" && ui.button(tr("在地圖顯示")).clicked()
                                    {
                                        action = Some(Run(Command::Map(i)))
                                    }
                                    ui.add_space(8.);
                                }
                            });
                    });
                }
                if self.menu {
                    let width = 582.;
                    let b = Rect::from_min_size(pos2(12., canvas.top() + 6.), vec2(width, 296.));
                    ui.painter().rect_filled(b, 7., PANEL);
                    ui.painter().rect_stroke(
                        b,
                        7.,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(51)),
                        egui::StrokeKind::Inside,
                    );
                    let at = |x, y| b.min + vec2(x, y);
                    for (i, label) in [tr("影像與檢視"), tr("瀏覽與收藏"), tr("檔案與設定")]
                        .into_iter()
                        .enumerate()
                    {
                        txt(
                            ui,
                            at(20. + i as f32 * 188., 23.),
                            Align2::LEFT_CENTER,
                            label,
                            16.,
                            ACCENT,
                        );
                    }
                    let items = [
                        (tr("水平翻轉  H"), MirrorX, self.v.flips[0]),
                        (tr("垂直翻轉  V"), MirrorY, self.v.flips[1]),
                        (tr("逆時針旋轉  L"), CounterClockwise, false),
                        (tr("重設變形"), ResetView, false),
                        (tr("視窗置頂"), Pin, self.v.pinned),
                        (tr("快速瀏覽  G"), Gallery, false),
                        (tr("圖片資訊  I"), Details, false),
                        (tr("檔案與資料夾  F4"), Tool(T::Panels), false),
                        (tr("動畫影格"), Tool(T::Frames), false),
                        (tr("收藏與分類"), Tool(T::Favorites), false),
                        (tr("檔案排序"), Tool(T::Sort), false),
                        (tr("線上搜圖"), Tool(T::Search), false),
                        (tr("檢視與自動播放"), Tool(T::Layout), false),
                        (
                            tr("投影片  F5"),
                            Run(Command::Slide),
                            browser.as_ref().is_some_and(|b| b.desk.slide.is_some()),
                        ),
                        (tr("檔案操作  F2"), Tool(T::Files), false),
                        (tr("複製選單"), Tool(T::Copy), false),
                        (tr("貼上  Ctrl+V"), Run(Command::Paste), false),
                        (tr("在資料夾顯示"), Run(Command::Reveal), false),
                        (
                            if browser.as_ref().is_some_and(|b| b.desk.doc.is_some()) {
                                tr("儲存文件  Ctrl+S")
                            } else {
                                tr("另存圖片  Ctrl+S")
                            },
                            Save,
                            false,
                        ),
                        (tr("設定  S"), Settings, false),
                        (tr("關閉選單  Esc"), Tools, false),
                    ];
                    for (i, (label, cmd, selected)) in items.into_iter().enumerate() {
                        let rect = Rect::from_min_size(
                            at(10. + 188. * (i / 7) as f32, 42. + 35. * (i % 7) as f32),
                            vec2(180., 32.),
                        );
                        if button(ui, rect, label, selected, label) {
                            action = Some(cmd)
                        }
                    }
                }
                if !self.notice.is_empty() {
                    let rect =
                        Rect::from_center_size(pos2(w * 0.5, h - BOTTOM - 27.), vec2(520., 40.));
                    if button(ui, rect, self.notice, true, tr("關閉  Esc")) {
                        action = Some(Dismiss)
                    }
                }
                if self.settings {
                    let b =
                        Rect::from_min_size(pos2(w - 368., canvas.top() + 12.), vec2(350., 296.));
                    ui.painter().rect_filled(b, 7., PANEL);
                    ui.painter().rect_stroke(
                        b,
                        7.,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(51)),
                        egui::StrokeKind::Inside,
                    );
                    let at = |x, y| b.min + vec2(x, y);
                    txt(
                        ui,
                        at(20., 27.),
                        Align2::LEFT_CENTER,
                        tr("設定"),
                        20.,
                        WHITE,
                    );
                    if button(
                        ui,
                        Rect::from_center_size(at(320., 27.), vec2(32., 30.)),
                        "×",
                        false,
                        tr("關閉  Esc"),
                    ) {
                        action = Some(Settings)
                    }
                    ui.painter().line_segment(
                        [at(18., 51.), at(332., 51.)],
                        Stroke::new(1.0_f32, Color32::from_white_alpha(51)),
                    );
                    txt(
                        ui,
                        at(20., 83.),
                        Align2::LEFT_CENTER,
                        tr("GPU 加速"),
                        16.,
                        WHITE,
                    );
                    let switch = Rect::from_center_size(at(300., 83.), vec2(50., 24.));
                    let toggle = toggle_switch(
                        ui,
                        switch,
                        egui::Id::new("gpu-switch"),
                        tr("GPU 加速"),
                        !self.cpu,
                    );
                    if toggle.clicked() {
                        action = Some(ToggleGpu)
                    }
                    for (y, label, tip, tool) in [
                        (
                            146.,
                            "檢視與自動播放",
                            "背景、像素模式、縮圖與投影片",
                            T::Layout,
                        ),
                        (181., "工具列與快捷鍵", "快捷鍵與滑鼠", T::Controls),
                        (
                            216.,
                            "關聯圖片副檔名",
                            "設為預設相片檢視器",
                            T::Associations,
                        ),
                    ] {
                        if button(
                            ui,
                            Rect::from_min_size(at(16., y), vec2(318., 32.)),
                            tr(label),
                            false,
                            tr(tip),
                        ) {
                            action = Some(Tool(tool))
                        }
                    }
                    let language = crate::language::index();
                    txt(
                        ui,
                        at(20., 269.),
                        Align2::LEFT_CENTER,
                        tr("目前語言"),
                        15.,
                        WHITE,
                    );
                    let picker = Rect::from_min_size(at(135., 253.), vec2(196., 32.));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(picker), |ui| {
                        egui::ComboBox::from_id_salt("language")
                            .width(180.)
                            .selected_text(crate::language::NAMES[language])
                            .show_ui(ui, |ui| {
                                for (i, name) in crate::language::NAMES.iter().enumerate() {
                                    if ui.selectable_label(i == language, *name).clicked() {
                                        action = Some(Run(Command::Language(i)))
                                    }
                                }
                            });
                    });
                    let desc = if self.software && !self.cpu && self.texture.is_none() {
                        tr("開啟圖片時啟用 GPU")
                    } else if self.software && !self.cpu {
                        tr("GPU 啟動中，暫用 CPU 繪圖")
                    } else if self.cpu {
                        tr("已關閉，使用 CPU 繪圖和縮放")
                    } else {
                        tr("已開啟，使用 GPU 繪圖和縮放")
                    };
                    txt(ui, at(20., 111.), Align2::LEFT_CENTER, desc, 14., MUTED);
                    txt(
                        ui,
                        at(20., 131.),
                        Align2::LEFT_CENTER,
                        tr(self.note),
                        13.,
                        ACCENT,
                    );
                }
                if self.help {
                    let b = Rect::from_center_size(canvas.center(), vec2(464., 300.));
                    ui.painter().rect_filled(b, 14., PANEL);
                    let a = b.left_top() + vec2(28., 26.);
                    txt(ui, a, Align2::LEFT_CENTER, tr("快捷鍵"), 18., ACCENT);
                    for (i, (k, t)) in [
                        (tr("O   /   拖放"), tr("開啟檔案")),
                        ("←  →   /   Home  End", tr("切換圖片、跳到首尾")),
                        (tr("滾輪   /   左鍵拖曳"), tr("以游標為中心縮放、平移")),
                        (tr("1   /   0   /   雙擊"), tr("原始尺寸、符合視窗、切換")),
                        ("R   /   P   /   B", tr("旋轉、像素模式、切換背景")),
                        ("Space   /   F11", tr("暫停播放、全螢幕")),
                        (
                            "M   /   S   /   G   /   I",
                            tr("功能、設定、縮圖、圖片資訊"),
                        ),
                        ("H   /   V   /   L", tr("水平翻轉、垂直翻轉、逆時針旋轉")),
                        ("F2   /   F4   /   F5", tr("檔案、面板、投影片")),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let p = a + vec2(0., 36. + i as f32 * 27.);
                        txt(ui, p, Align2::LEFT_CENTER, k, 14., MUTED);
                        txt(ui, p + vec2(180., 0.), Align2::LEFT_CENTER, t, 14., WHITE);
                    }
                }
            });
        action
    }
}
