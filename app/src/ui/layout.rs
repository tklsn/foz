//! A largura da janela decide o arranjo das telas. As medidas ficam aqui para todas mudarem juntas.

use gpui_kit::{Pixels, Window, px};

pub const SIDEBAR_WIDTH: Pixels = px(280.);

/// Abaixo disto, a barra lateral sai do lado do conteúdo e abre por cima dele, com um botão.
const WITH_SIDEBAR: Pixels = px(860.);

pub fn sidebar_beside(window: &Window) -> bool {
    window.viewport_size().width >= WITH_SIDEBAR
}

/// O espaço que sobra para a tela aberta, já sem a barra lateral.
pub fn content_width(window: &Window) -> Pixels {
    let width = window.viewport_size().width;
    if sidebar_beside(window) { width - SIDEBAR_WIDTH } else { width }
}
