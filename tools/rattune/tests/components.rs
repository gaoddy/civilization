//! 组件默认行为：文本居中、触控尺寸与无障碍语义。

use rattune::controls::{self, ControlSize, TabStyle};
use rattune::layout;
use rattune::{Tokens, rune};
use rune::render::cpu_boot::{self, Scene, Target};
use rune::{Cx, El, Env, Runtime, TextEdit, col, row};

const W: u32 = 320;
const H: u32 = 480;

#[derive(Default)]
struct App {
    edit: TextEdit,
    pressed: u32,
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let t = Tokens::new(cx.system_dark());
    col()
        .w_full()
        .h_full()
        .pt(20.0)
        .pl(20.0)
        .gap(t.space.md)
        .child(
            layout::bar(&t)
                .child(
                    controls::button(&t, "OK", ControlSize::Touch, |s: &mut App| {
                        s.pressed += 1;
                    })
                    .key("button"),
                )
                .child(
                    controls::icon_button(&t, "+", "Add", |s: &mut App| s.pressed += 1).key("icon"),
                ),
        )
        .child(
            controls::text_field(
                &t,
                &s.edit,
                "Search",
                "Search",
                ControlSize::Touch,
                |s: &mut App| &mut s.edit,
            )
            .key("field")
            .w(280.0),
        )
        .child(
            row()
                .w_full()
                .gap(t.space.sm)
                .child(
                    controls::tab(&t, "One", true, TabStyle::Fill, |_: &mut App| {}).key("tab-a"),
                )
                .child(
                    controls::tab(&t, "Two", false, TabStyle::Fill, |_: &mut App| {}).key("tab-b"),
                ),
        )
        .child(row().child(controls::chip(&t, "Chip", true, true, |_: &mut App| {}).key("chip")))
}

fn paint(rt: &Runtime<App>) -> Vec<u8> {
    let mut pixels = vec![0u8; (W * H * 4) as usize];
    let scene = Scene::new(&rt.instances, &rt.text.atlas, &rt.images, (W, H), [0.0; 4]);
    cpu_boot::paint(&scene, &mut Target::new(&mut pixels, W, H), 1).expect("headless CPU paint");
    pixels
}

fn element(rt: &Runtime<App>, key: &str) -> rune::ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("找不到元素 {key}"))
}

/// 元素内容区里字形墨迹的包围盒中心；圆角裁掉的角落不计入。
fn ink_center(pixels: &[u8], e: &rune::ElementInfo) -> (f32, f32) {
    let [x, y, w, h] = e.rect;
    let [inset_left, inset_top, inset_right, inset_bottom] = e.inset;
    let left = (x + inset_left).max(0.0);
    let top = (y + inset_top).max(0.0);
    let right = (x + w - inset_right).min(W as f32);
    let bottom = (y + h - inset_bottom).min(H as f32);
    let radius = e.radius.max(0.0);

    let x0 = left.floor() as u32;
    let y0 = top.floor() as u32;
    let x1 = (right.ceil() as u32).min(W);
    let y1 = (bottom.ceil() as u32).min(H);

    let mut histogram: std::collections::HashMap<[u8; 4], u32> = std::collections::HashMap::new();
    let mut inside = Vec::new();
    for py in y0..y1 {
        for pxx in x0..x1 {
            let fx = pxx as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let corner_x = fx.clamp(x + radius, x + w - radius);
            let corner_y = fy.clamp(y + radius, y + h - radius);
            if (fx - corner_x).hypot(fy - corner_y) > radius {
                continue;
            }
            let i = ((py * W + pxx) * 4) as usize;
            let color = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
            *histogram.entry(color).or_insert(0) += 1;
            inside.push((pxx, py, color));
        }
    }

    let background = histogram
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .expect("元素内容区为空")
        .0;

    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut any = false;
    for (pxx, py, color) in inside {
        let diff = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
        let delta = diff(color[0], background[0])
            .max(diff(color[1], background[1]))
            .max(diff(color[2], background[2]))
            .max(diff(color[3], background[3]));
        if delta > 8 {
            any = true;
            min_x = min_x.min(pxx);
            min_y = min_y.min(py);
            max_x = max_x.max(pxx);
            max_y = max_y.max(py);
        }
    }
    assert!(any, "元素内容区里没有找到字形墨迹");
    (
        (min_x as f32 + max_x as f32 + 1.0) / 2.0,
        (min_y as f32 + max_y as f32 + 1.0) / 2.0,
    )
}

fn assert_centered(rt: &Runtime<App>, pixels: &[u8], key: &str, horizontally: bool) {
    let e = element(rt, key);
    let [x, y, w, h] = e.rect;
    let [inset_left, inset_top, inset_right, inset_bottom] = e.inset;
    let center_x = x + inset_left + (w - inset_left - inset_right) / 2.0;
    let center_y = y + inset_top + (h - inset_top - inset_bottom) / 2.0;
    let (ink_x, ink_y) = ink_center(pixels, &e);
    if horizontally {
        assert!(
            (ink_x - center_x).abs() <= 3.0,
            "{key} 水平未居中：墨迹中心 {ink_x:.1}，内容区中心 {center_x:.1}"
        );
    }
    assert!(
        (ink_y - center_y).abs() <= 4.0,
        "{key} 垂直未居中：墨迹中心 {ink_y:.1}，内容区中心 {center_y:.1}"
    );
}

#[test]
fn controls_center_their_glyphs() {
    let mut rt = Runtime::new(
        App::default(),
        view,
        (W as f32, H as f32),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let pixels = paint(&rt);

    assert_centered(&rt, &pixels, "button", true);
    assert_centered(&rt, &pixels, "icon", true);
    assert_centered(&rt, &pixels, "field", false);
    assert_centered(&rt, &pixels, "tab-a", true);
    assert_centered(&rt, &pixels, "tab-b", true);
    assert_centered(&rt, &pixels, "chip", false);
}

#[test]
fn touch_controls_meet_the_touch_target() {
    let mut rt = Runtime::new(
        App::default(),
        view,
        (W as f32, H as f32),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    for key in ["button", "icon", "field", "tab-a", "chip"] {
        let e = element(&rt, key);
        assert!(
            e.rect[3] >= 44.0 - 0.5,
            "{key} 高度不足 44pt：{}",
            e.rect[3]
        );
    }
}

#[test]
fn buttons_expose_button_role_and_label() {
    let mut rt = Runtime::new(
        App::default(),
        view,
        (W as f32, H as f32),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let button = element(&rt, "button");
    assert_eq!(button.role, "button");
    assert_eq!(button.label.as_deref(), Some("OK"));

    let icon = element(&rt, "icon");
    assert_eq!(icon.role, "button");
    assert_eq!(icon.label.as_deref(), Some("Add"));
}
