//! A configuração (mapas, pasta e IA) recolhida numa linha, para as etapas ficarem em foco.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, div, px};

use super::ProjectView;
use crate::ui::widgets::{display_path, muted};

impl ProjectView {
    /// Com `compact`, um resumo com o botão de reabrir; aberto, as três seções inteiras.
    pub(super) fn setup(&self, compact: bool, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = !compact || self.setup_open;
        let full = || v_flex().gap_6();
        let sections =
            open.then(|| full().child(self.maps(busy, cx)).child(self.destination(busy, cx)).child(self.ai(busy, cx)));
        if !compact {
            return full().children(sections);
        }
        let settings = self.settings.read(cx);
        let summary = summary(
            self.selection.chosen.len(),
            self.selection.maps.as_ref().map_or(0, Vec::len),
            settings.output.as_deref().map(|dir| shorten(&display_path(dir), PATH_IN_SUMMARY)),
            settings.active().map(|ai| format!("{} · {}", ai.provider.name, ai.model)),
            self.selection.fresh,
        );
        v_flex()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex().flex_wrap().gap_3().child(div().flex_1().min_w(px(280.)).child(muted(summary, cx))).child(
                    Button::new("toggle-setup")
                        .ghost()
                        .small()
                        .icon(if open { IconName::ChevronUp } else { IconName::ChevronDown })
                        .label(if open { "Ocultar opções" } else { "Alterar opções" })
                        .aria_expanded(open)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.setup_open = !this.setup_open;
                            cx.notify();
                        })),
                ),
            )
            .children(sections)
    }
}

/// Caracteres da pasta no resumo: cabe numa linha mesmo na tela estreita.
const PATH_IN_SUMMARY: usize = 40;

/// Tira o meio de um caminho longo: o começo e o fim dizem onde se está.
fn shorten(path: &str, max: usize) -> String {
    let length = path.chars().count();
    if length <= max {
        return path.into();
    }
    let head = max / 3;
    let start: String = path.chars().take(head).collect();
    let end: String = path.chars().skip(length - (max - head - 1)).collect();
    format!("{start}…{end}")
}

fn summary(chosen: usize, maps: usize, dir: Option<String>, ai: Option<String>, fresh: bool) -> String {
    let maps = match (chosen, maps) {
        (0, _) => "Nenhum mapa escolhido".into(),
        (1, 1) => "1 mapa".into(),
        (chosen, maps) if chosen == maps => format!("{maps} mapas"),
        (chosen, maps) => format!("{chosen} de {maps} mapas"),
    };
    let dir = dir.unwrap_or_else(|| "nenhuma pasta escolhida".into());
    let ai = ai.unwrap_or_else(|| "nenhuma IA configurada".into());
    // Recomeçar apaga o que já existe: não pode ficar escondido.
    let fresh = if fresh { " · recomeçando do zero" } else { "" };
    format!("{maps} · {dir} · {ai}{fresh}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_long_paths_in_the_middle() {
        assert_eq!(shorten("~/curto", 9), "~/curto");
        assert_eq!(shorten("~/ação/muito/longa/demais", 12), "~/aç…/demais");
    }

    #[test]
    fn summarizes_the_choices() {
        let some = |text: &str| Some(text.to_string());
        assert_eq!(summary(3, 3, some("~/x"), some("IA · m"), false), "3 mapas · ~/x · IA · m");
        assert_eq!(
            summary(1, 3, None, None, true),
            "1 de 3 mapas · nenhuma pasta escolhida · nenhuma IA configurada · recomeçando do zero"
        );
        assert!(summary(0, 2, None, None, false).starts_with("Nenhum mapa escolhido"));
    }
}
