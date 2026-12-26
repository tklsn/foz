//! Tela inicial, antes de entrar.

use gpui_kit::component::{
    Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Window, div, px};

use super::activity::Activity;
use super::widgets::{centered_scroll, logo, muted, progress_row, title};

pub fn welcome(
    activity: &Activity,
    on_sign_in: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let content = v_flex()
        .gap_3()
        .child(logo(px(88.)))
        .child(title("Foz").text_3xl())
        .child(muted("As discussões do Strateegia viram requisitos, arquitetura e épicos.", cx).w_full().text_center())
        .child(match activity.label() {
            Some(label) => progress_row(label, on_cancel).pt_4(),
            None => div()
                .pt_4()
                .child(Button::new("sign-in").primary().large().label("Entrar no Strateegia").on_click(on_sign_in)),
        })
        .children(
            activity.error().map(|error| div().pt_4().w_full().max_w(px(520.)).child(Alert::error("error", error))),
        );
    centered_scroll(content)
}
