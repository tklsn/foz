//! Procurar, testar, salvar e remover: tudo o que conversa com o motor e com o cofre.

use gpui_kit::component::input::InputState;
use gpui_kit::{App, Context, Entity, Window};

use super::{Feedback, Found, ProvidersPage, count_models};
use crate::keys;
use crate::providers::{Kind, Provider};
use crate::settings::Active;

/// O que foi digitado, já conferido.
struct Form {
    url: Option<String>,
    model: String,
    key: Option<String>,
}

impl ProvidersPage {
    /// Procura um servidor deste computador, sem avisar se ele não estiver aberto.
    pub(super) fn probe(&mut self, provider: &'static Provider, cx: &mut Context<Self>) {
        let saved = self.settings.read(cx).providers.get(provider.id).and_then(|saved| saved.url.clone());
        let ai = Active { provider, url: saved.unwrap_or_else(|| provider.url.into()), model: String::new() };
        let engine = self.engine.clone();
        self.local.entry(provider.id).or_insert(Found::Checking);
        self._probes.push(cx.spawn(async move |this, cx| {
            let result = engine.models(ai, None).await;
            let _ = this.update(cx, |this, cx| {
                let found = result.as_ref().map_or(Found::Nothing, |models| Found::Models(models.len()));
                this.local.insert(provider.id, found);
                if let Ok(models) = result
                    && this.provider.id == provider.id
                {
                    this.models = models;
                }
                cx.notify();
            });
        }));
    }

    /// Confere os campos. O teste dispensa o modelo, que ele ajuda a escolher.
    fn form(&self, needs_model: bool, cx: &App) -> Result<Form, &'static str> {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let filled = |text: String| Some(text).filter(|text| !text.is_empty());
        let url = filled(text(&self.fields.url)).filter(|_| self.provider.accepts_url());
        let key = filled(text(&self.fields.key)).filter(|_| self.provider.accepts_key());
        let model = text(&self.fields.model);
        match &url {
            Some(url) if !url.starts_with("http://") && !url.starts_with("https://") => {
                return Err("Informe uma URL completa, com http:// ou https://.");
            }
            None if self.provider.kind == Kind::Custom => return Err("Informe a URL da API."),
            _ => {}
        }
        if self.provider.needs_key() && key.is_none() && !self.settings.read(cx).has_key(self.provider) {
            return Err("Informe a chave de API.");
        }
        if needs_model && model.is_empty() {
            return Err("Escolha o modelo. “Testar conexão” mostra os disponíveis.");
        }
        Ok(Form { url, model, key })
    }

    fn checked_form(&mut self, needs_model: bool, cx: &mut Context<Self>) -> Option<Form> {
        cx.notify();
        match self.form(needs_model, cx) {
            Ok(form) => {
                self.feedback = None;
                Some(form)
            }
            Err(message) => {
                self.feedback = Some(Feedback::Error(message.into()));
                None
            }
        }
    }

    /// Usa o que está na tela, mesmo que ainda não tenha sido salvo.
    pub(super) fn test(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.checked_form(false, cx) else { return };
        let (engine, settings, provider) = (self.engine.clone(), self.settings.clone(), self.provider);
        let task = cx.spawn(async move |this, cx| {
            let result = async {
                let key = match form.key {
                    None if provider.accepts_key() => keys::load(&settings, provider, cx).await?,
                    typed => typed,
                };
                let url = form.url.unwrap_or_else(|| provider.url.into());
                engine.models(Active { provider, url, model: String::new() }, key).await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.running = None;
                this.feedback = Some(match result {
                    Ok(models) => {
                        if provider.kind == Kind::Local {
                            this.local.insert(provider.id, Found::Models(models.len()));
                        }
                        this.models = models;
                        match this.models.len() {
                            0 => Feedback::Warning("Conectou, mas o provedor não informou nenhum modelo.".into()),
                            count => {
                                Feedback::Success(format!("Conexão estabelecida: {}.", count_models(count)).into())
                            }
                        }
                    }
                    Err(error) => {
                        this.models.clear();
                        Feedback::Error(error.to_string().into())
                    }
                });
                cx.notify();
            });
        });
        self.running = Some(("Testando…", task));
    }

    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.checked_form(true, cx) else { return };
        let (settings, provider) = (self.settings.clone(), self.provider);
        let task = cx.spawn_in(window, async move |this, cx| {
            let stored = match form.key {
                Some(key) => keys::save(&settings, provider, key, cx).await,
                None => true,
            };
            let result = settings.update(cx, |settings, cx| {
                let saved = settings.providers.entry(provider.id.into()).or_default();
                saved.url = form.url;
                saved.model = form.model;
                settings.provider = Some(provider.id.into());
                cx.notify();
                settings.save()
            });
            let _ = this.update_in(cx, |this, window, cx| {
                this.running = None;
                // Recria os campos: a chave salva não fica na tela.
                this.fields = Self::fields(provider, &this.settings, window, cx);
                this.feedback = Some(match result {
                    Err(error) => {
                        Feedback::Error(format!("Vale só até fechar o app: não foi possível salvar ({error}).").into())
                    }
                    Ok(()) if !stored => Feedback::Warning(
                        "Salvo, menos a chave: este sistema não tem um cofre de senhas disponível. \
                         Ela vale até você fechar o app."
                            .into(),
                    ),
                    Ok(()) => Feedback::Success(format!("Salvo. O Foz vai gerar com {}.", provider.name).into()),
                });
                cx.notify();
            });
        });
        self.running = Some(("Salvando…", task));
    }

    pub(super) fn remove_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (settings, provider) = (self.settings.clone(), self.provider);
        self.feedback = None;
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = keys::remove(&settings, provider, cx).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.running = None;
                this.fields = Self::fields(provider, &this.settings, window, cx);
                this.feedback = Some(match result {
                    Ok(()) => Feedback::Success("Chave removida.".into()),
                    Err(error) => Feedback::Error(error.to_string().into()),
                });
                this.settings.update(cx, |_, cx| cx.notify());
                cx.notify();
            });
        });
        self.running = Some(("Removendo…", task));
        cx.notify();
    }
}
