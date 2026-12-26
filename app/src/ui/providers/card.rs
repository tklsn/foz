//! O formulário do provedor selecionado.

use gpui_kit::Context;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::prelude::*;

use super::{Feedback, ProvidersPage};
use crate::ui::widgets::{muted, section, title};

impl ProvidersPage {
    pub(super) fn card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let provider = self.provider;
        let settings = self.settings.read(cx);
        let has_key = settings.has_key(provider);
        let hint = settings.providers.get(provider.id).and_then(|saved| saved.key_hint.clone());
        let in_use = settings.active().is_some_and(|active| active.provider.id == provider.id);
        let running = self.running.as_ref().map(|(label, _)| *label);
        v_flex()
            .min_w_0()
            .gap_5()
            .p_5()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .child(v_flex().gap_1().child(title(provider.name).text_lg()).child(muted(provider.description, cx)))
            .when(provider.accepts_url(), |this| {
                this.child(
                    section("URL da API")
                        .child(Input::new(&self.fields.url).aria_label("URL da API").disabled(self.busy())),
                )
            })
            .when(provider.accepts_key(), |this| {
                let label = match (has_key, provider.needs_key()) {
                    (true, _) => "Trocar a chave de API",
                    (false, true) => "Chave de API",
                    (false, false) => "Chave de API (opcional)",
                };
                this.child(
                    section(label)
                        .child(Input::new(&self.fields.key).aria_label(label).mask_toggle().disabled(self.busy()))
                        .when(has_key, |this| {
                            let text = match hint.as_deref() {
                                Some("") => "Guardada no cofre do sistema.".into(),
                                Some(end) => format!("Guardada no cofre do sistema. Termina em ····{end}."),
                                None => "Vale até você fechar o app.".into(),
                            };
                            this.child(
                                h_flex().flex_wrap().justify_between().gap_2().child(muted(text, cx).text_xs()).child(
                                    Button::new("remove-key")
                                        .ghost()
                                        .xsmall()
                                        .label("Remover chave")
                                        .disabled(self.busy())
                                        .on_click(cx.listener(|this, _, window, cx| this.remove_key(window, cx))),
                                ),
                            )
                        }),
                )
            })
            .child(
                section("Modelo")
                    .child(Input::new(&self.fields.model).aria_label("Modelo").cleanable(true).disabled(self.busy()))
                    .children(self.suggestions(cx)),
            )
            .children(self.feedback.as_ref().map(|feedback| match feedback {
                Feedback::Success(text) => Alert::success("provider-feedback", text.clone()),
                Feedback::Warning(text) => Alert::warning("provider-feedback", text.clone()),
                Feedback::Error(text) => Alert::error("provider-feedback", text.clone()),
            }))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        Button::new("test-provider")
                            .outline()
                            .icon(IconName::Plug)
                            .label(running.unwrap_or("Testar conexão"))
                            .loading(running.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.test(cx))),
                    )
                    .child(
                        Button::new("save-provider")
                            .primary()
                            .label(if in_use { "Salvar" } else { "Salvar e usar" })
                            .disabled(self.busy())
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}
