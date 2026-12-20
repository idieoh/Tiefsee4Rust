use crate::{companion::Page, view::View};
use egui::{
    Align2, Button, Color32, FontId, Pos2, Rect, RichText, Stroke, TextureId, Ui, pos2, vec2,
};
pub const TOP: f32 = 52.;
pub const BOTTOM: f32 = 32.;
const BG: Color32 = Color32::from_rgb(17, 20, 25);
const PANEL: Color32 = Color32::from_rgb(31, 39, 43);
const ACCENT: Color32 = Color32::from_rgb(0, 200, 255);
// Default theme in Config.ts and SettingWindow.scss (.switch, --color-primary).
const PRIMARY: Color32 = Color32::from_rgb(10, 178, 255);
const MUTED: Color32 = Color32::from_rgb(163, 175, 191);
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
#[derive(Clone, Copy, PartialEq, Eq)]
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
    Show(Page),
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
    pub native_only: bool,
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
pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let win = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let dir = std::path::PathBuf::from(win).join("Fonts");
    for filename in ["msjh.ttc", "msyh.ttc", "msgothic.ttc"] {
        if let Ok(b) = std::fs::read(dir.join(filename)) {
            f.font_data
                .insert("cjk".into(), egui::FontData::from_owned(b).into());
            f.families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .push("cjk".into());
            break;
        }
    }
    ctx.set_fonts(f);
    ctx.style_mut(|s| {
        s.animation_time = 0.;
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
impl Panel<'_> {
    pub fn paint(
        &self,
        ctx: &egui::Context,
        mut browser: Option<(&mut crate::gallery::Gallery, &[std::path::PathBuf], usize)>,
    ) -> Option<Action> {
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
                if self.light && !self.software && self.texture.is_some() {
                    ui.painter()
                        .rect_filled(canvas, 0., Color32::from_rgb(226, 231, 237));
                }
                if let Some(t) = self.texture {
                    ui.painter().image(
                        t,
                        canvas,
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
                        if self.native_only {
                            "拖放圖片、PDF、資料夾或壓縮檔，或按 O 選擇檔案"
                        } else {
                            "拖放圖片、影片、文件或壓縮檔，或按 O 選擇檔案"
                        },
                        16.,
                        MUTED,
                    );
                    if button(
                        ui,
                        Rect::from_center_size(c + vec2(0., 76.), vec2(146., 40.)),
                        "開啟檔案",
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
                        "O  開啟檔案       ←  →  切換檔案",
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
                    let mut add = |x: f32, width: f32, label: &str, a, selected, tip: &str| {
                        if button(
                            ui,
                            Rect::from_min_size(pos2(x, 9.), vec2(width, 34.)),
                            label,
                            selected,
                            tip,
                        ) {
                            action = Some(a)
                        }
                    };
                    add(12., 64., "開啟", Open, true, "開啟檔案  O");
                    add(84., 36., "←", Prev, false, "上一張  ←");
                    add(122., 36., "→", Next, false, "下一張  →");
                    add(164., 57., "功能", Tools, self.menu, "功能選單  M / 右鍵");
                    if w >= 1070. || (w >= 900. && self.native_only) {
                        add(
                            if self.native_only { 226. } else { 314. },
                            64.,
                            "縮圖",
                            Gallery,
                            browser.as_ref().is_some_and(|(g, _, _)| g.visible),
                            "快速瀏覽  G",
                        );
                    }
                    if w >= 1070. && self.native_only {
                        add(
                            296.,
                            88.,
                            "圖片資訊",
                            Details,
                            self.meta.is_some(),
                            "圖片資訊  I",
                        );
                    }
                    if w >= 950. && !self.native_only {
                        add(
                            226.,
                            82.,
                            "完整介面",
                            Show(Page::Full),
                            false,
                            "完整介面  F4",
                        );
                    }
                    let x = (w * 0.5 - 140.).max(228.);
                    add(x, 32., "−", ZoomOut, false, "縮小  -");
                    add(
                        x + 34.,
                        80.,
                        &format!("{:.1}%", self.v.zoom * 100.),
                        Actual,
                        false,
                        "原始尺寸  1",
                    );
                    add(x + 116., 32., "＋", ZoomIn, false, "放大  +");
                    add(x + 156., 54., "適合", Fit, self.v.fit, "符合視窗  0");
                    add(x + 214., 54., "旋轉", Rotate, false, "順時針旋轉  R");
                    if w > 1020. && self.animated {
                        add(
                            w - 366.,
                            58.,
                            if self.paused { "播放" } else { "暫停" },
                            Pause,
                            false,
                            "空白鍵",
                        )
                    }
                    if w > 900. {
                        add(w - 302., 57., "背景", Background, self.light, "切換背景  B")
                    }
                    if w > 780. {
                        add(w - 240., 57., "像素", Pixel, self.v.pixel, "最近鄰取樣  P");
                    }
                    add(w - 179., 58., "全螢幕", Full, false, "F11");
                    add(w - 116., 58., "設定", Settings, self.settings, "設定  S");
                    add(w - 50., 38., "?", Help, self.help, "快捷鍵  F1");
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
                        "像素"
                    } else if self.hq {
                        "Lanczos3"
                    } else {
                        "即時"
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
                if let Some((g, files, pos)) = browser.as_mut()
                    && g.visible
                {
                    action = g
                        .paint(ui, canvas, files, *pos, self.native_only)
                        .or(action);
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
                        "圖片資訊",
                        18.,
                        WHITE,
                    );
                    if button(
                        ui,
                        Rect::from_min_size(b.min + vec2(320., 8.), vec2(42., 32.)),
                        "×",
                        false,
                        "關閉  Esc",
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
                                    ui.label("讀取中…");
                                }
                                for (label, value) in fields {
                                    ui.label(RichText::new(label).size(13.).color(ACCENT));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(value).size(14.).color(WHITE),
                                        )
                                        .wrap()
                                        .selectable(true),
                                    );
                                    ui.add_space(8.);
                                }
                            });
                    });
                }
                if self.menu {
                    let width = if self.native_only { 206. } else { 582. };
                    let b = Rect::from_min_size(pos2(12., canvas.top() + 6.), vec2(width, 296.));
                    ui.painter().rect_filled(b, 7., PANEL);
                    ui.painter().rect_stroke(
                        b,
                        7.,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(51)),
                        egui::StrokeKind::Inside,
                    );
                    let at = |x, y| b.min + vec2(x, y);
                    for (i, label) in [
                        "Rust 原生檢視",
                        "進階瀏覽 · WebView2",
                        "完整介面 · WebView2",
                    ]
                    .into_iter()
                    .take(if self.native_only { 1 } else { 3 })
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
                        ("水平翻轉  H", MirrorX, self.v.flips[0]),
                        ("垂直翻轉  V", MirrorY, self.v.flips[1]),
                        ("逆時針旋轉  L", CounterClockwise, false),
                        ("重設變形", ResetView, false),
                        ("視窗置頂", Pin, self.v.pinned),
                        ("快速瀏覽  G", Gallery, false),
                        ("圖片資訊  I", Details, false),
                        ("檔案與資料夾面板", Show(Page::Panels), false),
                        ("大量瀏覽", Show(Page::Bulk), false),
                        ("進階資訊與 AI", Show(Page::Info), false),
                        ("收藏", Show(Page::Favorites), false),
                        ("檔案排序", Show(Page::Sort), false),
                        ("解析多幀圖片", Show(Page::Frames), false),
                        ("線上搜圖", Show(Page::Search), false),
                        ("開啟完整介面  F4", Show(Page::Full), false),
                        ("檔案操作  F2", Show(Page::Files), false),
                        ("複製選單", Show(Page::Copy), false),
                        ("載入剪貼簿", Show(Page::Clipboard), false),
                        ("版面配置", Show(Page::Layout), false),
                        ("所有設定", Show(Page::Settings), false),
                        ("關閉選單  Esc", Tools, false),
                    ];
                    for (i, (label, cmd, selected)) in items
                        .into_iter()
                        .take(if self.native_only { 7 } else { 21 })
                        .enumerate()
                    {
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
                    if button(ui, rect, self.notice, true, "關閉  Esc") {
                        action = Some(Dismiss)
                    }
                }
                if self.settings {
                    let b = Rect::from_min_size(
                        pos2(w - 368., canvas.top() + 12.),
                        vec2(350., if self.native_only { 176. } else { 220. }),
                    );
                    ui.painter().rect_filled(b, 7., PANEL);
                    ui.painter().rect_stroke(
                        b,
                        7.,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(51)),
                        egui::StrokeKind::Inside,
                    );
                    let at = |x, y| b.min + vec2(x, y);
                    txt(ui, at(20., 27.), Align2::LEFT_CENTER, "設定", 20., WHITE);
                    if button(
                        ui,
                        Rect::from_center_size(at(320., 27.), vec2(32., 30.)),
                        "×",
                        false,
                        "關閉  Esc",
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
                        "GPU 加速",
                        16.,
                        WHITE,
                    );
                    let switch = Rect::from_center_size(at(300., 83.), vec2(50., 24.));
                    let toggle = ui
                        .interact(switch, egui::Id::new("gpu-switch"), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    toggle.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::Checkbox,
                            true,
                            !self.cpu,
                            "GPU 加速",
                        )
                    });
                    if self.cpu {
                        ui.painter().rect_stroke(
                            switch,
                            12.,
                            Stroke::new(1.0_f32, Color32::from_white_alpha(102)),
                            egui::StrokeKind::Inside,
                        );
                    } else {
                        ui.painter().rect_filled(switch, 12., PRIMARY);
                    }
                    if toggle.has_focus() {
                        ui.painter().rect_stroke(
                            switch.expand(3.),
                            15.,
                            Stroke::new(1.0_f32, WHITE),
                            egui::StrokeKind::Outside,
                        );
                    }
                    ui.painter().circle_filled(
                        at(if self.cpu { 287. } else { 313. }, 83.),
                        6.,
                        WHITE,
                    );
                    if toggle.clicked() {
                        action = Some(ToggleGpu)
                    }
                    if !self.native_only
                        && button(
                            ui,
                            Rect::from_min_size(at(16., 173.), vec2(318., 33.)),
                            "開啟完整設定（WebView2）",
                            false,
                            "介面、快捷鍵、QuickLook、外掛",
                        )
                    {
                        action = Some(Show(Page::Settings))
                    }
                    let desc = if self.software && !self.cpu {
                        "GPU 啟動中，暫用 CPU 繪圖"
                    } else if self.cpu {
                        "已關閉，使用 CPU 繪圖和縮放"
                    } else {
                        "已開啟，使用 GPU 繪圖和縮放"
                    };
                    txt(ui, at(20., 120.), Align2::LEFT_CENTER, desc, 14., MUTED);
                    txt(
                        ui,
                        at(20., 146.),
                        Align2::LEFT_CENTER,
                        self.note,
                        13.,
                        ACCENT,
                    );
                }
                if self.help {
                    let b = Rect::from_center_size(canvas.center(), vec2(464., 300.));
                    ui.painter().rect_filled(b, 14., PANEL);
                    let a = b.left_top() + vec2(28., 26.);
                    txt(ui, a, Align2::LEFT_CENTER, "快捷鍵", 18., ACCENT);
                    for (i, (k, t)) in [
                        ("O   /   拖放", "開啟檔案"),
                        ("←  →   /   Home  End", "切換圖片、跳到首尾"),
                        ("滾輪   /   左鍵拖曳", "以游標為中心縮放、平移"),
                        ("1   /   0   /   雙擊", "原始尺寸、符合視窗、切換"),
                        ("R   /   P   /   B", "旋轉、像素模式、切換背景"),
                        ("Space   /   F11", "暫停動畫、全螢幕"),
                        if self.native_only {
                            ("M   /   S   /   G   /   I", "功能、設定、縮圖、圖片資訊")
                        } else {
                            ("M   /   S   /   F4", "功能選單、設定、完整介面")
                        },
                        ("H   /   V   /   L", "水平翻轉、垂直翻轉、逆時針旋轉"),
                        ("F1   /   Esc", "切換提示、返回或關閉"),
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
