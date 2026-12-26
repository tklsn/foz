//! O aviso de “Pronto”, com os botões para abrir o resultado aqui ou em outro app da família.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, FontWeight, Window, div, px};

use super::widgets::display_path;

/// O projeto completo, gravado pelo motor (`STATE_FILE` em src/deliverables.ts).
const STATE_FILE: &str = "projeto.deck.json";
/// O índice dos entregáveis, com links para todos.
pub const INDEX: &str = "README.md";
const BRIEFING: &str = "00-briefing.md";

/// Sem `sofia`, o endereço dela, o botão correspondente não aparece.
pub fn finished(
    dir: PathBuf,
    sofia: Option<String>,
    on_read: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    on_deck: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    // Só o briefing não gera o arquivo do projeto.
    let has_state = dir.join(STATE_FILE).is_file();
    let sofia = sofia.map(|url| (url, dir.clone()));
    v_flex()
        .gap_3()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().success)
        .child(
            // Sem largura, os botões descem para baixo do caminho.
            h_flex()
                .flex_wrap()
                .gap_3()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w(px(220.))
                        .gap_3()
                        .child(Icon::new(IconName::CircleCheck).text_color(cx.theme().success))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child("Pronto"))
                                .child(
                                    div()
                                        .truncate()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(display_path(&dir)),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(Button::new("read-output").primary().small().label("Ler").on_click(
                            move |_, window, cx| on_read(if has_state { INDEX } else { BRIEFING }, window, cx),
                        ))
                        .child(
                            Button::new("open-output")
                                .outline()
                                .small()
                                .label("Abrir pasta")
                                .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                        ),
                ),
        )
        .when(has_state, |this| {
            this.child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("open-deck")
                            .outline()
                            .small()
                            .label("Abrir no D.E.C.K")
                            .tooltip("Precisa do D.E.C.K 2.3.1 ou mais novo instalado")
                            .on_click(on_deck),
                    )
                    .children(sofia.map(|(url, dir)| {
                        Button::new("open-sofia")
                            .outline()
                            .small()
                            .label("Abrir na SofIA")
                            .tooltip("Abre a SofIA e a pasta: em “Importar projeto”, escolha o projeto.deck.json")
                            .on_click(move |_, _, cx| {
                                cx.open_with_system(&dir);
                                cx.open_url(&format!("{url}/create?import=1"));
                            })
                    })),
            )
        })
}

/// O D.E.C.K instalado abre este endereço e importa o projeto da pasta.
pub fn deck_url(dir: &Path) -> String {
    format!("deck://import?file={}", percent_encode(&dir.join(STATE_FILE).to_string_lossy()))
}

/// Como o `encodeURIComponent`, mas codifica também `!'()*`.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_path_for_the_deck() {
        assert_eq!(percent_encode("/a b/ação&#%+.json"), "%2Fa%20b%2Fa%C3%A7%C3%A3o%26%23%25%2B.json");
        assert_eq!(percent_encode(r"C:\x"), "C%3A%5Cx");
        assert!(deck_url(Path::new("/x")).starts_with("deck://import?file=%2Fx"));
        assert!(deck_url(Path::new("/x")).ends_with("projeto.deck.json"));
    }
}
