//! Barra lateral: busca e lista de projetos, configuração e saída da conta.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, TITLE_BAR_HEIGHT,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, TestSupportExt as _, Window, div, px,
};

use super::activity::Activity;
use super::layout::SIDEBAR_WIDTH;
use super::widgets::{logo, muted, title};
use crate::engine::Project;

pub enum SidebarEvent {
    Open(Project),
    /// Clicou no projeto que já está aberto: não há o que trocar, só o que fechar.
    Current,
    Reload,
    Import,
    OpenProviders,
    SignOut,
}

pub struct Sidebar {
    activity: Entity<Activity>,
    /// `None` antes de entrar.
    projects: Option<Vec<Project>>,
    /// O id do projeto aberto.
    open: Option<String>,
    search: Entity<InputState>,
    _search_changed: Subscription,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

impl Sidebar {
    pub fn new(activity: Entity<Activity>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar projeto"));
        let _search_changed = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self { activity, projects: None, open: None, search, _search_changed }
    }

    pub fn has_projects(&self) -> bool {
        self.projects.is_some()
    }

    pub fn set_projects(&mut self, projects: Option<Vec<Project>>, cx: &mut Context<Self>) {
        self.projects = projects;
        cx.notify();
    }

    #[cfg(test)]
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.focus(window, cx));
    }

    pub fn set_open(&mut self, open: Option<String>, cx: &mut Context<Self>) {
        self.open = open;
        cx.notify();
    }

    fn project_row(&self, ix: usize, project: &Project, selected: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let open = project.clone();
        let generating = self.activity.read(cx).generating();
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
            .map(|this| match (selected, generating) {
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
                if selected {
                    cx.emit(SidebarEvent::Current)
                } else if !this.activity.read(cx).generating() {
                    cx.emit(SidebarEvent::Open(open.clone()))
                }
            }))
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_lowercase();
        let busy = self.activity.read(cx).busy();
        let mut rows = Vec::new();
        let mut lab = None;
        for (ix, project) in self.projects.iter().flatten().enumerate() {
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
            rows.push(self.project_row(ix, project, self.open.as_ref() == Some(&project.id), cx).into_any_element());
        }
        let empty = rows.is_empty();

        v_flex()
            .w(SIDEBAR_WIDTH)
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
                    .child(h_flex().gap_2().pb_2().child(logo(px(28.))).child(title("Foz").text_lg()))
                    .child(
                        h_flex().justify_between().child(title("Projetos")).child(
                            Button::new("reload")
                                .ghost()
                                .small()
                                .icon(IconName::RefreshCw)
                                .tooltip("Atualizar a lista")
                                .accessibility_label("Atualizar a lista")
                                .disabled(busy)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Reload))),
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
                            .tooltip("Abre um projeto exportado do D.E.C.K ou da SofIA")
                            .disabled(busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::Import))),
                    )
                    .child(
                        Button::new("providers")
                            .ghost()
                            .small()
                            .icon(IconName::KeyRound)
                            .label("Provedores de IA")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::OpenProviders))),
                    )
                    .child(
                        Button::new("sign-out")
                            .ghost()
                            .small()
                            .icon(IconName::LogOut)
                            .label("Sair da conta")
                            .disabled(busy)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SidebarEvent::SignOut))),
                    ),
            )
    }
}

fn matches(project: &Project, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| project.title.to_lowercase().contains(word) || project.lab.to_lowercase().contains(word))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, WindowOptions};

    use super::*;

    fn project(id: &str, title: &str, lab: &str) -> Project {
        Project { id: id.into(), title: title.into(), lab: lab.into() }
    }

    #[test]
    fn searches_title_and_lab() {
        let project = project("1", "Monitor de Notícias", "AEIOU");
        assert!(matches(&project, ""));
        assert!(matches(&project, "notícias aeiou"));
        assert!(!matches(&project, "outro"));
    }

    #[gpui_kit::test]
    fn filters_and_opens_a_project(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let opened = Rc::new(RefCell::new(Vec::new()));
        let task = cx.update(|cx| {
            let opened = opened.clone();
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                let activity = cx.new(|_| Activity::default());
                let sidebar = cx.new(|cx| Sidebar::new(activity, window, cx));
                cx.subscribe(&sidebar, move |_, event: &SidebarEvent, _| {
                    if let SidebarEvent::Open(project) = event {
                        opened.borrow_mut().push(project.id.clone());
                    }
                })
                .detach();
                let projects = vec![project("a", "Horta", "Lab"), project("b", "Biblioteca", "Lab")];
                sidebar.update(cx, |sidebar, cx| sidebar.set_projects(Some(projects), cx));
                sidebar
            })
        });
        cx.run_until_parked();
        let (window, sidebar) = smol::block_on(task).unwrap();

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("project", 0usize)).is_some());
            let search = sidebar.read(cx).search.clone();
            search.update(cx, |search, cx| search.focus(window, cx));
            window.input("biblio", cx);
            assert!(window.try_find(("project", 0usize)).is_none());
            window.click(("project", 1usize), cx);
        })
        .unwrap();
        assert_eq!(*opened.borrow(), ["b"]);
    }
}
