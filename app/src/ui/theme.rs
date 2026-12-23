use std::rc::Rc;

use gpui_kit::component::Theme;
use gpui_kit::{App, SharedString, Window};

/// Segue o tema claro ou escuro do sistema.
pub fn follow_system_theme(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
}

/// A cor do Foz nos botões e caixas de seleção, nos dois temas.
pub fn brand_themes(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    for config in [&mut theme.light_theme, &mut theme.dark_theme] {
        let colors = &mut Rc::make_mut(config).colors;
        let set = |color: &'static str| Some(SharedString::from(color));
        colors.primary = set("#0B6E75");
        colors.primary_hover = set("#095D63");
        colors.primary_active = set("#074C51");
        colors.primary_foreground = set("#FFFFFF");
        colors.button_primary = set("#0B6E75");
        colors.button_primary_hover = set("#095D63");
        colors.button_primary_active = set("#074C51");
        colors.button_primary_foreground = set("#FFFFFF");
    }
}
