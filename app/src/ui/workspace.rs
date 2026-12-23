//! Orquestração: sessão, comandos do motor e qual tela aparece.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::{
    ActiveTheme as _, TITLE_BAR_HEIGHT, TitleBar, alert::Alert, h_flex, scroll::ScrollableElement as _, v_flex,
    window_border,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, Entity, PathPromptOptions, WeakEntity, Window, div, px, transparent_black,
};

use super::activity::Activity;
use super::finished::{deck_url, finished};
use super::project::{ProjectEvent, ProjectView};
use super::providers::{Close, ProvidersPage};
use super::sidebar::{Sidebar, SidebarEvent};
use super::welcome::welcome;
use super::widgets::{muted, progress_row};
use crate::engine::{Access, Engine, Event, Outcome, Project, Session};
use crate::keys;
use crate::settings::{Active, Settings};

pub struct Workspace {
    engine: Engine,
    token: Option<String>,
    settings: Entity<Settings>,
    activity: Entity<Activity>,
    sidebar: Entity<Sidebar>,
    /// Troque por `set_project`, que mantém a barra lateral em dia.
    project: Option<Entity<ProjectView>>,
    /// Aberta, fica no lugar do projeto, que continua como estava.
    providers: Option<Entity<ProvidersPage>>,
    /// A pasta do último arquivo importado, enquanto nenhum projeto é aberto.
    imported: Option<PathBuf>,
}

impl Workspace {
    pub fn new(engine: Engine, token: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activity = cx.new(|_| Activity::default());
        let sidebar = cx.new(|cx| Sidebar::new(activity.clone(), window, cx));
        cx.subscribe_in(&sidebar, window, |this, _, event: &SidebarEvent, window, cx| match event {
            SidebarEvent::Open(project) => this.open_project(project.clone(), window, cx),
            SidebarEvent::Reload => this.reload(cx),
            SidebarEvent::Import => this.import(cx),
            SidebarEvent::OpenProviders => this.open_providers(window, cx),
            SidebarEvent::SignOut => this.sign_out(cx),
        })
        .detach();
        Self {
            engine,
            token,
            settings: cx.new(|_| Settings::load()),
            activity,
            sidebar,
            project: None,
            providers: None,
            imported: None,
        }
    }

    /// Volta à tela inicial.
    fn signed_out(&mut self, cx: &mut Context<Self>) {
        self.activity.update(cx, |activity, cx| {
            activity.stop(cx);
            activity.set_error(None, cx);
        });
        self.token = None;
        self.sidebar.update(cx, |sidebar, cx| sidebar.set_projects(None, cx));
        self.providers = None;
        self.set_project(None, cx);
    }

    fn set_project(&mut self, project: Option<Entity<ProjectView>>, cx: &mut Context<Self>) {
        self.project = project;
        self.imported = None;
        self.mark_open(cx);
    }

    /// Com os provedores abertos nenhum projeto fica marcado: clicar nele volta para ele.
    fn mark_open(&mut self, cx: &mut Context<Self>) {
        let project = self.project.as_ref().filter(|_| self.providers.is_none());
        let open = project.map(|project| project.read(cx).id().to_string());
        self.sidebar.update(cx, |sidebar, cx| sidebar.set_open(open, cx));
        cx.notify();
    }

