//! Janela principal: entrar → escolher o projeto → gerar os entregáveis.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Theme,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AsyncApp, Bounds, Context, KeyBinding, Menu, MenuItem, ScrollHandle, SharedString, Task, TestSupportExt as _,
    TitlebarOptions, WeakEntity, Window, WindowBounds, WindowOptions, actions, div, px, size,
};

use crate::engine::{Engine, Event, Map, Outcome, Project, Session};

actions!(strateegia, [Quit]);

pub fn run() {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx| {
        gpui_kit::init(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let quit = if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" };
        cx.bind_keys([KeyBinding::new(quit, Quit, None)]);
        cx.set_menus([Menu::new("Strateegia").items([MenuItem::action("Encerrar", Quit)])]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(820.), px(680.)), cx))),
            window_min_size: Some(size(px(560.), px(420.))),
            titlebar: Some(TitlebarOptions { title: Some("Strateegia → Entregáveis".into()), ..Default::default() }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            Theme::sync_system_appearance(Some(window), cx);
            cx.new(|cx| {
                let mut workspace = Workspace::new(Engine::from_env());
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
    log: Vec<(LineKind, SharedString)>,
    log_scroll: ScrollHandle,
    output: Option<PathBuf>,
    error: Option<SharedString>,
    /// O que está em andamento. Largar a tarefa encerra o processo dela.
    running: Option<(SharedString, Task<()>)>,
    generating: bool,
}

impl Workspace {
    fn new(engine: Engine) -> Self {
        Self {
            engine,
            token: None,
            projects: None,
            selection: None,
            log: Vec::new(),
            log_scroll: ScrollHandle::new(),
            output: None,
            error: None,
            running: None,
            generating: false,
        }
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

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        self.error = None;
        let task = cx.spawn(async move |this, cx| {
            let result = engine.logout().await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => *this = Self::new(this.engine.clone()),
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
        self.log.clear();
        self.output = None;
        self.start("Lendo os mapas…", args, true, cx);
    }

    fn close_project(&mut self, cx: &mut Context<Self>) {
        self.stop();
        self.selection = None;
        self.error = None;
        cx.notify();
    }

    fn convert(&mut self, briefing_only: bool, cx: &mut Context<Self>) {
        let Some(args) = self.selection.as_ref().and_then(|s| convert_args(s, briefing_only)) else { return };
        self.log.clear();
        self.output = None;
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
                    Ok(Some(token)) => this.token = Some(token),
                    // Login cancelado: volta para a tela inicial.
                    Ok(None) => *this = Self::new(this.engine.clone()),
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
            Event::Log { message } => self.push_line(LineKind::Info, message),
            Event::Warning { message } => self.push_line(LineKind::Warning, message),
            Event::Done { dir } => self.output = Some(dir),
            Event::Error { .. } => {}
        }
        cx.notify();
    }

    fn push_line(&mut self, kind: LineKind, message: String) {
        self.log.push((kind, message.into()));
        self.log_scroll.scroll_to_bottom();
    }

    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_4()
            .child(div().text_2xl().font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Strateegia → Entregáveis"))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Transforme as discussões de um projeto em requisitos, arquitetura e épicos."),
            )
            .when(!self.busy(), |this| {
                this.child(
                    Button::new("sign-in")
                        .primary()
                        .label("Entrar no Strateegia")
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
                )
            })
    }

    fn project_list(&self, projects: &[Project], cx: &mut Context<Self>) -> impl IntoElement {
        let rows = projects.iter().enumerate().map(|(ix, project)| {
            let open = project.clone();
            h_flex()
                .id(("project", ix))
                .test_support()
                .role(gpui_kit::Role::Button)
                .aria_label(project.title.clone())
                .tab_index(0)
                .w_full()
                .justify_between()
                .gap_4()
                .px_3()
                .py_2p5()
                .rounded_md()
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().list_hover))
                .focus_visible(|style| style.bg(cx.theme().list_active))
                .child(div().flex_1().min_w_0().truncate().child(SharedString::from(&project.title)))
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(&project.lab)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.busy() {
                        this.open_project(open.clone(), cx)
                    }
                }))
        });
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .child(div().text_xl().font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Seus projetos"))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("reload")
                                    .ghost()
                                    .small()
                                    .label("Atualizar")
                                    .disabled(self.busy())
                                    .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                            )
                            .child(
                                Button::new("sign-out")
                                    .ghost()
                                    .small()
                                    .label("Sair")
                                    .disabled(self.busy())
                                    .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
                            ),
                    ),
            )
            .when(projects.is_empty(), |this| {
                this.child(div().text_color(cx.theme().muted_foreground).child("Você ainda não tem projetos."))
            })
            .child(div().flex_1().min_h_0().child(v_flex().size_full().overflow_y_scrollbar().children(rows)))
    }

    fn project(&self, selection: &Selection, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy();
        let ready = !busy && convert_args(selection, false).is_some();
        let maps = selection.maps.iter().flatten().enumerate().map(|(ix, map)| {
            let id = map.id.clone();
            Checkbox::new(("map", ix))
                .label(SharedString::from(&map.title))
                .checked(selection.chosen.contains(&map.id))
                .disabled(busy)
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
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_4()
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Button::new("back")
                            .ghost()
                            .small()
                            .label("← Projetos")
                            // Durante a geração, sair daqui a interromperia sem querer.
                            .disabled(self.generating)
                            .on_click(cx.listener(|this, _, _, cx| this.close_project(cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xl()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(SharedString::from(&selection.project.title)),
                    ),
            )
            .when(selection.maps.is_some(), |this| {
                this.child(
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().text_color(cx.theme().muted_foreground).child("Mapas incluídos"))
                        .child(v_flex().id("maps").gap_2().max_h(px(180.)).overflow_y_scroll().children(maps)),
                )
                .child(
                    Checkbox::new("fresh")
                        .label("Recomeçar do zero (descarta o que já foi gerado para este projeto)")
                        .checked(selection.fresh)
                        .disabled(busy)
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            if let Some(selection) = &mut this.selection {
                                selection.fresh = *checked;
                                cx.notify();
                            }
                        })),
                )
                .child(
                    h_flex()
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
                                .disabled(!ready)
                                .on_click(cx.listener(|this, _, _, cx| this.convert(true, cx))),
                        ),
                )
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child(
                    "Gerar envia o texto das discussões ao provedor de IA configurado e consome créditos. \
                     O briefing não usa IA: serve para conferir o que seria enviado.",
                ))
            })
            .when(!self.log.is_empty(), |this| {
                this.child(
                    v_flex()
                        .id("log")
                        .flex_1()
                        .min_h(px(80.))
                        .p_3()
                        .gap_1()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .text_sm()
                        .overflow_y_scroll()
                        .track_scroll(&self.log_scroll)
                        .children(self.log.iter().map(|(kind, line)| {
                            div()
                                .flex_none()
                                .when(*kind == LineKind::Warning, |this| this.text_color(cx.theme().warning))
                                .child(line.clone())
                        })),
                )
            })
            .when_some(self.output.clone().filter(|_| !busy), |this, dir| {
                this.child(
                    h_flex()
                        .gap_3()
                        .child(
                            div().flex_1().min_w_0().truncate().text_sm().child(format!("Pronto: {}", dir.display())),
                        )
                        .child(
                            Button::new("open-output")
                                .outline()
                                .label("Abrir pasta")
                                .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                        ),
                )
            })
    }
}

