//! Os modelos que o provedor informou, para escolher em vez de digitar.

use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, SharedString, TestSupportExt as _, div, px};

use super::ProvidersPage;
use crate::engine::Model;
use crate::ui::widgets::muted;

impl ProvidersPage {
    /// Os modelos que o provedor informou, filtrados pelo que está no campo.
    pub(super) fn suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let typed = self.fields.model.read(cx).value();
        let found = suggest(&self.models, &typed);
        if self.models.is_empty() {
            return None;
        }
        let rows: Vec<_> = found
            .iter()
            .enumerate()
            .map(|(ix, model)| {
                let id = SharedString::from(&model.id);
                let chosen = model.id == typed.as_ref();
                h_flex()
                    .id(("model", ix))
                    .test_support()
                    .role(gpui_kit::Role::Button)
                    .aria_label(id.clone())
                    .tab_index(0)
                    .flex_none()
                    .justify_between()
                    .gap_3()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .when(chosen, |this| this.bg(cx.theme().accent))
                    .hover(|style| style.bg(cx.theme().accent.opacity(0.6)))
                    .focus_visible(|style| style.bg(cx.theme().accent))
                    .child(div().min_w_0().truncate().child(id.clone()))
                    .when(model.name != model.id, |this| {
                        this.child(muted(&model.name, cx).flex_none().max_w(px(180.)).truncate().text_xs())
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.fields.model.update(cx, |input, cx| input.set_value(id.clone(), window, cx));
                        cx.notify();
                    }))
            })
            .collect();
        let empty = rows.is_empty();
        Some(
            div()
                .h(px(if empty { 40. } else { (rows.len() as f32 * 32. + 10.).min(186.) }))
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .child(v_flex().size_full().p_1().overflow_y_scrollbar().children(rows).when(empty, |this| {
                    this.child(muted("Nenhum modelo com esse nome na lista do provedor.", cx).px_2().py_1())
                }))
                .into_any_element(),
        )
    }
}

/// Com um modelo da lista já escolhido, mostra todos, para dar para trocar.
fn suggest<'a>(models: &'a [Model], typed: &str) -> Vec<&'a Model> {
    let query = typed.trim().to_lowercase();
    let chosen = models.iter().any(|model| model.id == typed);
    models
        .iter()
        .filter(|model| {
            chosen || model.id.to_lowercase().contains(&query) || model.name.to_lowercase().contains(&query)
        })
        // Desenhar centenas de linhas deixa a digitação lenta; quem procura, filtra.
        .take(100)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_by_id_or_name() {
        let model = |id: &str, name: &str| Model { id: id.into(), name: name.into() };
        let models = [model("gpt-a", "GPT A"), model("claude-b", "Claude B")];
        let ids = |typed| suggest(&models, typed).iter().map(|model| model.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids(""), ["gpt-a", "claude-b"]);
        assert_eq!(ids("claude b"), ["claude-b"]);
        assert_eq!(ids("GPT"), ["gpt-a"]);
        assert_eq!(ids("gpt-a"), ["gpt-a", "claude-b"]);
        assert!(ids("outro").is_empty());
    }
}
