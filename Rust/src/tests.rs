use super::*;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

fn sample(name: &str) -> Picture {
    let f = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../Tests/Tiefsee.Tests/TestData")
        .join(name);
    decode::read(&f).unwrap()
}
#[test]
fn orientation_and_alpha() {
    assert_eq!(sample("colors-orient-6.png").size, [64, 96]);
    assert_eq!(
        sample("colors-alpha.png").frames[0].0.get_pixel(48, 32)[3],
        128
    );
}
#[test]
fn animation() {
    for f in [
        "animation.gif",
        "animation.apng",
        "animation-late.apng",
        "animation.webp",
    ] {
        let mut p = sample(f);
        assert_eq!(p.frames.len(), 2);
        assert!(p.frames[0].1 < p.frames[1].1);
        let first = p.frame(0).clone();
        p.select_frame(1);
        assert_ne!(&first, p.frame(1));
        p.select_frame(0);
        assert_eq!(&first, p.frame(0));
    }
}
#[test]
fn formats() {
    assert_eq!(decode::EXT.split_whitespace().count(), 65);
    assert!(decode::supported(Path::new("圖檔.HEIC")));
    assert!(!decode::supported(Path::new("x.png.exe")));
}
#[test]
fn software_settings_and_toggle() {
    let ctx = egui::Context::default();
    ui::fonts(&ctx);
    let mut sw = software::Software::default();
    let im = sample("colors.jpg");
    let mut v = View::default();
    v.resize([1120, 676]);
    v.reset(im.size);
    v.scale(6., [560., 338.]);
    let mut frame = |p: Pos2, down: Option<bool>, settings: bool, cpu: bool, software: bool| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
            ..Default::default()
        };
        input.events.push(Event::PointerMoved(p));
        if let Some(pressed) = down {
            input.events.push(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        let panel = ui::Panel {
            v,
            texture: Some(software::PHOTO),
            empty: false,
            message: "",
            info: "96 × 64    ·    JPG    ·    image".to_owned(),
            index: "1 / 3".to_owned(),
            backend: if software { "CPU" } else { "GPU" },
            animated: false,
            paused: false,
            settings,
            menu: false,
            meta: None,
            notice: "",
            note: "設定會自動儲存，下次開啟時沿用",
            cpu,
            software,
            full: false,
            light: false,
            help: false,
            hq: true,
        };
        let mut action = None;
        let out = ctx.run(input, |cx| action = panel.paint(cx, None));
        {
            let screen = sw.paint(
                &ctx,
                out,
                software::Scene {
                    view: v,
                    top: 52,
                    size: [1120, 760],
                    light: false,
                    hq: true,
                    region: None,
                    source: Some(&im.frames[0].0),
                },
            );
            assert_eq!(screen.len(), 1120 * 760);
            // Only the software renderer composites the photo into the CPU backing buffer.
            if software {
                assert!(((screen[296 * 1120 + 364] >> 16) & 255) > 210);
            }
            if settings {
                let at = |x| screen[147 * 1120 + x] & 0xffffff;
                let (knob, track) = if cpu {
                    (1039usize, 1065usize)
                } else {
                    (1065, 1039)
                };
                assert_eq!(at(knob), 0xffffff);
                assert_eq!(at(track), if cpu { 0x1f272b } else { 0x0ab2ff });
            }
            if settings
                && software
                && down.is_none()
                && let Some(out) = std::env::var_os("TIEFSEE_TEST_RENDER")
            {
                let raw: Vec<_> = screen
                    .iter()
                    .flat_map(|v| {
                        let [_, r, g, b] = v.to_be_bytes();
                        [r, g, b]
                    })
                    .collect();
                let out = PathBuf::from(out);
                let out = if cpu {
                    out
                } else {
                    out.with_file_name("gpu-switch.png")
                };
                image::save_buffer(out, &raw, 1120, 760, image::ColorType::Rgb8).unwrap();
            }
        }
        action
    };
    for (cpu, software) in [(true, true), (false, true), (false, false)] {
        for (pos, opened, action) in [
            (pos2(1032., 26.), false, Action::Settings),
            (pos2(1052., 147.), true, Action::ToggleGpu),
            (
                pos2(925., 296.),
                true,
                Action::Tool(desk::Tool::Associations),
            ),
        ] {
            frame(pos, None, opened, cpu, software);
            frame(pos, Some(true), opened, cpu, software);
            assert!(frame(pos, Some(false), opened, cpu, software) == Some(action));
        }
    }
}

