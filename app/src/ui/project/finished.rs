use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, button::Button, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Context, FontWeight, div};

use super::ProjectView;
use crate::ui::widgets::display_path;

impl ProjectView {
    pub(super) fn finished(&self, dir: PathBuf, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().success)
            .child(Icon::new(IconName::CircleCheck).text_color(cx.theme().success))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Pronto"))
                    .child(
                        div().truncate().text_sm().text_color(cx.theme().muted_foreground).child(display_path(&dir)),
                    ),
            )
            .child(
                Button::new("open-output")
                    .outline()
                    .small()
                    .label("Abrir pasta")
                    .on_click(move |_, _, cx| cx.open_with_system(&dir)),
            )
    }
}
