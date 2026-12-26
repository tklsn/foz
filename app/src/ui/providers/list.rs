//! A coluna com os provedores e a situação de cada um.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, FontWeight, SharedString, TestSupportExt as _, div, px};

use super::{Found, ProvidersPage, count_models};
use crate::providers::{Kind, PROVIDERS, Provider};

impl ProvidersPage {
    pub(super) fn list(&self, stacked: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let mut group = |name: &'static str, kinds: &[Kind]| {
            let rows: Vec<_> = PROVIDERS
                .iter()
                .filter(|provider| kinds.contains(&provider.kind) && self.visible(provider))
                .map(|provider| self.row(provider, cx).into_any_element())
                .collect();
            v_flex()
                .gap_1()
                .child(
                    div()
                        .px_2()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(name),
                )
                .child(
                    div()
                        .grid()
                        .gap_1()
                        // Empilhada, a lista usa duas colunas para o cartão não ficar longe.
                        .grid_cols(if stacked { 2 } else { 1 })
                        .children(rows),
                )
        };
        let local = group("Neste computador", &[Kind::Local]);
        let cloud = group("Na nuvem", &[Kind::Cloud, Kind::Custom]);
        v_flex()
            .map(|this| if stacked { this.w_full() } else { this.w(px(210.)).flex_none() })
            .gap_4()
            .child(local)
            .child(cloud)
            .when(!self.show_all, |this| {
                this.child(
                    h_flex().child(
                        Button::new("show-all-providers")
                            .link()
                            .small()
                            .label(format!("Mostrar todos os {}", PROVIDERS.len()))
                            .on_click(cx.listener(|this, _, _, cx| this.show_all(cx))),
                    ),
                )
            })
    }

    fn row(&self, provider: &'static Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = provider.id == self.provider.id;
        let (status, ready) = self.status(provider, cx);
        let busy = self.busy();
        h_flex()
            .id(provider.id)
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(format!("{}, {status}", provider.name))
            .tab_index(0)
            .w_full()
            .min_w_0()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .map(|this| match (selected, busy) {
                (true, _) => this.bg(cx.theme().accent),
                // Trocar agora interromperia o teste ou a gravação.
                (false, true) => this.opacity(0.5),
                (false, false) => this
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().accent.opacity(0.6)))
                    .focus_visible(|style| style.bg(cx.theme().accent)),
            })
            .child(
                Icon::new(if provider.kind == Kind::Local { IconName::Cpu } else { IconName::Cloud })
                    .small()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(provider.name))
                    .child(div().truncate().text_xs().text_color(cx.theme().muted_foreground).child(status)),
            )
            .child(div().size(px(7.)).flex_none().rounded_full().bg(if ready {
                cx.theme().success
            } else {
                cx.theme().muted_foreground.opacity(0.35)
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                if !this.busy() && this.provider.id != provider.id {
                    this.select(provider, window, cx);
                }
            }))
    }

    /// A linha abaixo do nome e se dá para usar.
    fn status(&self, provider: &Provider, cx: &App) -> (SharedString, bool) {
        let settings = self.settings.read(cx);
        if let Some(active) = settings.active().filter(|active| active.provider.id == provider.id) {
            return (format!("em uso · {}", active.model).into(), true);
        }
        match provider.kind {
            Kind::Local => match self.local.get(provider.id) {
                Some(Found::Models(count)) => (count_models(*count).into(), *count > 0),
                Some(Found::Checking) => ("procurando…".into(), false),
                Some(Found::Nothing) | None => ("não encontrado".into(), false),
            },
            _ if settings.has_key(provider) => ("chave guardada".into(), true),
            Kind::Custom => ("outra URL".into(), false),
            Kind::Cloud => ("sem chave".into(), false),
        }
    }
}