#[test]
fn native_toolbar_panels_and_strip() {
    let ctx = egui::Context::default();
    ui::fonts(&ctx);
    let mut gallery = gallery::Gallery::default();
    let mut sw = software::Software::default();
    let mut d = Desk::default();
    d.associations = associations::Status::example();
    d.group = "我的最愛".into();
    d.prefs = Default::default();
    gallery.rail = true;
    let files = [
        "colors.jpg",
        "colors-orient-6.png",
        "colors-alpha.png",
        "colors.png",
        "colors-orient-2.png",
        "animation.gif",
    ]
    .map(PathBuf::from);
    for (i, name) in files.iter().enumerate() {
        gallery.accept(
            &ctx,
            0,
            i,
            Some(sample(name.to_str().unwrap()).frames.remove(0).0),
        );
    }
    let im = sample("colors.jpg");
    let mut v = View::default();
    v.resize([1006, 676]);
    v.reset(im.size);
    v.scale(6., [503., 338.]);
    let mut frame =
        |pos: Pos2, down: Option<bool>, menu: bool, tool: Option<desk::Tool>, screenshot: &str| {
            d.tool = tool;
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1120., 760.))),
                ..Default::default()
            };
            input.events.push(Event::PointerMoved(pos));
            if let Some(pressed) = down {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                })
            }
            let panel = ui::Panel {
                v,
                texture: Some(software::PHOTO),
                empty: false,
                message: "",
                info: "96 × 64    ·    JPG    ·    image".into(),
                index: "1 / 6".into(),
                backend: "CPU",
                animated: false,
                paused: false,
                settings: false,
                menu,
                meta: None,
                notice: "",
                note: "",
                cpu: true,
                software: true,
                full: false,
                light: false,
                help: false,
                hq: true,
            };
            let mut action = None;
            let out = ctx.run(input, |c| {
                action = panel.paint(
                    c,
                    Some(Workspace {
                        gallery: &mut gallery,
                        files: &files,
                        pos: 0,
                        desk: &mut d,
                        path: Some(&files[0]),
                        frame: 0,
                        count: 1,
                        album: false,
                    }),
                )
            });
            let screen = sw.paint(
                &ctx,
                out,
                software::Scene {
                    view: v,
                    top: 52,
                    size: [1120, 760],
                    light: false,
                    hq: true,
                    region: None,
                    source: Some(&im.frames[0].0),
                },
            );
            if !screenshot.is_empty()
                && let Some(dir) = std::env::var_os("TIEFSEE_TEST_RENDER")
            {
                let raw: Vec<_> = screen
                    .iter()
                    .flat_map(|v| {
                        let [_, r, g, b] = v.to_be_bytes();
                        [r, g, b]
                    })
                    .collect();
                image::save_buffer(
                    PathBuf::from(dir).with_file_name(screenshot),
                    &raw,
                    1120,
                    760,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            if !menu && tool.is_none() {
                assert_eq!(screen[300 * 1120 + 300], 0x111419);
                assert!(((screen[300 * 1120 + 370] >> 16) & 255) > 210);
            }
            action
        };
    for (pos, menu, expected) in [
        (pos2(29., 25.), false, Action::Tools),
        (pos2(100., 25.), false, Action::Tool(desk::Tool::Favorites)),
        (pos2(321., 25.), false, Action::Tool(desk::Tool::Files)),
        (pos2(55., 213.), false, Action::Pick(1)),
        (pos2(280., 115.), true, Action::Tool(desk::Tool::Panels)),
    ] {
        frame(pos, None, menu, None, "");
        frame(pos, Some(true), menu, None, "");
        assert!(
            frame(pos, Some(false), menu, None, "") == Some(expected),
            "missed {pos:?}"
        );
    }
    for (pos, cmd) in [
        (pos2(190., 173.), desk::Command::SetPhotoViewer),
        (pos2(385., 229.), desk::Command::RefreshAssociations),
    ] {
        let tool = Some(desk::Tool::Associations);
        frame(pos, None, false, tool, "");
        frame(pos, Some(true), false, tool, "");
        assert_eq!(
            frame(pos, Some(false), false, tool, ""),
            Some(Action::Run(cmd))
        );
    }
    let away = pos2(1050., 620.);
    frame(away, None, false, None, "native-toolbar.png");
    frame(away, None, true, None, "native-menu.png");
    for tool in [
        desk::Tool::Controls,
        desk::Tool::Layout,
        desk::Tool::Associations,
        desk::Tool::Files,
        desk::Tool::Panels,
        desk::Tool::Copy,
        desk::Tool::Favorites,
        desk::Tool::Frames,
        desk::Tool::Search,
        desk::Tool::Sort,
    ] {
        frame(away, None, false, Some(tool), "");
        frame(
            away,
            None,
            false,
            Some(tool),
            &format!("native-{tool:?}.png"),
        );
    }
    language::set(4);
    frame(away, None, true, None, "native-menu-ru.png");
    language::set(0);
}
