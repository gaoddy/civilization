//! 卡牌查看界面：顶部连接栏、左侧卡牌列表、右侧详情。

use rune::tok::{self, Theme, type_};
use rune::{Cx, El, GrowthSpec, ScrollSpec, SurfaceFit, col, el, row, text, text_input};

use crate::content;
use crate::{Face, State};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let theme = tok::theme(dark);
    let [top, right, bottom, left_inset] = cx.safe_area();
    let (width, _) = cx.window_size();
    let wide = width >= 760.0;
    let touch = cx.touch_controls();
    let control_h = if touch { 44.0 } else { 34.0 };
    let row_h = if touch { 54.0 } else { 48.0 };
    let bottom_pad = bottom.max(cx.keyboard_inset());

    let header = header(s, &theme, wide, control_h, dark);
    let status = status_line(s, &theme, dark);

    let list = card_list(s, &theme, row_h);
    let mut left = col()
        .w_full()
        .gap(8.0)
        .child(search_box(s, &theme, control_h, dark))
        .child(
            col()
                .scroll(ScrollSpec::default())
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .child(list),
        );
    if wide {
        left = left.w(380.0).h_full();
    } else {
        left = left.h(300.0);
    }

    let detail = detail_pane(s, &theme, wide, touch);
    let body = if wide {
        row()
            .w_full()
            .grow(1.0)
            .gap(12.0)
            .child(left)
            .child(col().h_full().grow(1.0).child(detail))
    } else {
        col()
            .w_full()
            .grow(1.0)
            .gap(10.0)
            .child(left)
            .child(detail.grow(1.0))
    };

    col()
        .w_full()
        .h_full()
        .pt(12.0 + top)
        .pr(12.0 + right)
        .pb(12.0 + bottom_pad)
        .pl(12.0 + left_inset)
        .gap(10.0)
        .fill(theme.bg)
        .child(header)
        .child(status)
        .child(body)
}

fn header(s: &State, theme: &Theme, wide: bool, control_h: f32, dark: bool) -> El {
    let url = text_input(&s.url, type_::BODY)
        .key("server-url")
        .label("服务器地址")
        .color(theme.text)
        .placeholder(content::DEFAULT_URL, theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(|s: &mut State| &mut s.url)
        .grow(1.0)
        .min_h(control_h)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);

    let label = if s.loading { "连接中…" } else { "连接" };
    let mut connect = text(label)
        .key("connect")
        .font(type_::LABEL)
        .color(tok::accent(0, dark))
        .min_h(control_h)
        .px(18.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border);
    if !s.loading {
        connect = connect.on_press(|s: &mut State| s.connect());
    }

    let mut bar = row().w_full().gap(8.0).center_y();
    if wide {
        bar = bar.child(
            text("文明战旗 · 卡牌查看")
                .font(type_::TITLE)
                .color(theme.text),
        );
    }
    bar.child(url).child(connect)
}

fn status_line(s: &State, theme: &Theme, dark: bool) -> El {
    let (message, color) = match &s.error {
        Some(error) => (format!("错误：{error}"), tok::accent(2, dark)),
        None => (s.status.clone(), theme.text_secondary),
    };
    text(message).font(type_::LABEL).color(color)
}

fn search_box(s: &State, theme: &Theme, control_h: f32, dark: bool) -> El {
    text_input(&s.query, type_::BODY)
        .key("search")
        .label("搜索卡牌")
        .color(theme.text)
        .placeholder("按 id、类型、时代或分类搜索", theme.text_secondary)
        .caret(tok::accent(0, dark), tok::accent(0, dark).alpha(0.28))
        .on_edit(|s: &mut State| {
            s.refresh_filter();
            &mut s.query
        })
        .min_h(control_h)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(theme.card)
        .border(1.0, theme.card_border)
}

fn card_list(s: &State, theme: &Theme, row_h: f32) -> El {
    let theme = *theme;
    col()
        .key("card-rows")
        .w_full()
        .gap(2.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            s.filtered.len(),
            row_h,
            move |s: &State, index| {
                let card = &s.cards[s.filtered[index]];
                format!("card-{}", content::card_id(card)).into()
            },
            move |s: &State, index| {
                let card_index = s.filtered[index];
                let card = &s.cards[card_index];
                let selected = s.selected == Some(card_index);
                let id = content::card_id(card).to_string();
                let label = content::row_label(card);
                col()
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(2.0)
                    .radius(6.0)
                    .fill(if selected { theme.card } else { theme.bg })
                    .on_press(move |s: &mut State| s.select(card_index))
                    .child(text(id).font(type_::BODY).color(theme.text))
                    .child(text(label).font(type_::LABEL).color(theme.text_secondary))
            },
        )
}

fn detail_pane(s: &State, theme: &Theme, wide: bool, _touch: bool) -> El {
    let face_height = if wide { 240.0 } else { 180.0 };
    let face = match &s.face {
        Face::Image(pixels) => el()
            .key("card-face")
            .w_full()
            .h(face_height)
            .radius(10.0)
            .pixels_fit(pixels, SurfaceFit::Fill),
        Face::Loading => placeholder("加载卡面…", theme, face_height),
        Face::Missing => placeholder("无卡面", theme, face_height),
        Face::None => placeholder("选择一张卡牌", theme, face_height),
    };

    let mut body = col().key("card-detail").w_full().gap(10.0).child(face);
    if let Some(index) = s.selected {
        let card = &s.cards[index];
        body = body.child(
            text(content::card_id(card))
                .font(type_::TITLE)
                .color(theme.text),
        );
        for (label, value) in &s.detail_lines {
            body = body.child(field_row(label, value, theme));
        }
        if !s.detail_skills.is_empty() {
            body = body.child(section_title("技能", theme));
            for (id, json) in &s.detail_skills {
                body = body.child(field_row(id, json, theme));
            }
        }
        body = body.child(section_title("原始 JSON", theme)).child(
            text(s.detail_json.clone())
                .font(type_::MONO_CAPTION.mono())
                .color(theme.text_secondary),
        );
    } else {
        body = body.child(
            text("连接服务器后，在左侧选择一张卡牌。")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }

    col()
        .scroll(ScrollSpec::default())
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .child(body)
}

fn placeholder(label: &str, theme: &Theme, height: f32) -> El {
    el().w_full()
        .h(height)
        .radius(10.0)
        .center()
        .fill(theme.card)
        .border(1.0, theme.card_border)
        .child(text(label).font(type_::BODY).color(theme.text_secondary))
}

fn section_title(label: &str, theme: &Theme) -> El {
    text(label).font(type_::SECTION).color(theme.text)
}

fn field_row(label: &str, value: &str, theme: &Theme) -> El {
    row()
        .w_full()
        .gap(10.0)
        .child(
            text(label.to_string())
                .font(type_::LABEL)
                .color(theme.text_secondary)
                .w(110.0),
        )
        .child(
            text(value.to_string())
                .font(type_::BODY)
                .color(theme.text)
                .grow(1.0),
        )
}