    fn set_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.activity.update(cx, |activity, cx| activity.set_error(Some(error.into()), cx));
    }

    /// Entra com a sessão salva, sem abrir a janela de login.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        self.start("Procurando a sua sessão…", vec!["list".into()], false, cx);
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.start("Aguardando o login na outra janela…", vec!["list".into()], true, cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.start("Lendo os seus projetos…", vec!["list".into()], true, cx);
    }

    fn open_providers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.providers.is_some() {
            return;
        }
        let page = cx.new(|cx| ProvidersPage::new(self.engine.clone(), self.settings.clone(), window, cx));
        cx.subscribe(&page, |this, _, _: &Close, cx| this.close_providers(cx)).detach();
        self.providers = Some(page);
        self.mark_open(cx);
    }

    fn close_providers(&mut self, cx: &mut Context<Self>) {
        self.providers = None;
        self.mark_open(cx);
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = engine.logout().await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.signed_out(cx),
                Err(error) => {
                    this.activity.update(cx, |activity, cx| activity.stop(cx));
                    this.set_error(error.to_string(), cx);
                }
            });
        });
        self.activity.update(cx, |activity, cx| activity.begin("Saindo…", task, cx));
    }

    fn open_project(&mut self, project: Project, window: &mut Window, cx: &mut Context<Self>) {
        self.providers = None;
        if self.project.as_ref().is_some_and(|open| open.read(cx).id() == project.id) {
            return self.mark_open(cx);
        }
        let args = vec!["maps".into(), project.id.clone()];
        let view = cx.new(|_| ProjectView::new(project, self.activity.clone(), self.settings.clone()));
        cx.subscribe_in(&view, window, |this, _, event: &ProjectEvent, window, cx| match event {
            ProjectEvent::Convert { briefing_only: false } if this.settings.read(cx).active().is_none() => {
                this.open_providers(window, cx)
            }
            ProjectEvent::Convert { briefing_only } => this.convert(*briefing_only, cx),
            ProjectEvent::Cancel => this.cancel(cx),
            ProjectEvent::ChooseOutput => this.choose_output(None, cx),
            ProjectEvent::ChooseAi => this.open_providers(window, cx),
            ProjectEvent::OpenInDeck(dir) => this.open_in_deck(dir, cx),
        })
        .detach();
        self.set_project(Some(view), cx);
        self.start("Lendo os mapas…", args, true, cx);
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.activity.update(cx, |activity, cx| activity.stop(cx));
        // Sem mapas não há o que mostrar na tela do projeto.
        if self.project.as_ref().is_some_and(|project| !project.read(cx).has_maps()) {
            self.set_project(None, cx);
        }
    }

    /// Pergunta a pasta de saída e, com `then_convert`, segue para a geração (`true` = só o briefing).
    fn choose_output(&mut self, then_convert: Option<bool>, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Salvar aqui".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = answer.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        let Some(dir) = paths.into_iter().next() else { return };
                        this.set_output(dir, cx);
                        if let Some(briefing_only) = then_convert.filter(|_| !this.activity.read(cx).busy()) {
                            this.convert(briefing_only, cx);
                        }
                    }
                    Ok(Err(error)) => this.set_error(format!("Não foi possível escolher a pasta: {error}"), cx),
                    // Fechou sem escolher.
                    Ok(Ok(None)) | Err(_) => {}
                }
            });
        })
        .detach();
    }

    fn set_output(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let saved = self.settings.update(cx, |settings, cx| {
            settings.output = Some(dir);
            cx.notify();
            settings.save()
        });
        if let Some(project) = &self.project {
            project.update(cx, |project, cx| project.output_changed(cx));
        }
        self.imported = None;
        let error = saved.err().map(|error| format!("A pasta não será lembrada: {error}").into());
        self.activity.update(cx, |activity, cx| activity.set_error(error, cx));
    }

    fn convert(&mut self, briefing_only: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else { return };
        let Some(base) = &self.settings.read(cx).output else { return self.choose_output(Some(briefing_only), cx) };
        let Some(args) = project.read(cx).convert_args(base, briefing_only) else { return };
        project.update(cx, |project, cx| project.clear_results(cx));
        let label = if briefing_only { "Montando o briefing…" } else { "Gerando os entregáveis…" };
        let ai = self.settings.read(cx).active().filter(|_| !briefing_only);
        self.start_with(ai, label, args, true, cx);
        self.activity.update(cx, |activity, cx| activity.mark_generating(cx));
    }

    /// Grava os entregáveis de um projeto exportado por outro app da família. Não usa a IA.
    fn import(&mut self, cx: &mut Context<Self>) {
        let Some(base) = self.settings.read(cx).output.clone() else {
            // Sem a pasta de saída, primeiro ela; o botão continua ali para o arquivo.
            return self.choose_output(None, cx);
        };
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importar".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = answer.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) if !this.activity.read(cx).busy() => {
                    let Some(file) = paths.into_iter().next() else { return };
                    this.providers = None;
                    this.set_project(None, cx);
                    this.start("Importando o projeto…", import_args(&file, &base), true, cx);
                }
                Ok(Err(error)) => this.set_error(format!("Não foi possível escolher o arquivo: {error}"), cx),
                // Fechou sem escolher.
                _ => {}
            });
        })
        .detach();
    }

    fn open_in_deck(&mut self, dir: &Path, cx: &mut Context<Self>) {
        self.activity.update(cx, |activity, cx| activity.set_error(None, cx));
        let url = deck_url(dir);
        // Pelo `open`, e não pelo `cx.open_url`, que não avisa quando nenhum app aceita o endereço.
        let opened = cx
            .background_executor()
            .spawn(async move { open::that_detached_with_timeout(url, Duration::from_secs(5)) });
        cx.spawn(async move |this, cx| {
            if opened.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.set_error(
                        "Não foi possível abrir o D.E.C.K. Confira se ele está instalado e atualizado, ou use \
                         “Importar projeto” nele com o arquivo projeto.deck.json da pasta."
                            .into(),
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    fn start(&mut self, label: &'static str, args: Vec<String>, interactive: bool, cx: &mut Context<Self>) {
        self.start_with(None, label, args, interactive, cx);
    }

    /// Roda um comando do motor, entrando antes se for preciso e uma vez mais se a sessão venceu.
    fn start_with(
        &mut self,
        ai: Option<Active>,
        label: &'static str,
        args: Vec<String>,
        interactive: bool,
        cx: &mut Context<Self>,
    ) {
        let (engine, settings) = (self.engine.clone(), self.settings.clone());
        let mut token = self.token.clone();
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = async {
                let key = match &ai {
                    Some(ai) if ai.provider.accepts_key() => keys::load(&settings, ai.provider, cx).await?,
                    _ => None,
                };
                let mut access = Access { token: None, ai, key };
                let mut retried = false;
                loop {
                    let current = match token.take() {
                        Some(token) => token,
                        None => match engine.login(interactive).await? {
                            Session::Token(token) => token,
                            Session::None => return Ok(None),
                        },
                    };
                    access.token = Some(current);
                    let outcome = engine
                        .run(&args, &access, |event| {
                            let _ = this.update(cx, |this, cx| this.apply(event, cx));
                        })
                        .await?;
                    match outcome {
                        Outcome::Finished => return Ok(access.token),
                        Outcome::Expired if !retried => retried = true,
                        Outcome::Expired => anyhow::bail!("O Strateegia recusou o acesso, mesmo após um novo login."),
                    }
                }
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.activity.update(cx, |activity, cx| activity.stop(cx));
                match result {
                    Ok(Some(token)) => {
                        this.token = Some(token);
                        if let Some(project) = &this.project {
                            project.update(cx, |project, cx| project.succeeded(cx));
                        }
                    }
                    // Login cancelado: volta para a tela inicial.
                    Ok(None) => this.signed_out(cx),
                    Err(error) => this.set_error(error.to_string(), cx),
                }
            });
        });
        self.activity.update(cx, |activity, cx| activity.begin(label, task, cx));
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        if let Event::Projects { projects } = event {
            self.sidebar.update(cx, |sidebar, cx| sidebar.set_projects(Some(projects), cx));
        } else if let Some(project) = &self.project {
            project.update(cx, |project, cx| project.apply(event, cx));
        } else if let Event::Done { dir } = event {
            self.imported = Some(dir);
            cx.notify();
        }
    }

    /// O que aparece ao lado da barra lateral.
    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        match (&self.providers, &self.project) {
            (Some(page), _) => v_flex().size_full().overflow_y_scrollbar().child(page.clone()).into_any_element(),
            (None, Some(project)) => {
                v_flex().size_full().overflow_y_scrollbar().child(project.clone()).into_any_element()
            }
            (None, None) => self.no_project(cx).into_any_element(),
        }
    }

    fn no_project(&self, cx: &mut Context<Self>) -> Div {
        let activity = self.activity.read(cx);
        let (label, error) = (activity.label(), activity.error());
        let imported = self.imported.clone().filter(|_| !activity.busy());
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_4()
            .child(muted("Escolha um projeto na lista ao lado.", cx))
            .children(label.map(|label| progress_row(label, cx.listener(|this, _, _, cx| this.cancel(cx)))))
            .children(error.map(|error| div().max_w(px(480.)).child(Alert::error("error", error))))
            .children(imported.map(|dir| {
                let sofia = self.settings.read(cx).sofia_url();
                let on_deck = {
                    let dir = dir.clone();
                    cx.listener(move |this, _, _, cx| this.open_in_deck(&dir, cx))
                };
                div().w(px(480.)).child(finished(dir, sofia, on_deck, cx))
            }))
    }
}

fn import_args(file: &Path, base: &Path) -> Vec<String> {
    ["import".into(), file.display().to_string(), "--base".into(), base.display().to_string()].into()
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Transparente e por cima do conteúdo: a barra lateral vai até o topo da janela.
        let title_bar = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .child(TitleBar::new().bg(transparent_black()).border_color(transparent_black()));
        let body = if self.sidebar.read(cx).has_projects() {
            h_flex()
                .size_full()
                .items_start()
                .child(self.sidebar.clone())
                .child(div().flex_1().min_w_0().h_full().pt(TITLE_BAR_HEIGHT).child(self.content(cx)))
                .into_any_element()
        } else {
            let on_sign_in = cx.listener(|this, _, _, cx| this.sign_in(cx));
            let on_cancel = cx.listener(|this, _, _, cx| this.cancel(cx));
            welcome(self.activity.read(cx), on_sign_in, on_cancel, cx).into_any_element()
        };
        window_border().child(
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .child(body)
                .child(title_bar),
        )
    }
}
