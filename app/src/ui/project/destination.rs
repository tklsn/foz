use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, button::Button, checkbox::Checkbox};
use gpui_kit::prelude::*;
use gpui_kit::{Context, div};

use super::{ProjectEvent, ProjectView};
use crate::ui::widgets::{choice_row, display_path, muted, section};

impl ProjectView {
    pub(super) fn destination(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (path, chosen) = match &self.settings.read(cx).output {
            Some(dir) => (display_path(dir), true),
            None => ("Nenhuma pasta escolhida".into(), false),
        };
        section("Salvar em")
            .child(choice_row(
                IconName::Folder,
                path,
                chosen,
                Button::new("choose-output")
                    .label(if chosen { "Alterar…" } else { "Escolher…" })
                    .disabled(busy)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::ChooseOutput))),
                cx,
            ))
            .child(muted("Cada projeto ganha uma pasta própria aqui dentro.", cx))
            .child(
                div().pt_1().child(
                    Checkbox::new("fresh")
                        .label("Recomeçar do zero, descartando o que já foi gerado deste projeto nessa pasta")
                        .checked(self.selection.fresh)
                        .disabled(busy)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.selection.fresh = *checked;
                            cx.notify();
                        })),
                ),
            )
    }
}
