//! Janela principal: entrar → escolher o projeto → gerar os entregáveis.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, TITLE_BAR_HEIGHT, Theme, TitleBar,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex, window_border,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AsyncApp, Bounds, Context, Div, Entity, FontWeight, Image, ImageFormat, KeyBinding, Menu,
    MenuItem, PathPromptOptions, SharedString, Subscription, Task, TestSupportExt as _, WeakEntity, Window,
    WindowBounds, WindowDecorations, WindowOptions, actions, div, img, px, size, transparent_black,
};

use crate::engine::{Engine, Event, Map, Outcome, Project, Session, Step, StepStatus};
use crate::settings::Settings;

actions!(foz, [Quit]);

/// O mesmo identificador dos instaladores: liga a janela ao ícone do app no Linux.
const APP_ID: &str = "foz";

/// O projeto completo, gravado pelo motor (`STATE_FILE` em src/deliverables.ts).
const STATE_FILE: &str = "projeto.deck.json";

static ICON: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../assets/icon.svg").to_vec())));

pub fn run() {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(|cx| {
        gpui_kit::init(cx);
        brand_themes(cx);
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
            window_min_size: Some(size(px(760.), px(480.))),
            // No Linux, quem desenha a moldura é o app. Nos outros sistemas, esta opção não muda nada.
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some(APP_ID.into()),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            follow_system_theme(window, cx);
            window.set_window_title("Foz");
            window.observe_window_appearance(follow_system_theme).detach();
            cx.new(|cx| {
                let mut workspace = Workspace::new(Engine::from_env(), window, cx);
                // Como no CLI: o token do ambiente dispensa o login.
                workspace.token = std::env::var("STRATEEGIA_TOKEN").ok().filter(|token| !token.is_empty());
                workspace.restore(cx);
                workspace
            })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

struct Selection {
    project: Project,
    /// `None` enquanto carrega.
    maps: Option<Vec<Map>>,
    chosen: HashSet<String>,
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum LineKind {
    Info,
    Warning,
}

pub struct Workspace {
    engine: Engine,
    token: Option<String>,
    projects: Option<Vec<Project>>,
    selection: Option<Selection>,
    settings: Settings,
    search: Entity<InputState>,
    _search_changed: Subscription,
    steps: Vec<Step>,
    log: Vec<(LineKind, SharedString)>,
    output: Option<PathBuf>,
    error: Option<SharedString>,
    /// O que está em andamento. Largar a tarefa encerra o processo dela.
    running: Option<(SharedString, Task<()>)>,
    generating: bool,
}

impl Workspace {
    fn new(engine: Engine, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar projeto"));
        let _search_changed = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            engine,
            token: None,
            projects: None,
            selection: None,
            settings: Settings::load(),
            search,
            _search_changed,
            steps: Vec::new(),
            log: Vec::new(),
            output: None,
            error: None,
            running: None,
            generating: false,
        }
    }

    /// Volta à tela inicial.
    fn signed_out(&mut self) {
        self.stop();
        self.token = None;
        self.projects = None;
        self.selection = None;
        self.clear_results();
    }

    fn clear_results(&mut self) {
        self.steps.clear();
        self.log.clear();
        self.output = None;
        self.error = None;
    }

    fn busy(&self) -> bool {
        self.running.is_some()
    }

    fn stop(&mut self) {
        self.running = None;
        self.generating = false;
    }

    /// Entra com a sessão salva, sem abrir a janela de login.
    fn restore(&mut self, cx: &mut Context<Self>) {
        self.start("Procurando a sua sessão…", vec!["list".into()], false, cx);
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        self.start("Aguardando o login na outra janela…", vec!["list".into()], true, cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.start("Lendo os seus projetos…", vec!["list".into()], true, cx);
    }

    /// Abre o arquivo de configuração no editor de texto do sistema.
    fn configure(&mut self, cx: &mut Context<Self>) {
        match self.engine.config() {
            Ok(file) => cx.open_with_system(file),
            Err(error) => self.error = Some(format!("Não foi possível abrir a configuração: {error}").into()),
        }
        cx.notify();
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        self.error = None;
        let task = cx.spawn(async move |this, cx| {
            let result = engine.logout().await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => this.signed_out(),
                    Err(error) => {
                        this.stop();
                        this.error = Some(error.to_string().into());
                    }
                }
                cx.notify();
            });
        });
        self.running = Some(("Saindo…".into(), task));
        cx.notify();
    }

    fn open_project(&mut self, project: Project, cx: &mut Context<Self>) {
        let args = vec!["maps".into(), project.id.clone()];
        self.selection = Some(Selection { project, maps: None, chosen: HashSet::new(), fresh: false });
        self.clear_results();
        self.start("Lendo os mapas…", args, true, cx);
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.stop();
        // Sem mapas não há o que mostrar na tela do projeto.
        self.selection = self.selection.take().filter(|selection| selection.maps.is_some());
        cx.notify();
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
                        this.set_output(dir);
                        if let Some(briefing_only) = then_convert.filter(|_| !this.busy()) {
                            this.convert(briefing_only, cx);
                        }
                    }
                    Ok(Err(error)) => this.error = Some(format!("Não foi possível escolher a pasta: {error}").into()),
                    // Fechou sem escolher.
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Grava os entregáveis de um projeto exportado por outro app da família. Não usa a IA.
    fn import(&mut self, cx: &mut Context<Self>) {
        let Some(base) = self.settings.output.clone() else {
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
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(paths))) if !this.busy() => {
                        let Some(file) = paths.into_iter().next() else { return };
                        this.selection = None;
                        this.clear_results();
                        this.start("Importando o projeto…", import_args(&file, &base), true, cx);
                    }
                    Ok(Err(error)) => this.error = Some(format!("Não foi possível escolher o arquivo: {error}").into()),
                    // Fechou sem escolher.
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_output(&mut self, dir: PathBuf) {
        self.settings.output = Some(dir);
        self.output = None;
        self.error = self.settings.save().err().map(|error| format!("A pasta não será lembrada: {error}").into());
    }

    fn convert(&mut self, briefing_only: bool, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else { return };
        let Some(base) = &self.settings.output else { return self.choose_output(Some(briefing_only), cx) };
        let Some(args) = convert_args(selection, base, briefing_only) else { return };
        self.clear_results();
        self.start(if briefing_only { "Montando o briefing…" } else { "Gerando os entregáveis…" }, args, true, cx);
        self.generating = true;
    }

    /// Roda um comando do motor, entrando antes se for preciso e uma vez mais se a sessão venceu.
    fn start(&mut self, label: &'static str, args: Vec<String>, interactive: bool, cx: &mut Context<Self>) {
        self.stop();
        self.error = None;
        let engine = self.engine.clone();
        let mut token = self.token.clone();
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = async {
                let mut retried = false;
                loop {
                    let current = match token.take() {
                        Some(token) => token,
                        None => match engine.login(interactive).await? {
                            Session::Token(token) => token,
                            Session::None => return Ok(None),
                        },
                    };
                    let outcome = engine
                        .run(&args, &current, |event| {
                            let _ = this.update(cx, |this, cx| this.apply(event, cx));
                        })
                        .await?;
                    match outcome {
                        Outcome::Finished => return Ok(Some(current)),
                        Outcome::Expired if !retried => retried = true,
                        Outcome::Expired => anyhow::bail!("O Strateegia recusou o acesso, mesmo após um novo login."),
                    }
                }
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.stop();
                match result {
                    Ok(Some(token)) => {
                        this.token = Some(token);
                        // Da próxima vez, continua em vez de descartar o que acabou de ser gerado.
                        if let Some(selection) = this.selection.as_mut().filter(|_| this.output.is_some()) {
                            selection.fresh = false;
                        }
                    }
                    // Login cancelado: volta para a tela inicial.
                    Ok(None) => this.signed_out(),
                    Err(error) => this.error = Some(error.to_string().into()),
                }
                cx.notify();
            });
        });
        self.running = Some((label.into(), task));
        cx.notify();
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Projects { projects } => self.projects = Some(projects),
            Event::Maps { maps } => {
                if let Some(selection) = &mut self.selection {
                    selection.chosen = maps.iter().map(|map| map.id.clone()).collect();
                    selection.maps = Some(maps);
                }
            }
            Event::Steps { steps } => self.steps = steps,
            Event::Log { message } => self.push_line(LineKind::Info, message),
            Event::Warning { message } => self.push_line(LineKind::Warning, message),
            Event::Done { dir } => self.output = Some(dir),
            Event::Error { .. } => {}
        }
        cx.notify();
    }

    fn push_line(&mut self, kind: LineKind, message: String) {
        self.log.push((kind, message.into()));
    }

    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(img(ICON.clone()).size(px(88.)))
            .child(title("Foz").text_3xl())
            .child(muted("As discussões do Strateegia viram requisitos, arquitetura e épicos.", cx))
            .child(match &self.running {
                Some((label, _)) => self.progress_row(label.clone(), cx).pt_4().into_any_element(),
                None => div()
                    .pt_4()
                    .child(
                        Button::new("sign-in")
                            .primary()
                            .large()
                            .label("Entrar no Strateegia")
                            .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
                    )
                    .into_any_element(),
            })
            .children(self.error.clone().map(|error| div().pt_4().max_w(px(520.)).child(Alert::error("error", error))))
    }

    fn progress_row(&self, label: SharedString, cx: &mut Context<Self>) -> Div {
        h_flex().gap_3().child(Spinner::new().small()).child(div().text_sm().child(label)).child(
            Button::new("cancel")
                .outline()
                .small()
                .label("Cancelar")
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
        )
    }

    fn sidebar(&self, projects: &[Project], cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let open = self.selection.as_ref().map(|selection| selection.project.id.clone());
        let mut rows = Vec::new();
        let mut lab = None;
        for (ix, project) in projects.iter().enumerate() {
            if !matches(project, &query) {
                continue;
            }
            if lab != Some(&project.lab) {
                lab = Some(&project.lab);
                rows.push(
                    div()
                        .flex_none()
                        .px_2()
                        .pt_3()
                        .pb_1()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(&project.lab))
                        .into_any_element(),
                );
            }
            rows.push(self.project_row(ix, project, open.as_ref() == Some(&project.id), cx).into_any_element());
        }
        let empty = rows.is_empty();

        v_flex()
            .w(px(280.))
            .flex_none()
            .h_full()
            .pt(TITLE_BAR_HEIGHT)
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                v_flex()
                    .p_3()
                    .gap_3()
                    .child(
                        h_flex().justify_between().child(title("Projetos")).child(
                            Button::new("reload")
                                .ghost()
                                .small()
                                .icon(IconName::RefreshCw)
                                .tooltip("Atualizar a lista")
                                .accessibility_label("Atualizar a lista")
                                .disabled(self.busy())
                                .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                        ),
                    )
                    .child(
                        Input::new(&self.search).small().cleanable(true).prefix(Icon::new(IconName::Search).small()),
                    ),
            )
            .child(div().flex_1().min_h_0().child(
                v_flex().size_full().px_2().pb_2().overflow_y_scrollbar().children(rows).when(empty, |this| {
                    this.child(div().p_2().child(muted(
                        if query.is_empty() { "Você ainda não tem projetos." } else { "Nenhum projeto encontrado." },
                        cx,
                    )))
                }),
            ))
            .child(
                v_flex()
                    .items_start()
                    .p_2()
                    .border_t_1()
                    .border_color(cx.theme().sidebar_border)
                    .child(
                        Button::new("import")
                            .ghost()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label("Importar arquivo")
                            .tooltip("Abre um projeto exportado do D.E.C.K, da SofIA ou do Castor")
                            .disabled(self.busy())
                            .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
                    )
                    .child(
                        Button::new("configure")
                            .ghost()
                            .small()
                            .icon(IconName::Settings)
                            .label("Configurar a IA")
                            .tooltip("Escolha o modelo e informe a chave no arquivo que vai abrir")
                            .on_click(cx.listener(|this, _, _, cx| this.configure(cx))),
                    )
                    .child(
                        Button::new("sign-out")
                            .ghost()
                            .small()
                            .icon(IconName::LogOut)
                            .label("Sair da conta")
                            .disabled(self.busy())
                            .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
                    ),
            )
    }

    fn project_row(&self, ix: usize, project: &Project, selected: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = project.clone();
        div()
            .id(("project", ix))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(project.title.clone())
            .tab_index(0)
            .flex_none()
            .w_full()
            .px_2()
            .py_1p5()
            .rounded_md()
            .text_sm()
            .truncate()
            .map(|this| match (selected, self.generating) {
                (true, _) => this.bg(cx.theme().sidebar_accent).font_weight(FontWeight::MEDIUM),
                // Trocar de projeto agora interromperia a geração.
                (false, true) => this.opacity(0.5),
                (false, false) => this
                    .cursor_pointer()
                    .hover(|style| style.bg(cx.theme().sidebar_accent.opacity(0.6)))
                    .focus_visible(|style| style.bg(cx.theme().sidebar_accent)),
            })
            .child(SharedString::from(&project.title))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !selected && !this.generating {
                    this.open_project(open.clone(), cx)
                }
            }))
    }

    fn detail(&self, selection: &Selection, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = !self.busy() && convert_args(selection, Path::new(""), false).is_some();
        let label = self.running.as_ref().map(|(label, _)| label.clone());
        v_flex()
            .w_full()
            .max_w(px(720.))
            .px_8()
            .pt_4()
            .pb_8()
            .gap_6()
            .child(
                v_flex()
                    .gap_1()
                    .child(title(&selection.project.title).text_2xl())
                    .child(muted(&selection.project.lab, cx)),
            )
            .when(selection.maps.is_some(), |this| {
                this.child(self.maps(selection, cx)).child(self.destination(selection, cx))
            })
            .child(match label {
                Some(label) => self.progress_row(label, cx).into_any_element(),
                None => h_flex()
                    .gap_2()
                    .child(
                        Button::new("convert")
                            .primary()
                            .label("Gerar entregáveis")
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.convert(false, cx))),
                    )
                    .child(
                        Button::new("briefing")
                            .outline()
                            .label("Só o briefing")
                            .tooltip("Reúne o texto que seria enviado à IA, sem enviar nada e sem gastar créditos")
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.convert(true, cx))),
                    )
                    .into_any_element(),
            })
            .children(self.error.clone().map(|error| Alert::error("error", error)))
            .children(self.output.clone().filter(|_| !self.busy()).map(|dir| self.finished(dir, cx)))
            .when(!self.steps.is_empty(), |this| this.child(self.steps(cx)))
            .when(!self.log.is_empty(), |this| {
                this.child(v_flex().gap_1().text_sm().children(self.log.iter().map(|(kind, line)| {
                    div()
                        .text_color(match kind {
                            LineKind::Info => cx.theme().muted_foreground,
                            LineKind::Warning => cx.theme().warning,
                        })
                        .child(line.clone())
                })))
            })
            .when(self.steps.is_empty() && self.log.is_empty() && selection.maps.is_some(), |this| {
                this.child(muted(
                    "Gerar envia o texto das discussões ao provedor de IA configurado e consome créditos. \
                     Use “Só o briefing” antes para conferir esse texto.",
                    cx,
                ))
            })
    }

    fn maps(&self, selection: &Selection, cx: &mut Context<Self>) -> impl IntoElement {
        let maps = selection.maps.iter().flatten().enumerate().map(|(ix, map)| {
            let id = map.id.clone();
            Checkbox::new(("map", ix))
                .label(SharedString::from(&map.title))
                .checked(selection.chosen.contains(&map.id))
                .disabled(self.busy())
                .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                    if let Some(selection) = &mut this.selection {
                        if *checked {
                            selection.chosen.insert(id.clone());
                        } else {
                            selection.chosen.remove(&id);
                        }
                        cx.notify();
                    }
                }))
        });
        section("Mapas incluídos").child(v_flex().gap_2().children(maps))
    }

    fn destination(&self, selection: &Selection, cx: &mut Context<Self>) -> impl IntoElement {
        let (path, chosen) = match &self.settings.output {
            Some(dir) => (display_path(dir), true),
            None => ("Nenhuma pasta escolhida".into(), false),
        };
        section("Salvar em")
            .child(
                h_flex()
                    .gap_2()
                    .pl_3()
                    .pr_1()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Icon::new(IconName::Folder).small().text_color(cx.theme().muted_foreground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .when(!chosen, |this| this.text_color(cx.theme().muted_foreground))
                            .child(path),
                    )
                    .child(
                        Button::new("choose-output")
                            .ghost()
                            .small()
                            .label(if chosen { "Alterar…" } else { "Escolher…" })
                            .disabled(self.busy())
                            .on_click(cx.listener(|this, _, _, cx| this.choose_output(None, cx))),
                    ),
            )
            .child(muted("Cada projeto ganha uma pasta própria aqui dentro.", cx))
            .child(
                div().pt_1().child(
                    Checkbox::new("fresh")
                        .label("Recomeçar do zero, descartando o que já foi gerado deste projeto nessa pasta")
                        .checked(selection.fresh)
                        .disabled(self.busy())
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            if let Some(selection) = &mut this.selection {
                                selection.fresh = *checked;
                                cx.notify();
                            }
                        })),
                ),
            )
    }

    fn finished(&self, dir: PathBuf, cx: &mut Context<Self>) -> impl IntoElement {
        // Só o briefing não gera o arquivo do projeto.
        let state = Some(dir.join(STATE_FILE)).filter(|file| file.is_file());
        let sofia = self.engine.sofia_url().map(|url| (url, dir.clone()));
        v_flex()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().success)
            .child(
                h_flex()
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
                    )
                    .child(
                        Button::new("open-output")
                            .outline()
                            .small()
                            .label("Abrir pasta")
                            .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                    ),
            )
            .children(state.map(|file| {
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("open-deck")
                            .outline()
                            .small()
                            .label("Abrir no D.E.C.K")
                            .tooltip("Precisa do D.E.C.K instalado, em uma versão que aceite abrir este arquivo")
                            .on_click(cx.listener(move |this, _, _, cx| this.open_in_deck(&file, cx))),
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
                    }))
            }))
    }

    fn open_in_deck(&mut self, file: &Path, cx: &mut Context<Self>) {
        self.error = None;
        let url = deck_url(file);
        // Pelo `open`, e não pelo `cx.open_url`, que não avisa quando nenhum app aceita o endereço.
        let opened = cx
            .background_executor()
            .spawn(async move { open::that_detached_with_timeout(url, Duration::from_secs(5)) });
        cx.spawn(async move |this, cx| {
            if opened.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(
                        "Não foi possível abrir o D.E.C.K. Confira se ele está instalado e atualizado, ou use \
                         “Importar projeto” nele com o arquivo projeto.deck.json da pasta."
                            .into(),
                    );
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn steps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let done = self.steps.iter().filter(|step| step.status == StepStatus::Done).count();
        let rows = self.steps.iter().map(|step| {
            let icon = |name: IconName, color| Icon::new(name).small().text_color(color).into_any_element();
            // Parada no meio (cancelada ou com erro), a etapa não está mais em andamento.
            let running = step.status == StepStatus::Running && self.busy();
            h_flex()
                .gap_3()
                .text_sm()
                .child(match step.status {
                    StepStatus::Done => icon(IconName::CircleCheck, cx.theme().success),
                    StepStatus::Failed => icon(IconName::CircleX, cx.theme().danger),
                    _ if running => Spinner::new().small().into_any_element(),
                    _ => icon(IconName::Circle, cx.theme().muted_foreground),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(!running && step.status != StepStatus::Done, |this| {
                            this.text_color(cx.theme().muted_foreground)
                        })
                        .child(SharedString::from(&step.name)),
                )
        });
        section(format!("Etapas ({done} de {})", self.steps.len())).child(v_flex().gap_2().children(rows))
    }
}

fn title(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_sm().text_color(cx.theme().muted_foreground).child(text.into())
}

fn section(name: impl Into<SharedString>) -> Div {
    v_flex().gap_2().child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name.into()))
}

