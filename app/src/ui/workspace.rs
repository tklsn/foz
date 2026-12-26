//! Orquestração: sessão, comandos do motor e qual tela aparece.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::Sheet;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, TITLE_BAR_HEIGHT, TitleBar,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex, window_border, window_paddings,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AsyncApp, Context, Entity, FocusHandle, PathPromptOptions, TestSupportExt as _, WeakEntity,
    Window, div, px, transparent_black,
};

use smol::channel::Receiver;

use super::activity::Activity;
use super::finished::{deck_url, finished};
use super::layout::sidebar_beside;
use super::project::{ProjectEvent, ProjectView};
use super::providers::{Close, ProvidersPage};
use super::reader::{self, Reader};
use super::sidebar::{Sidebar, SidebarEvent};
use super::welcome::welcome;
use super::widgets::{centered_scroll, muted, progress_row};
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
    /// Aberto, fica no lugar do projeto ou do aviso da importação.
    reader: Option<Entity<Reader>>,
    /// A pasta do último arquivo importado, enquanto nenhum projeto é aberto.
    imported: Option<PathBuf>,
    /// Na janela estreita, a barra lateral está aberta por cima do conteúdo.
    menu_open: bool,
    menu_focus: FocusHandle,
    /// Quem tinha o foco antes de a barra abrir.
    before_menu: Option<FocusHandle>,
}

impl Workspace {
    pub fn new(engine: Engine, token: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activity = cx.new(|_| Activity::default());
        let sidebar = cx.new(|cx| Sidebar::new(activity.clone(), window, cx));
        cx.subscribe_in(&sidebar, window, |this, _, event: &SidebarEvent, window, cx| {
            // Atualizar a lista é a única ação que continua na própria barra.
            if !matches!(event, SidebarEvent::Reload) {
                this.close_menu(window, cx);
            }
            match event {
                SidebarEvent::Open(project) => this.open_project(project.clone(), window, cx),
                SidebarEvent::Current => {}
                SidebarEvent::Reload => this.reload(cx),
                SidebarEvent::Import => this.import(cx),
                SidebarEvent::OpenProviders => this.open_providers(window, cx),
                SidebarEvent::SignOut => this.sign_out(cx),
            }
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
            reader: None,
            imported: None,
            menu_open: false,
            menu_focus: cx.focus_handle(),
            before_menu: None,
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
        self.menu_open = false;
        self.set_project(None, cx);
    }

    fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open {
            return self.close_menu(window, cx);
        }
        self.before_menu = window.focused(cx);
        // Com o foco nela, o Esc fecha e o Tab não alcança o que está por baixo.
        self.menu_focus.focus(window, cx);
        self.menu_open = true;
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.menu_open) {
            return;
        }
        // O que tinha o foco some junto com a barra.
        if self.menu_focus.contains_focused(window, cx) {
            match self.before_menu.take() {
                Some(focus) => window.focus(&focus, cx),
                None => window.blur(cx),
            }
        }
        cx.notify();
    }

    fn set_project(&mut self, project: Option<Entity<ProjectView>>, cx: &mut Context<Self>) {
        self.project = project;
        self.reader = None;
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
        self.reader = None;
        if self.project.as_ref().is_some_and(|open| open.read(cx).id() == project.id) {
            return self.mark_open(cx);
        }
        let mut args = vec!["maps".into(), project.id.clone()];
        // Com a pasta, o motor informa também as etapas do que já foi gerado nela.
        if let Some(base) = &self.settings.read(cx).output {
            args.extend(["--base".into(), base.display().to_string()]);
        }
        let view = cx.new(|_| ProjectView::new(project, self.activity.clone(), self.settings.clone()));
        cx.subscribe_in(&view, window, |this, _, event: &ProjectEvent, window, cx| match event {
            ProjectEvent::Convert { briefing_only: false } | ProjectEvent::Redo(_)
                if this.settings.read(cx).active().is_none() =>
            {
                this.open_providers(window, cx)
            }
            ProjectEvent::Convert { briefing_only } => this.convert(*briefing_only, cx),
            ProjectEvent::Redo(step) => this.redo(step, cx),
            ProjectEvent::Cancel => this.cancel(cx),
            ProjectEvent::ChooseOutput => this.choose_output(None, cx),
            ProjectEvent::ChooseAi => this.open_providers(window, cx),
            ProjectEvent::OpenInDeck(dir) => this.open_in_deck(dir, cx),
            ProjectEvent::Read { dir, file } => this.read(dir, file, cx),
        })
        .detach();
        self.set_project(Some(view), cx);
        self.start("Lendo os mapas…", args, true, cx);
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        // Antes da primeira etapa não há o que salvar.
        let started = self.project.as_ref().is_some_and(|project| project.read(cx).started());
        if started && self.activity.update(cx, |activity, cx| activity.ask_to_cancel(cx)) {
            return;
        }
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
        self.generate(ai, label, args, cx);
    }

