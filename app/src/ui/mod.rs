//! Janela principal: entrar → escolher o projeto → gerar os entregáveis.

mod activity;
mod documents;
mod finished;
mod layout;
mod project;
mod providers;
mod reader;
#[cfg(test)]
mod screens;
mod sidebar;
mod theme;
mod welcome;
mod widgets;
mod workspace;

use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, KeyBinding, Menu, MenuItem, WindowBounds, WindowDecorations, WindowOptions, actions, px, size};

use crate::engine::Engine;
use workspace::Workspace;

actions!(foz, [Quit]);

/// O mesmo identificador dos instaladores: liga a janela ao ícone do app no Linux.
const APP_ID: &str = "foz";

pub fn run() {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(|cx| {
        gpui_kit::init(cx);
        theme::brand_themes(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let quit = if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" };
        cx.bind_keys([KeyBinding::new(quit, Quit, None)]);
        cx.set_menus([Menu::new("Foz").items([MenuItem::action("Encerrar", Quit)])]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1040.), px(720.)), cx))),
            window_min_size: Some(size(px(420.), px(480.))),
            // No Linux, quem desenha a moldura é o app. Nos outros sistemas, esta opção não muda nada.
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some(APP_ID.into()),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            theme::follow_system_theme(window, cx);
            window.set_window_title("Foz");
            window.observe_window_appearance(theme::follow_system_theme).detach();
            // Como no CLI: o token do ambiente dispensa o login.
            let token = std::env::var("STRATEEGIA_TOKEN").ok().filter(|token| !token.is_empty());
            cx.new(|cx| {
                let mut workspace = Workspace::new(Engine::from_env(), token, window, cx);
                workspace.restore(cx);
                workspace
            })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