/// `~/…` no lugar da pasta pessoal.
fn display_path(path: &Path) -> SharedString {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(rest) => Path::new("~").join(rest).display().to_string().into(),
        None => path.display().to_string().into(),
    }
}

fn matches(project: &Project, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| project.title.to_lowercase().contains(word) || project.lab.to_lowercase().contains(word))
}

/// Segue o tema claro ou escuro do sistema.
fn follow_system_theme(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
}

/// A cor do Foz nos botões e caixas de seleção, nos dois temas.
fn brand_themes(cx: &mut App) {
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

/// `None` se não há mapa escolhido.
fn convert_args(selection: &Selection, base: &Path, briefing_only: bool) -> Option<Vec<String>> {
    let maps = selection.maps.as_ref()?;
    let chosen: Vec<_> = maps.iter().filter(|map| selection.chosen.contains(&map.id)).collect();
    if chosen.is_empty() {
        return None;
    }
    let mut args = vec!["convert".to_string(), selection.project.id.clone()];
    args.extend(["--base".to_string(), base.display().to_string()]);
    if chosen.len() < maps.len() {
        args.extend(chosen.into_iter().flat_map(|map| ["--map".to_string(), map.id.clone()]));
    }
    if briefing_only {
        args.push("--briefing-only".into());
    } else if selection.fresh {
        args.push("--fresh".into());
    }
    Some(args)
}

fn import_args(file: &Path, base: &Path) -> Vec<String> {
    ["import".into(), file.display().to_string(), "--base".into(), base.display().to_string()].into()
}

/// O D.E.C.K instalado abre este endereço e importa o arquivo.
fn deck_url(file: &Path) -> String {
    format!("deck://import?file={}", percent_encode(&file.to_string_lossy()))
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

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Transparente e por cima do conteúdo: a barra lateral vai até o topo da janela.
        let title_bar = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .child(TitleBar::new().bg(transparent_black()).border_color(transparent_black()));
        let (background, foreground) = (cx.theme().background, cx.theme().foreground);
        let frame = |content: AnyElement| {
            window_border().child(
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .bg(background)
                    .text_color(foreground)
                    .child(content)
                    .child(title_bar),
            )
        };
        let Some(projects) = &self.projects else {
            let welcome = self.welcome(cx).into_any_element();
            return frame(welcome);
        };
        let content = match &self.selection {
            Some(selection) => {
                v_flex().size_full().overflow_y_scrollbar().child(self.detail(selection, cx)).into_any_element()
            }
            None => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_4()
                .child(muted("Escolha um projeto na lista ao lado.", cx))
                .children(self.running.as_ref().map(|(label, _)| self.progress_row(label.clone(), cx)))
                .children(self.error.clone().map(|error| div().max_w(px(480.)).child(Alert::error("error", error))))
                .children(
                    self.output
                        .clone()
                        .filter(|_| !self.busy())
                        .map(|dir| div().w(px(480.)).child(self.finished(dir, cx))),
                )
                .into_any_element(),
        };
        let body = h_flex()
            .size_full()
            .items_start()
            .child(self.sidebar(projects, cx))
            .child(div().flex_1().min_w_0().h_full().pt(TITLE_BAR_HEIGHT).child(content))
            .into_any_element();
        frame(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection(chosen: &[&str]) -> Selection {
        let map = |id: &str| Map { id: id.into(), title: id.into() };
        Selection {
            project: Project { id: "p".into(), title: "P".into(), lab: "L".into() },
            maps: Some(vec![map("a"), map("b")]),
            chosen: chosen.iter().map(|id| id.to_string()).collect(),
            fresh: true,
        }
    }

    #[test]
    fn builds_the_cli_arguments() {
        let args = |chosen: &[&str], briefing| {
            convert_args(&selection(chosen), Path::new("/x y"), briefing).map(|args| args.join(" "))
        };
        assert_eq!(args(&["a", "b"], false).unwrap(), "convert p --base /x y --fresh");
        assert_eq!(args(&["b"], true).unwrap(), "convert p --base /x y --map b --briefing-only");
        assert_eq!(args(&[], false), None);
    }

    #[test]
    fn builds_the_import_arguments() {
        assert_eq!(import_args(Path::new("/a b.json"), Path::new("/x")), ["import", "/a b.json", "--base", "/x"]);
    }

    #[test]
    fn encodes_the_path_for_the_deck() {
        assert_eq!(
            deck_url(Path::new("/a b/ação&#%+.json")),
            "deck://import?file=%2Fa%20b%2Fa%C3%A7%C3%A3o%26%23%25%2B.json"
        );
        assert_eq!(deck_url(Path::new(r"C:\x\p.json")), "deck://import?file=C%3A%5Cx%5Cp.json");
    }

    #[test]
    fn searches_title_and_lab() {
        let project = Project { id: "1".into(), title: "Monitor de Notícias".into(), lab: "AEIOU".into() };
        assert!(matches(&project, ""));
        assert!(matches(&project, "notícias aeiou"));
        assert!(!matches(&project, "outro"));
    }
}
