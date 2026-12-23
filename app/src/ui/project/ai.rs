use gpui_kit::assets::IconName;
use gpui_kit::component::{Disableable as _, button::Button};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString};

use super::{ProjectEvent, ProjectView};
use crate::ui::widgets::{choice_row, section};

impl ProjectView {
    pub(super) fn ai(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.settings.read(cx).active();
        let chosen = active.is_some();
        let text: SharedString = match active {
            Some(active) => format!("{} · {}", active.provider.name, active.model).into(),
            None => "Nenhum provedor configurado".into(),
        };
        section("Gerar com").child(choice_row(
            IconName::Sparkles,
            text,
            chosen,
            Button::new("choose-ai")
                .label(if chosen { "Alterar…" } else { "Configurar…" })
                .disabled(busy)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::ChooseAi))),
            cx,
        ))
    }
}
