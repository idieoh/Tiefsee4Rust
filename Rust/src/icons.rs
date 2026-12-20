//! The same Fluent SVGs and overrides as the Tiefsee toolbar, embedded at build time.
use egui::{Color32, Id, Rect, TextureHandle, Ui, vec2};
use resvg::{tiny_skia, usvg};

macro_rules! fluent {
    ($name:literal) => {
        include_str!(concat!("../../Www/img/fluent/", $name, "_20_regular.svg"))
    };
}
macro_rules! custom {
    ($name:literal) => {
        include_str!(concat!(
            "../../Www/img/fluent-overrides/",
            $name,
            "_20_regular.svg"
        ))
    };
}

#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Icon {
    Open,
    Previous,
    Next,
    Menu,
    Panel,
    Favorite,
    Sort,
    Copy,
    Files,
    Search,
    Grid,
    Settings,
    Turn,
    Full,
    Info,
    Fit,
    ZoomIn,
    ZoomOut,
    Help,
    Save,
    Play,
    Pause,
}
impl Icon {
    fn source(self) -> &'static str {
        match self {
            Self::Open => fluent!("folder_open"),
            Self::Previous => custom!("arrow_left"),
            Self::Next => custom!("arrow_right"),
            Self::Menu => fluent!("options"),
            Self::Panel => custom!("panel_left_header"),
            Self::Favorite => fluent!("star_line_horizontal_3"),
            Self::Sort => fluent!("arrow_sort"),
            Self::Copy => fluent!("copy"),
            Self::Files => fluent!("cursor_hover"),
            Self::Search => fluent!("search"),
            Self::Grid => fluent!("app_folder"),
            Self::Settings => fluent!("settings"),
            Self::Turn => custom!("arrow_rotate_clockwise"),
            Self::Full => fluent!("arrow_expand"),
            Self::Info => fluent!("apps_list_detail"),
            Self::Fit => fluent!("page_fit"),
            Self::ZoomIn => custom!("add"),
            Self::ZoomOut => custom!("subtract"),
            Self::Help => fluent!("question_circle"),
            Self::Save => fluent!("save"),
            Self::Play => include_str!("../../Www/img/fluent/play_20_filled.svg"),
            Self::Pause => include_str!("../../Www/img/fluent/pause_20_filled.svg"),
        }
    }
    fn texture(self, ui: &Ui, id: Id) -> TextureHandle {
        if let Some(handle) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
            return handle;
        }
        let src = self.source().replace("var(--color-white)", "#ffffff");
        let tree =
            usvg::Tree::from_str(&src, &usvg::Options::default()).expect("embedded toolbar icon");
        let mut buf = tiny_skia::Pixmap::new(48, 48).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(48. / tree.size().width(), 48. / tree.size().height()),
            &mut buf.as_mut(),
        );
        let handle = ui.ctx().load_texture(
            format!("toolbar-{self:?}"),
            egui::ColorImage::from_rgba_premultiplied([48, 48], buf.data()),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    }
    pub fn button(self, ui: &mut Ui, rect: Rect, tip: &str, active: bool) -> bool {
        let id = Id::new(("toolbar", self));
        let img = self.texture(ui, id);
        let resp = ui
            .interact(rect, id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        if active || resp.hovered() {
            ui.painter().rect_filled(
                rect.shrink(1.),
                5.,
                if active {
                    Color32::from_rgb(13, 75, 94)
                } else {
                    Color32::from_white_alpha(28)
                },
            );
        }
        let tint = if active {
            crate::ui::ACCENT
        } else {
            Color32::from_gray(239)
        };
        ui.painter().image(
            img.id(),
            Rect::from_center_size(rect.center(), vec2(24., 24.)),
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            tint,
        );
        resp.clicked()
    }
}
pub fn window_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory_with_format(
        include_bytes!("../../Tiefsee/Assets/logo.ico"),
        image::ImageFormat::Ico,
    )
    .ok()?
    .into_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}
