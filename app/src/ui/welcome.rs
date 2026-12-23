//! Tela inicial, antes de entrar.

use gpui_kit::component::{
    Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Div, Window, div, px};

use super::activity::Activity;
use super::widgets::{logo, muted, progress_row, title};

pub fn welcome(
    activity: &Activity,
    on_sign_in: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .child(logo(px(88.)))
        .child(title("Foz").text_3xl())
        .child(muted("As discussões do Strateegia viram requisitos, arquitetura e épicos.", cx))
        .child(match activity.label() {
            Some(label) => progress_row(label, on_cancel).pt_4(),
            None => div()
                .pt_4()
                .child(Button::new("sign-in").primary().large().label("Entrar no Strateegia").on_click(on_sign_in)),
        })
        .children(activity.error().map(|error| div().pt_4().max_w(px(520.)).child(Alert::error("error", error))))
}