/// `None` se não há mapa escolhido.
fn convert_args(selection: &Selection, briefing_only: bool) -> Option<Vec<String>> {
    let maps = selection.maps.as_ref()?;
    let chosen: Vec<_> = maps.iter().filter(|map| selection.chosen.contains(&map.id)).collect();
    if chosen.is_empty() {
        return None;
    }
    let mut args = vec!["convert".to_string(), selection.project.id.clone()];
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

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match (&self.selection, &self.projects) {
            (Some(selection), _) => self.project(selection, cx).into_any_element(),
            (None, Some(projects)) => self.project_list(projects, cx).into_any_element(),
            (None, None) => self.welcome(cx).into_any_element(),
        };
        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(content)
            .when_some(self.error.clone(), |this, error| this.child(Alert::error("error", error)))
            .when_some(self.running.as_ref().map(|(label, _)| label.clone()), |this, label| {
                this.child(
                    h_flex().gap_3().child(Spinner::new().small()).child(div().flex_1().text_sm().child(label)).child(
                        Button::new("cancel").ghost().small().label("Cancelar").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.stop();
                                // Sem mapas não há o que mostrar na tela do projeto.
                                this.selection = this.selection.take().filter(|s| s.maps.is_some());
                                cx.notify();
                            },
                        )),
                    ),
                )
            })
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
        let args = |chosen: &[&str], briefing| convert_args(&selection(chosen), briefing).map(|args| args.join(" "));
        assert_eq!(args(&["a", "b"], false).unwrap(), "convert p --fresh");
        assert_eq!(args(&["b"], true).unwrap(), "convert p --map b --briefing-only");
        assert_eq!(args(&[], false), None);
    }
}
