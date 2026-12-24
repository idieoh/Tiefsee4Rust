//! Native panels and per-user preferences shared by both renderers.
use crate::language::tr;
use crate::{
    document,
    gallery::Gallery,
    platform,
    ui::{ACCENT, Action, PANEL},
    video,
};
use anyhow::{Context, Result, ensure};
use egui::{Rect, RichText, ScrollArea, Ui, UiBuilder, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Associations,
    Controls,
    Panels,
    Favorites,
    Sort,
    Files,
    Copy,
    Frames,
    Layout,
    Search,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SetPhotoViewer,
    RefreshAssociations,
    Paste,
    CopyPath,
    CopyName,
    CopyFile,
    CopyImage,
    Export,
    Rename,
    Undo,
    Reveal,
    Recycle,
    Bookmark(bool),
    Remove(usize),
    Visit(usize),
    Folder(usize),
    Search(usize),
    Map(usize),
    Sort(Order),
    Reverse,
    Slide,
    Step(i32),
    Refresh,
    SavePrefs,
    Duplicate,
    DragFile,
    Language(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Order {
    #[default]
    Name,
    Size,
    Created,
    Modified,
    Accessed,
    Extension,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[serde(skip)]
    baseline: Option<serde_json::Value>,
    favorites: BTreeMap<String, Vec<PathBuf>>,
    pub order: Order,
    pub reverse: bool,
    pub interval: u64,
    pub columns: usize,
    pub wrap: bool,
    pub list: bool,
    pub controls: crate::controls::Controls,
    pub language: usize,
    pub quicklook: bool,
    pub strip: bool,
    pub light: bool,
    pub pixel: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            baseline: None,
            favorites: BTreeMap::new(),
            order: Order::Name,
            reverse: false,
            interval: 4,
            controls: Default::default(),
            language: 0,
            quicklook: false,
            strip: true,
            columns: 0,
            wrap: true,
            list: false,
            light: false,
            pixel: false,
        }
    }
}
impl Prefs {
    fn file() -> Result<PathBuf> {
        Ok(crate::settings::directory()
            .context("找不到設定目錄")?
            .join("preferences.json"))
    }
    pub fn load() -> Self {
        Self::file()
            .ok()
            .and_then(|p| Self::load_at(&p).ok())
            .unwrap_or_default()
    }
    fn load_at(path: &Path) -> Result<Self> {
        let mut p: Self = match fs::read(path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).context("設定檔無法讀取，已保留原始內容")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        p.interval = p.interval.clamp(1, 60);
        p.columns = p.columns.min(10);
        p.baseline = Some(serde_json::to_value(&p)?);
        Ok(p)
    }
    pub fn save(&mut self) -> Result<()> {
        self.save_at(&Self::file()?)
    }
    fn save_at(&mut self, path: &Path) -> Result<()> {
        fs::create_dir_all(path.parent().context("設定路徑無效")?)?;
        // Lock a stable sidecar across the read, merge and atomic rename.
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.try_lock()
            .context("另一個視窗正在儲存設定，請再試一次")?;
        let mut disk = Self::load_at(path)?;
        let before = self
            .baseline
            .clone()
            .unwrap_or(serde_json::to_value(Self::default())?);
        let old: Self = serde_json::from_value(before.clone())?;
        for (group, previous) in &old.favorites {
            if let Some(current) = disk.favorites.get_mut(group) {
                current.retain(|p| {
                    !previous.contains(p)
                        || self.favorites.get(group).is_some_and(|v| v.contains(p))
                });
            }
        }
        for (group, items) in &self.favorites {
            let current = disk.favorites.entry(group.clone()).or_default();
            for item in items {
                if !old.favorites.get(group).is_some_and(|v| v.contains(item))
                    && !current.contains(item)
                {
                    current.push(item.clone())
                }
            }
        }
        disk.favorites.retain(|_, items| !items.is_empty());
        let mut merged = serde_json::to_value(&disk)?;
        let local = serde_json::to_value(&*self)?;
        for (key, v) in local.as_object().context("設定格式錯誤")? {
            if key != "favorites" && before.get(key) != Some(v) {
                merged[key] = v.clone()
            }
        }
        document::atomic_write(path, &serde_json::to_vec_pretty(&merged)?, None)?;
        self.favorites = disk.favorites;
        self.baseline = Some(serde_json::to_value(&*self)?);
        Ok(())
    }
    pub fn sort(&self, files: &mut [PathBuf]) {
        match self.order {
            Order::Name => files.sort_by(|a, b| {
                natord::compare_ignore_case(&a.to_string_lossy(), &b.to_string_lossy())
            }),
            Order::Extension => files.sort_by_cached_key(|p| (crate::decode::ext(p), p.clone())),
            Order::Size => files.sort_by_cached_key(|p| p.metadata().map(|m| m.len()).unwrap_or(0)),
            _ => files.sort_by_cached_key(|p| {
                p.metadata()
                    .and_then(|m| match self.order {
                        Order::Created => m.created(),
                        Order::Modified => m.modified(),
                        _ => m.accessed(),
                    })
                    .ok()
            }),
        }
        if self.reverse {
            files.reverse()
        }
    }
}
pub struct Desk {
    pub associations: crate::associations::Status,
    pub tool: Option<Tool>,
    pub doc: Option<document::Document>,
    pub video: Option<video::Player>,
    pub prefs: Prefs,
    pub group: String,
    pub rename: String,
    pub folders: Vec<PathBuf>,
    pub undo: Option<(PathBuf, PathBuf)>,
    pub slide: Option<Instant>,
    pub problem: String,
    filter: String,
}
impl Default for Desk {
    fn default() -> Self {
        Self {
            associations: Default::default(),
            prefs: if std::env::var_os("TIEFSEE_BENCH").is_some() {
                Prefs::default()
            } else {
                Prefs::load()
            },
            group: "我的最愛".into(),
            tool: None,
            doc: None,
            video: None,
            rename: String::new(),
            folders: vec![],
            undo: None,
            slide: None,
            problem: String::new(),
            filter: String::new(),
        }
    }
}
pub struct Workspace<'a> {
    pub gallery: &'a mut Gallery,
    pub files: &'a [PathBuf],
    pub pos: usize,
    pub desk: &'a mut Desk,
    pub path: Option<&'a Path>,
    pub frame: usize,
    pub count: usize,
    pub album: bool,
}
impl Desk {
    pub fn show(&mut self, t: Tool, path: Option<&Path>) {
        self.tool = if self.tool == Some(t) { None } else { Some(t) };
        self.rename = path
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.filter.clear();
        if self.tool == Some(Tool::Associations) {
            self.associations.error = None;
            self.associations.refresh();
        }
        if self.tool == Some(Tool::Panels) {
            self.folders.clear();
            if let Some(dir) = path.and_then(Path::parent) {
                if let Some(p) = dir.parent() {
                    self.folders.push(p.to_path_buf())
                }
                let start = self.folders.len();
                if let Ok(entries) = dir.read_dir() {
                    self.folders.extend(
                        entries
                            .flatten()
                            .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
                            .take(4096)
                            .map(|e| e.path()),
                    );
                    self.folders[start..].sort();
                }
            }
        }
    }
    pub fn bookmark(&mut self, path: PathBuf) -> Result<()> {
        ensure!(!self.group.trim().is_empty(), "請輸入收藏分類名稱");
        let items = self.prefs.favorites.entry(self.group.clone()).or_default();
        if !items.contains(&path) {
            items.push(path)
        }
        self.prefs.save()
    }
    pub fn favorite(&self, i: usize) -> Option<PathBuf> {
        self.prefs.favorites.get(&self.group)?.get(i).cloned()
    }
    pub fn remove(&mut self, i: usize) -> Result<()> {
        if let Some(items) = self.prefs.favorites.get_mut(&self.group)
            && i < items.len()
        {
            items.remove(i);
        }
        self.prefs.favorites.retain(|_, v| !v.is_empty());
        self.prefs.save()
    }
}
fn setting(ui: &mut Ui, value: &mut bool, label: &str) {
    let width = ui.available_width();
    let caption = egui::RichText::new(label).size(14.);
    ui.horizontal(|ui| {
        ui.add_sized(
            [width - 60., 31.],
            egui::Label::new(caption).halign(egui::Align::Min).wrap(),
        );
        let (id, rect) = ui.allocate_space(vec2(44., 22.));
        if crate::ui::toggle_switch(ui, rect, id, label, *value).clicked() {
            *value = !*value;
        }
    });
}
fn button(ui: &mut Ui, t: &str, c: Command, a: &mut Option<Action>) {
    if ui
        .add(
            egui::Button::new(RichText::new(t).size(15.))
                .min_size(vec2(112., 29.))
                .corner_radius(5.),
        )
        .clicked()
    {
        *a = Some(Action::Run(c))
    }
}
impl Workspace<'_> {
    pub fn content(&mut self, ui: &mut Ui, canvas: Rect, blocked: bool) -> Option<Action> {
        let mut a = None;
        let d = &mut self.desk;
        if let Some(doc) = d.doc.as_mut() {
            ui.painter()
                .rect_filled(canvas, 0., egui::Color32::from_rgb(20, 24, 29));
            ui.scope_builder(UiBuilder::new().max_rect(canvas.shrink(16.)), |ui| {
                if blocked {
                    ui.disable();
                }
                ui.set_clip_rect(canvas);
                a = doc.paint(ui);
            });
        }
        if let Some(player) = d.video.as_mut() {
            ui.painter().rect_filled(canvas, 0., egui::Color32::BLACK);
            let bar =
                Rect::from_min_max(egui::pos2(canvas.left(), canvas.bottom() - 48.), canvas.max);
            ui.painter().rect_filled(bar, 0., PANEL);
            ui.scope_builder(UiBuilder::new().max_rect(bar.shrink(8.)), |ui| {
                if blocked {
                    ui.disable();
                }
                ui.set_clip_rect(bar);
                a = player.paint(ui, &mut d.problem);
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.gallery.visible || self.gallery.rail {
            a = self.gallery.paint(ui, canvas, self.files, self.pos).or(a);
        }
        if let Some(tool) = d.tool {
            use Tool::*;
            let (title, width) = match tool {
                Associations => (tr("關聯圖片副檔名"), 415.),
                Controls => (tr("工具列與快捷鍵"), 415.),
                Panels => (tr("檔案與資料夾"), 388.),
                Favorites => (tr("收藏"), 405.),
                Sort => (tr("檔案排序"), 302.),
                Files => (tr("檔案操作"), 400.),
                Copy => (tr("複製與剪貼簿"), 320.),
                Frames => (tr("動畫影格"), 325.),
                Layout => (tr("檢視與自動播放"), 360.),
                Search => (tr("線上搜圖"), 360.),
            };
            let panel = Rect::from_min_size(
                canvas.min + vec2(8., 8.),
                vec2(width, canvas.height() - 16.),
            );
            ui.painter().rect_filled(panel, 7., PANEL);
            let rect = panel.shrink(13.);
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.set_clip_rect(rect);
                ui.spacing_mut().item_spacing = vec2(7., 7.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).color(ACCENT).size(18.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("  ×  ").clicked() {
                            a = Some(Action::Tool(tool))
                        }
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt(("tools", tool as usize))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        a = self.tool_contents(ui, tool, rect).or(a);
                    });
            });
        }
        a
    }

    fn tool_contents(&mut self, ui: &mut Ui, tool: Tool, rect: Rect) -> Option<Action> {
        use Command as C;
        use Tool::*;
        let d = &mut self.desk;
        let mut a = None;
        match tool {
            Associations => return d.associations.paint(ui).map(Action::Run),
            Controls => return d.prefs.controls.paint(ui),
            Panels => {
                ui.add(
                    egui::TextEdit::singleline(&mut d.filter)
                        .hint_text(tr("篩選檔名與資料夾"))
                        .desired_width(f32::INFINITY),
                );
                let q = d.filter.to_lowercase();
                let matches = |p: &Path| {
                    q.is_empty()
                        || p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase()
                            .contains(&q)
                };
                ui.collapsing(format!("{}    {}", tr("資料夾"), d.folders.len()), |ui| {
                    for (i, p) in d.folders.iter().enumerate().filter(|(_, p)| matches(p)) {
                        let name = if self.path.and_then(Path::parent).and_then(Path::parent)
                            == Some(p.as_path())
                        {
                            String::from(tr("..   上層資料夾"))
                        } else {
                            p.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        };
                        if ui
                            .selectable_label(false, name)
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            a = Some(Action::Run(C::Folder(i)))
                        }
                    }
                });
                ui.separator();
                let items = self
                    .files
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| matches(p))
                    .collect::<Vec<_>>();
                ui.label(format!("{}    {}", tr("檔案"), items.len()));
                ScrollArea::vertical()
                    .id_salt("list-files")
                    .max_height((rect.height() - 160.).max(120.))
                    .show_rows(ui, 23., items.len(), |ui, rows| {
                        for slot in rows {
                            let (i, p) = items[slot];
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        self.pos == i,
                                        p.file_name().unwrap_or_default().to_string_lossy(),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(p.display().to_string())
                                .clicked()
                            {
                                a = Some(Action::Pick(i))
                            }
                        }
                    });
            }
            Favorites => {
                ui.label(tr("分類"));
                ui.horizontal_wrapped(|ui| {
                    for group in d.prefs.favorites.keys() {
                        if ui.selectable_label(group == &d.group, group).clicked() {
                            d.group = group.clone()
                        }
                    }
                });
                ui.add(
                    egui::TextEdit::singleline(&mut d.group)
                        .char_limit(48)
                        .hint_text(tr("輸入分類名稱")),
                );
                ui.horizontal(|ui| {
                    button(ui, tr("收藏檔案"), C::Bookmark(false), &mut a);
                    button(ui, tr("收藏資料夾"), C::Bookmark(true), &mut a);
                });
                ui.separator();
                if let Some(items) = d.prefs.favorites.get(&d.group) {
                    for (i, p) in items.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("移除")).clicked() {
                                a = Some(Action::Run(C::Remove(i)))
                            }
                            if ui
                                .selectable_label(
                                    self.path == Some(p),
                                    p.file_name().unwrap_or_default().to_string_lossy(),
                                )
                                .on_hover_text(p.display().to_string())
                                .clicked()
                            {
                                a = Some(Action::Run(C::Visit(i)))
                            }
                        });
                    }
                }
            }
            Sort => {
                if self.album {
                    ui.label(tr("文件與壓縮檔依頁碼排列，可在縮圖檢視反轉順序。"));
                    return None;
                }
                for (o, label) in [
                    (Order::Name, tr("檔名")),
                    (Order::Extension, tr("副檔名")),
                    (Order::Size, tr("大小")),
                    (Order::Modified, tr("修改時間")),
                    (Order::Created, tr("建立時間")),
                    (Order::Accessed, tr("存取時間")),
                ] {
                    if ui.selectable_label(d.prefs.order == o, label).clicked() {
                        a = Some(Action::Run(C::Sort(o)))
                    }
                }
                button(
                    ui,
                    if d.prefs.reverse {
                        tr("降冪 ↓")
                    } else {
                        tr("升冪 ↑")
                    },
                    C::Reverse,
                    &mut a,
                );
            }
            Files => {
                if let Some(p) = self.path {
                    ui.label(p.display().to_string());
                }
                if self.album {
                    ui.label(tr("操作對象是整份文件或壓縮檔。"));
                }
                if ui
                    .add(egui::Button::new(tr("拖曳檔案到其他程式")).sense(egui::Sense::drag()))
                    .drag_started()
                {
                    a = Some(Action::Run(C::DragFile))
                }
                ui.label(tr("重新命名"));
                ui.add(egui::TextEdit::singleline(&mut d.rename).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui| {
                    button(ui, tr("套用新檔名"), C::Rename, &mut a);
                    if d.undo.is_some() {
                        button(ui, tr("復原重新命名"), C::Undo, &mut a)
                    }
                    button(ui, tr("在資料夾顯示"), C::Reveal, &mut a);
                    button(ui, tr("開啟新視窗"), C::Duplicate, &mut a);
                    button(ui, tr("重新載入"), C::Refresh, &mut a);
                    if self.count > 0 {
                        button(ui, tr("另存 PNG"), C::Export, &mut a);
                    }
                    button(ui, tr("移到資源回收筒"), C::Recycle, &mut a);
                });
            }
            Copy => {
                for (t, c) in [
                    (tr("複製圖片"), C::CopyImage),
                    (tr("複製檔案"), C::CopyFile),
                    (tr("複製完整路徑"), C::CopyPath),
                    (tr("複製檔名"), C::CopyName),
                    (tr("貼上圖片或檔案"), C::Paste),
                ] {
                    button(ui, t, c, &mut a)
                }
            }
            Frames => {
                if self.count < 2 {
                    ui.label(tr("請開啟多幀動圖。"));
                    return None;
                }
                ui.label(format!("{} / {}", self.frame + 1, self.count));
                let mut i = self.frame + 1;
                if ui.add(egui::Slider::new(&mut i, 1..=self.count)).changed() {
                    a = Some(Action::Run(C::Step(i as i32 - 1 - self.frame as i32)))
                }
                ui.horizontal(|ui| {
                    button(ui, tr("上一幀"), C::Step(-1), &mut a);
                    button(ui, tr("下一幀"), C::Step(1), &mut a);
                });
                if ui.button(tr("播放 / 暫停")).clicked() {
                    a = Some(Action::Pause)
                }
                button(ui, tr("另存此幀 PNG"), C::Export, &mut a);
            }
            Layout => {
                let p = &mut d.prefs;
                ui.label(tr("縮圖欄數    0 代表自動"));
                ui.add(egui::Slider::new(&mut p.columns, 0..=10));
                setting(
                    ui,
                    &mut p.quicklook,
                    tr("視窗開啟時，在檔案總管按住空白鍵預覽"),
                );
                setting(ui, &mut p.strip, tr("顯示左側縮圖列"));
                setting(ui, &mut p.list, tr("使用清單檢視"));
                setting(ui, &mut p.light, tr("淺色圖片背景"));
                setting(ui, &mut p.pixel, tr("像素模式"));
                setting(ui, &mut p.wrap, tr("上一張與下一張循環切換"));
                ui.add(egui::Slider::new(&mut p.interval, 1..=60).text(tr("秒換一張")));
                ui.add_space(6.);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr("套用並儲存"))
                                .size(15.)
                                .color(egui::Color32::from_rgb(17, 20, 25)),
                        )
                        .min_size(vec2(140., 34.))
                        .fill(ACCENT)
                        .corner_radius(6.),
                    )
                    .clicked()
                {
                    a = Some(Action::Run(C::SavePrefs))
                }

                button(
                    ui,
                    if d.slide.is_some() {
                        tr("停止投影片")
                    } else {
                        tr("播放投影片")
                    },
                    C::Slide,
                    &mut a,
                );
            }
            Search => {
                ui.label(tr(
                    "將圖片複製到剪貼簿，選擇網站後在預設瀏覽器貼上。程式不會自動上傳圖片。",
                ));
                button(ui, tr("複製圖片"), C::CopyImage, &mut a);
                for (i, (label, _)) in platform::SEARCH.iter().enumerate() {
                    button(ui, label, C::Search(i), &mut a)
                }
            }
        }

        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_windows_merge_favorites_and_preserve_unrelated_settings() {
        let dir = std::env::temp_dir().join(format!("tiefsee-prefs-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("prefs.json");
        let mut first = Prefs::load_at(&path).unwrap();
        let mut second = Prefs::load_at(&path).unwrap();
        first.language = 2;
        first.favorites.insert("grp".into(), vec!["a".into()]);
        first.save_at(&path).unwrap();
        second.columns = 3;
        second.favorites.insert("grp".into(), vec!["b".into()]);
        second.save_at(&path).unwrap();
        let merged = Prefs::load_at(&path).unwrap();
        assert_eq!(merged.language, 2);
        assert_eq!(merged.columns, 3);
        assert_eq!(
            merged.favorites["grp"],
            [PathBuf::from("a"), PathBuf::from("b")]
        );
        first.favorites.clear();
        first.save_at(&path).unwrap();
        assert_eq!(
            Prefs::load_at(&path).unwrap().favorites["grp"],
            [PathBuf::from("b")]
        );
        second.interval = 7;
        second.save_at(&path).unwrap();
        assert_eq!(
            Prefs::load_at(&path).unwrap().favorites["grp"],
            [PathBuf::from("b")]
        );
        fs::write(&path, b"invalid").unwrap();
        assert!(first.save_at(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
