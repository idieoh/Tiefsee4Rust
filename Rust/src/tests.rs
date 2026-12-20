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
        let p = sample(f);
        assert_eq!(p.frames.len(), 2);
        assert!(p.frames[0].1 < p.frames[1].1);
        assert_ne!(p.frames[0].0, p.frames[1].0);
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
            native_only: false,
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
        ] {
            frame(pos, None, opened, cpu, software);
            frame(pos, Some(true), opened, cpu, software);
            assert!(frame(pos, Some(false), opened, cpu, software) == Some(action));
        }
    }
}
