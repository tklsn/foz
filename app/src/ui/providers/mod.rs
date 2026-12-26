//! Provedores de IA: escolher um, informar a chave e o modelo.

mod actions;
mod card;
mod list;
mod models;

use std::collections::HashMap;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, EventEmitter, SharedString, Subscription, Task, Window, div, px};

use super::layout::content_width;
use super::widgets::{muted, title};
use crate::engine::{Engine, Model};
use crate::providers::{self, Kind, PROVIDERS, Provider};
use crate::settings::Settings;

/// Pediu para voltar à tela anterior.
pub struct Close;

enum Feedback {
    Success(SharedString),
    Warning(SharedString),
    Error(SharedString),
}

/// O que um servidor deste computador respondeu.
#[derive(Clone, Copy)]
enum Found {
    Checking,
    Models(usize),
    Nothing,
}

pub struct ProvidersPage {
    engine: Engine,
    settings: Entity<Settings>,
    provider: &'static Provider,
    fields: Fields,
    show_all: bool,
    models: Vec<Model>,
    local: HashMap<&'static str, Found>,
    feedback: Option<Feedback>,
    /// Teste, gravação ou remoção em andamento. Largar a tarefa a interrompe.
    running: Option<(&'static str, Task<()>)>,
    _probes: Vec<Task<()>>,
}

struct Fields {
    url: Entity<InputState>,
    key: Entity<InputState>,
    model: Entity<InputState>,
    _model_changed: Subscription,
}

impl EventEmitter<Close> for ProvidersPage {}

impl ProvidersPage {
    pub fn new(engine: Engine, settings: Entity<Settings>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let provider = settings.read(cx).provider.as_deref().and_then(providers::find).unwrap_or(&PROVIDERS[0]);
        let fields = Self::fields(provider, &settings, window, cx);
        let mut page = Self {
            engine,
            settings,
            provider,
            fields,
            show_all: !provider.featured,
            models: Vec::new(),
            local: HashMap::new(),
            feedback: None,
            running: None,
            _probes: Vec::new(),
        };
        for provider in PROVIDERS {
            if provider.kind == Kind::Local && page.visible(provider) {
                page.probe(provider, cx);
            }
        }
        page
    }

    fn fields(
        provider: &'static Provider,
        settings: &Entity<Settings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Fields {
        let saved = settings.read(cx).providers.get(provider.id).cloned().unwrap_or_default();
        let has_key = settings.read(cx).has_key(provider);
        let url_example = if provider.url.is_empty() { "https://sua-api.exemplo.com/v1/" } else { provider.url };
        let key_example = if has_key { "Colar outra chave" } else { provider.key_example };
        let url = cx.new(|cx| {
            InputState::new(window, cx).placeholder(url_example).default_value(saved.url.unwrap_or_default())
        });
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(key_example));
        let model = cx.new(|cx| InputState::new(window, cx).placeholder("Nome do modelo").default_value(saved.model));
        // A lista de modelos acompanha o que é digitado.
        let _model_changed = cx.subscribe(&model, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Fields { url, key, model, _model_changed }
    }

    fn visible(&self, provider: &Provider) -> bool {
        self.show_all || provider.featured
    }

    fn busy(&self) -> bool {
        self.running.is_some()
    }

    fn select(&mut self, provider: &'static Provider, window: &mut Window, cx: &mut Context<Self>) {
        self.provider = provider;
        self.fields = Self::fields(provider, &self.settings, window, cx);
        self.models.clear();
        self.feedback = None;
        if provider.kind == Kind::Local {
            self.probe(provider, cx);
        }
        cx.notify();
    }

    fn show_all(&mut self, cx: &mut Context<Self>) {
        self.show_all = true;
        for provider in PROVIDERS.iter().filter(|provider| provider.kind == Kind::Local && !provider.featured) {
            self.probe(provider, cx);
        }
        cx.notify();
    }
}

impl Render for ProvidersPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Sem largura para a lista e o cartão lado a lado, um fica embaixo do outro.
        let stacked = content_width(window) < px(560.);
        let header: Div = h_flex()
            .items_start()
            .justify_between()
            .gap_4()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(title("Provedores de IA").text_2xl())
                    .child(muted("As chaves ficam neste computador e só vão para o provedor escolhido.", cx)),
            )
            .child(
                Button::new("close-providers")
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .tooltip("Fechar")
                    .accessibility_label("Fechar")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
            );
        v_flex()
            .w_full()
            .max_w(px(860.))
            .map(|this| if stacked { this.px_4() } else { this.px_8() })
            .pt_4()
            .pb_8()
            .gap_6()
            .child(header)
            .child(if stacked {
                v_flex().gap_6().child(self.list(true, cx)).child(self.card(cx))
            } else {
                h_flex()
                    .items_start()
                    .gap_6()
                    .child(self.list(false, cx))
                    .child(div().flex_1().min_w_0().child(self.card(cx)))
            })
    }
}

fn count_models(count: usize) -> String {
    match count {
        1 => "1 modelo encontrado".into(),
        _ => format!("{count} modelos encontrados"),
    }
}
