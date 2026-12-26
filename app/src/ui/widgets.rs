//! Peças usadas em mais de um lugar da interface.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Div, FontWeight, Image, ImageFormat, Pixels, SharedString, Window, div, img};

static ICON: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../assets/icon.svg").to_vec())));

pub fn logo(size: Pixels) -> impl IntoElement {
    img(ICON.clone()).size(size).flex_none()
}

pub fn title(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_sm().text_color(cx.theme().muted_foreground).child(text.into())
}

pub fn section(name: impl Into<SharedString>) -> Div {
    v_flex().gap_2().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name.into()))
}

/// `~/…` no lugar da pasta pessoal.
pub fn display_path(path: &Path) -> SharedString {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => Path::new("~").join(rest).display().to_string().into(),
        None => path.display().to_string().into(),
    }
}

/// O que está em andamento, com o botão de cancelar.
pub fn progress_row(label: SharedString, on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Div {
    h_flex()
        .gap_3()
        .child(Spinner::new().small())
        .child(div().text_sm().child(label))
        .child(Button::new("cancel").outline().small().label("Cancelar").on_click(on_cancel))
}

/// Centraliza quando cabe; quando não cabe, rola desde o começo, que `justify_center` cortaria.
pub fn centered_scroll(content: Div) -> impl IntoElement {
    v_flex()
        .size_full()
        .overflow_y_scrollbar()
        .child(content.w_full().flex_none().my_auto().items_center().px_6().py_4())
}

/// Uma escolha feita em outro lugar: o que vale agora e o botão para trocar.
pub fn choice_row(icon: IconName, text: SharedString, chosen: bool, change: Button, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .pl_3()
        .pr_1()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .child(Icon::new(icon).small().text_color(cx.theme().muted_foreground))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .when(!chosen, |this| this.text_color(cx.theme().muted_foreground))
                .child(text),
        )
        .child(change.ghost().small())
}
