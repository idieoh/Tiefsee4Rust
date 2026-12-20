//! Native bindings map fixed keys to viewer actions only.
use crate::{
    desk::{Command, Tool},
    icons::Icon,
    language::tr,
    ui::Action,
};
use egui::Ui;
use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

const ITEMS: [(Icon, &str, Action); 19] = [
    (Icon::Panel, "檔案與資料夾  F4", Action::Tool(Tool::Panels)),
    (
        Icon::Favorite,
        "收藏  Ctrl+D",
        Action::Tool(Tool::Favorites),
    ),
    (Icon::Previous, "上一張  ←", Action::Prev),
    (Icon::Next, "下一張  →", Action::Next),
    (Icon::Open, "開啟檔案  O", Action::Open),
    (Icon::Sort, "檔案排序", Action::Tool(Tool::Sort)),
    (Icon::Copy, "複製與剪貼簿", Action::Tool(Tool::Copy)),
    (Icon::Files, "檔案操作  F2", Action::Tool(Tool::Files)),
    (Icon::Save, "儲存文件  Ctrl+S", Action::Save),
    (Icon::Search, "線上搜圖", Action::Tool(Tool::Search)),
    (Icon::Grid, "大量瀏覽  G", Action::Gallery),
    (Icon::Info, "圖片資訊  I", Action::Details),
    (Icon::Turn, "順時針旋轉  R", Action::Rotate),
    (Icon::Fit, "符合視窗  0", Action::Fit),
    (Icon::ZoomOut, "縮小  −", Action::ZoomOut),
    (Icon::ZoomIn, "放大  ＋", Action::ZoomIn),
    (Icon::Play, "播放 / 暫停  Space", Action::Pause),
    (Icon::Full, "全螢幕  F11", Action::Full),
    (Icon::Settings, "設定  S", Action::Settings),
];
const KEYS: [(KeyCode, &str); 6] = [
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
    (KeyCode::F12, "F12"),
];
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Controls {
    order: Vec<Icon>,
    hidden: Vec<Icon>,
    bindings: [Option<Icon>; 9],
    pub wheel_browse: bool,
}
fn normalize(icon: Icon) -> Icon {
    if icon == Icon::Pause {
        Icon::Play
    } else {
        icon
    }
}
fn label(icon: Icon) -> &'static str {
    ITEMS
        .iter()
        .find(|item| item.0 == icon)
        .map(|item| tr(item.1))
        .unwrap_or("—")
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            order: ITEMS.iter().take(17).map(|row| row.0).collect(),
            hidden: vec![],
            bindings: [
                None,
                None,
                None,
                None,
                None,
                None,
                Some(Icon::Previous),
                Some(Icon::Next),
                None,
            ],
            wheel_browse: false,
        }
    }
}
impl Controls {
    pub fn key(&self, code: KeyCode) -> Option<Action> {
        self.action(KEYS.iter().position(|(key, _)| *key == code)?)
    }
    pub fn action(&self, slot: usize) -> Option<Action> {
        let icon = (*self.bindings.get(slot)?)?;
        ITEMS.iter().find(|item| item.0 == icon).map(|item| item.2)
    }
    pub fn organize<T>(&self, items: &mut Vec<(Icon, T, bool, &str)>) {
        items.retain(|(icon, _, _, _)| {
            *icon == Icon::Menu || !self.hidden.contains(&normalize(*icon))
        });
        items.sort_by_key(|(icon, _, _, _)| {
            if *icon == Icon::Menu {
                0
            } else {
                self.order
                    .iter()
                    .position(|i| *i == normalize(*icon))
                    .map_or(usize::MAX, |pos| pos + 1)
            }
        });
    }
    pub fn paint(&mut self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            if ui.button(tr("套用並儲存")).clicked() {
                action = Some(Action::Run(Command::SavePrefs))
            }
            if ui.button(tr("還原預設")).clicked() {
                *self = Self::default()
            }
        });
        ui.separator();
        ui.collapsing(tr("快捷鍵與滑鼠"), |ui| {
            ui.checkbox(&mut self.wheel_browse, tr("以滾輪切換檔案"));
            for (i, slot) in self.bindings.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let key = match i {
                        6 => tr("滑鼠上一頁"),
                        7 => tr("滑鼠下一頁"),
                        8 => tr("滑鼠中鍵"),
                        _ => KEYS[i].1,
                    };
                    ui.add_sized([110., 26.], egui::Label::new(key));
                    egui::ComboBox::from_id_salt(("binding", i))
                        .width(220.)
                        .selected_text(slot.map_or("—", label))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(slot, None, "—");
                            for (icon, _, _) in ITEMS {
                                ui.selectable_value(slot, Some(icon), label(icon));
                            }
                        });
                });
            }
        });
        ui.separator();
        ui.label(egui::RichText::new(tr("工具列")).color(crate::ui::ACCENT));
        let mut change = None;
        for (i, &icon) in self.order.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut visible = !self.hidden.contains(&icon);
                if ui.checkbox(&mut visible, label(icon)).changed() {
                    self.hidden.retain(|k| *k != icon);
                    if !visible {
                        self.hidden.push(icon)
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(i + 1 < self.order.len(), egui::Button::new(" ↓ "))
                        .clicked()
                    {
                        change = Some((i, i + 1))
                    }
                    if ui.add_enabled(i > 0, egui::Button::new(" ↑ ")).clicked() {
                        change = Some((i, i - 1))
                    }
                });
            });
        }
        if let Some((a, b)) = change {
            self.order.swap(a, b);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bindings_are_scoped_and_menu_remains_visible() {
        let mut c = Controls::default();
        assert_eq!(c.action(6), Some(Action::Prev));
        assert_eq!(c.action(7), Some(Action::Next));
        c.bindings[0] = Some(Icon::Turn);
        assert_eq!(c.key(KeyCode::F6), Some(Action::Rotate));
        assert_eq!(c.key(KeyCode::Escape), None);
        c.hidden = vec![Icon::Menu, Icon::Next];
        let mut toolbar = vec![
            (Icon::Next, (), false, ""),
            (Icon::Previous, (), false, ""),
            (Icon::Menu, (), false, ""),
        ];
        c.organize(&mut toolbar);
        assert_eq!(
            toolbar.iter().map(|r| r.0).collect::<Vec<_>>(),
            [Icon::Menu, Icon::Previous]
        );
        assert_eq!(
            serde_json::from_slice::<Controls>(&serde_json::to_vec(&c).unwrap()).unwrap(),
            c
        );
    }
}