    fn redo(&mut self, step: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else { return };
        let Some(args) = project.update(cx, |project, cx| project.start_redo(step, cx)) else { return };
        let ai = self.settings.read(cx).active();
        self.generate(ai, "Refazendo a etapa…", args, cx);
    }

    fn generate(&mut self, ai: Option<Active>, label: &'static str, args: Vec<String>, cx: &mut Context<Self>) {
        // Sem IA é só o briefing, que não tem o que salvar pela metade.
        let (ask, asked) = ai.is_some().then(|| smol::channel::bounded(1)).unzip();
        self.start_with(ai, label, args, true, asked, cx);
        self.activity.update(cx, |activity, cx| activity.mark_generating(ask, cx));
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

    fn read(&mut self, dir: &Path, file: &str, cx: &mut Context<Self>) {
        let reader = cx.new(|_| Reader::new(dir, file));
        cx.subscribe(&reader, |this, _, _: &reader::Close, cx| {
            this.reader = None;
            cx.notify();
        })
        .detach();
        self.reader = Some(reader);
        cx.notify();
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
        self.start_with(None, label, args, interactive, None, cx);
    }

    /// Roda um comando do motor, entrando antes se for preciso e uma vez mais se a sessão venceu.
    fn start_with(
        &mut self,
        ai: Option<Active>,
        label: &'static str,
        args: Vec<String>,
        interactive: bool,
        cancel: Option<Receiver<()>>,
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
                        .run(&args, &access, cancel.as_ref(), |event| {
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
    fn content(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(reader) = self.reader.as_ref().filter(|_| self.providers.is_none()) {
            return reader.clone().into_any_element();
        }
        match (&self.providers, &self.project) {
            (Some(page), _) => v_flex().size_full().overflow_y_scrollbar().child(page.clone()).into_any_element(),
            (None, Some(project)) => {
                v_flex().size_full().overflow_y_scrollbar().child(project.clone()).into_any_element()
            }
            (None, None) => self.no_project(window, cx).into_any_element(),
        }
    }

    fn no_project(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let activity = self.activity.read(cx);
        let (label, error) = (activity.label(), activity.error());
        let imported = self.imported.clone().filter(|_| !activity.busy());
        let hint = if sidebar_beside(window) {
            "Escolha um projeto na lista ao lado."
        } else {
            "Escolha um projeto pelo botão no alto da janela."
        };
        let content = v_flex()
            .gap_4()
            .child(muted(hint, cx).w_full().text_center())
            .children(label.map(|label| progress_row(label, cx.listener(|this, _, _, cx| this.cancel(cx)))))
            .children(error.map(|error| div().w_full().max_w(px(480.)).child(Alert::error("error", error))))
            .children(imported.map(|dir| {
                let sofia = self.settings.read(cx).sofia_url();
                let on_deck = {
                    let dir = dir.clone();
                    cx.listener(move |this, _, _, cx| this.open_in_deck(&dir, cx))
                };
                let on_read = {
                    let (dir, view) = (dir.clone(), cx.entity());
                    move |file: &str, _: &mut Window, cx: &mut App| {
                        view.update(cx, |this, cx| this.read(&dir, file, cx))
                    }
                };
                div().w_full().max_w(px(480.)).child(finished(dir, sofia, on_read, on_deck, cx))
            }));
        centered_scroll(content)
    }

    /// Fica na barra de título, que já desvia dos botões de janela de cada sistema.
    fn menu_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = if self.menu_open { "Esconder os projetos" } else { "Mostrar os projetos" };
        // `occlude` separa o clique do arraste da janela e do fundo escurecido.
        div().occlude().child(
            Button::new("toggle-sidebar")
                .ghost()
                .small()
                .icon(IconName::PanelLeft)
                .tooltip(label)
                .accessibility_label(label)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_menu(window, cx))),
        )
    }

    /// A barra lateral por cima do conteúdo, com o fundo escurecido.
    fn drawer(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // A moldura que o app desenha no Linux fica de fora.
        let frame = window_paddings(window);
        let viewport = window.viewport_size();
        let view = cx.entity();
        Sheet::new(cx)
            .focus_handle(self.menu_focus.clone())
            // Na altura da barra de título, o clique continua sendo dela: arrastar a janela.
            .dismiss_before_y(frame.top + TITLE_BAR_HEIGHT)
            .top(frame.top)
            .left(frame.left)
            .w(viewport.width - frame.left - frame.right)
            .h(viewport.height - frame.top - frame.bottom)
            .overlay(div().id("sidebar-scrim").test_support().size_full().occlude().bg(cx.theme().overlay))
            .surface(
                div()
                    .id("sidebar-drawer")
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .occlude()
                    .shadow_xl()
                    .child(self.sidebar.clone()),
            )
            .on_close(move |_, window, cx| view.update(cx, |this, cx| this.close_menu(window, cx)))
    }
}

fn import_args(file: &Path, base: &Path) -> Vec<String> {
    ["import".into(), file.display().to_string(), "--base".into(), base.display().to_string()].into()
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let signed_in = self.sidebar.read(cx).has_projects();
        let beside = sidebar_beside(window);
        // Ao alargar a janela, a barra volta para o lado e não fica presa aberta.
        if beside && std::mem::take(&mut self.menu_open) && self.menu_focus.is_focused(window) {
            window.blur(cx);
        }
        // Transparente e por cima do conteúdo: a barra lateral vai até o topo da janela.
        let title_bar = TitleBar::new()
            .bg(transparent_black())
            .border_color(transparent_black())
            .when(signed_in && !beside, |bar| bar.child(self.menu_button(cx)));
        let body = if signed_in {
            h_flex()
                .size_full()
                .items_start()
                .when(beside, |this| this.child(self.sidebar.clone()))
                .child(div().flex_1().min_w_0().h_full().pt(TITLE_BAR_HEIGHT).child(self.content(window, cx)))
                .into_any_element()
        } else {
            let on_sign_in = cx.listener(|this, _, _, cx| this.sign_in(cx));
            let on_cancel = cx.listener(|this, _, _, cx| this.cancel(cx));
            let welcome = welcome(self.activity.read(cx), on_sign_in, on_cancel, cx);
            div().size_full().pt(TITLE_BAR_HEIGHT).child(welcome).into_any_element()
        };
        let drawer = self.menu_open.then(|| self.drawer(window, cx));
        window_border().child(
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .child(body)
                .children(drawer)
                .child(div().absolute().top_0().left_0().w_full().child(title_bar)),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Bounds, TestAppContext, WindowBounds, WindowOptions, point, size};

    use super::*;

    fn open(cx: &mut TestAppContext, width: f32) -> (gpui_kit::AnyWindowHandle, Entity<Workspace>) {
        cx.update(gpui_kit::init);
        let task = cx.update(|cx| {
            let bounds = Bounds { origin: Default::default(), size: size(px(width), px(480.)) };
            let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
            gpui_kit::open_window(options, cx, |window, cx| {
                // Com um token, escolher o projeto não abre a janela de login.
                let workspace = cx.new(|cx| Workspace::new(Engine::from_env(), Some("teste".into()), window, cx));
                let project = |id: &str| Project { id: id.into(), title: id.into(), lab: "Lab".into() };
                let projects = vec![project("Horta"), project("Biblioteca")];
                let sidebar = workspace.read(cx).sidebar.clone();
                sidebar.update(cx, |sidebar, cx| sidebar.set_projects(Some(projects), cx));
                workspace
            })
        });
        cx.run_until_parked();
        smol::block_on(task).unwrap()
    }

    /// Faz algo na janela e desenha de novo, já com os eventos entregues. Não roda as
    /// tarefas: o motor, que iria à rede, não chega a ser iniciado.
    fn act(cx: &mut TestAppContext, window: gpui_kit::AnyWindowHandle, action: impl FnOnce(&mut Window, &mut App)) {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            action(window, cx);
        })
        .unwrap();
        cx.update_window(window, |_, window, cx| window.render_frame(cx)).unwrap();
    }

    fn open_id(cx: &mut TestAppContext, workspace: &Entity<Workspace>) -> Option<String> {
        cx.update(|cx| {
            let project = workspace.read(cx).project.clone();
            // Larga a tarefa antes que ela rode.
            workspace.read(cx).activity.clone().update(cx, |activity, cx| activity.stop(cx));
            project.map(|project| project.read(cx).id().to_string())
        })
    }

    #[gpui_kit::test]
    fn keeps_the_sidebar_beside_a_wide_window(cx: &mut TestAppContext) {
        let (window, workspace) = open(cx, 1040.);
        act(cx, window, |window, cx| {
            assert!(window.try_find("toggle-sidebar").is_none());
            assert!(window.try_find("sidebar-drawer").is_none());
            window.click(("project", 1usize), cx);
        });
        assert_eq!(open_id(cx, &workspace).as_deref(), Some("Biblioteca"));
    }

    #[gpui_kit::test]
    fn opens_the_sidebar_over_a_narrow_window(cx: &mut TestAppContext) {
        let (window, workspace) = open(cx, 420.);
        let is_open = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).menu_open);
        let toggle = |cx: &mut TestAppContext| act(cx, window, |window, cx| window.click("toggle-sidebar", cx));
        act(cx, window, |window, _| assert!(window.try_find(("project", 0usize)).is_none()));

        toggle(cx);
        act(cx, window, |window, _| assert!(window.try_find("sidebar-drawer").is_some()));
        toggle(cx);
        assert!(!is_open(cx));

        toggle(cx);
        act(cx, window, |window, cx| window.press("escape", cx));
        assert!(!is_open(cx));

        toggle(cx);
        // Fora da barra, à direita.
        act(cx, window, |window, cx| window.click_at("sidebar-scrim", point(px(380.), px(240.)), cx));
        assert!(!is_open(cx));

        // A busca continua depois de fechar, e o Esc fecha mesmo com o foco nela.
        toggle(cx);
        act(cx, window, |window, cx| {
            let sidebar = workspace.read(cx).sidebar.clone();
            sidebar.update(cx, |sidebar, cx| sidebar.focus_search(window, cx));
        });
        act(cx, window, |window, cx| window.input("biblio", cx));
        act(cx, window, |window, cx| window.press("escape", cx));
        assert!(!is_open(cx));
        toggle(cx);
        act(cx, window, |window, cx| {
            assert!(window.try_find(("project", 0usize)).is_none());
            window.click(("project", 1usize), cx);
        });
        assert!(!is_open(cx));
        assert_eq!(open_id(cx, &workspace).as_deref(), Some("Biblioteca"));

        // Escolher o que já está aberto também fecha.
        toggle(cx);
        act(cx, window, |window, cx| window.click(("project", 1usize), cx));
        assert!(!is_open(cx));

        toggle(cx);
        cx.simulate_window_resize(window, size(px(1040.), px(480.)));
        act(cx, window, |window, _| {
            assert!(window.try_find("toggle-sidebar").is_none());
            assert!(window.try_find(("project", 1usize)).is_some());
        });
        assert!(!is_open(cx));
    }
}
