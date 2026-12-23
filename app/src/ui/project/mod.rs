//! Tela do projeto: o que gerar, onde salvar, o andamento e o resultado.

mod ai;
mod destination;
mod maps;
mod progress;
mod selection;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui_kit::component::{
    Disableable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, SharedString, Window, px};

use super::activity::Activity;
use super::finished::finished;
use super::widgets::{muted, progress_row, title};
use crate::engine::{Event, Project, Step};
use crate::settings::Settings;
use progress::LineKind;
use selection::{Selection, convert_args};

pub enum ProjectEvent {
    Convert {
        briefing_only: bool,
    },
    Cancel,
    ChooseOutput,
    ChooseAi,
    /// Abre no D.E.C.K o projeto desta pasta.
    OpenInDeck(PathBuf),
}

pub struct ProjectView {
    activity: Entity<Activity>,
    settings: Entity<Settings>,
    selection: Selection,
    steps: Vec<Step>,
    log: Vec<(LineKind, SharedString)>,
    output: Option<PathBuf>,
}

impl EventEmitter<ProjectEvent> for ProjectView {}

impl ProjectView {
    pub fn new(project: Project, activity: Entity<Activity>, settings: Entity<Settings>) -> Self {
        Self {
            activity,
            settings,
            selection: Selection { project, maps: None, chosen: HashSet::new(), fresh: false },
            steps: Vec::new(),
            log: Vec::new(),
            output: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.selection.project.id
    }

    pub fn has_maps(&self) -> bool {
        self.selection.maps.is_some()
    }

    /// `None` se não há mapa escolhido.
    pub fn convert_args(&self, base: &Path, briefing_only: bool) -> Option<Vec<String>> {
        convert_args(&self.selection, base, briefing_only)
    }

    pub fn clear_results(&mut self, cx: &mut Context<Self>) {
        self.steps.clear();
        self.log.clear();
        self.output = None;
        cx.notify();
    }

    /// O aviso de “Pronto” não vale para a pasta nova.
    pub fn output_changed(&mut self, cx: &mut Context<Self>) {
        self.output = None;
        cx.notify();
    }

    /// Um comando do motor terminou bem.
    pub fn succeeded(&mut self, cx: &mut Context<Self>) {
        // Da próxima vez, continua em vez de descartar o que acabou de ser gerado.
        if self.output.is_some() {
            self.selection.fresh = false;
            cx.notify();
        }
    }

    pub fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Maps { maps } => {
                self.selection.chosen = maps.iter().map(|map| map.id.clone()).collect();
                self.selection.maps = Some(maps);
            }
            Event::Steps { steps } => self.steps = steps,
            Event::Log { message } => self.log.push((LineKind::Info, message.into())),
            Event::Warning { message } => self.log.push((LineKind::Warning, message.into())),
            Event::Done { dir } => self.output = Some(dir),
            Event::Projects { .. } | Event::Models { .. } | Event::Error { .. } => {}
        }
        cx.notify();
    }
}

impl Render for ProjectView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let activity = self.activity.read(cx);
        let (busy, label, error) = (activity.busy(), activity.label(), activity.error());
        let ready = !busy && self.convert_args(Path::new(""), false).is_some();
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
                    .child(title(&self.selection.project.title).text_2xl())
                    .child(muted(&self.selection.project.lab, cx)),
            )
            .when(self.selection.maps.is_some(), |this| {
                this.child(self.maps(busy, cx)).child(self.destination(busy, cx)).child(self.ai(busy, cx))
            })
            .child(match label {
                Some(label) => {
                    progress_row(label, cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Cancel))).into_any_element()
                }
                None => {
                    h_flex()
                        .gap_2()
                        .child(Button::new("convert").primary().label("Gerar entregáveis").disabled(!ready).on_click(
                            cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Convert { briefing_only: false })),
                        ))
                        .child(
                            Button::new("briefing")
                                .outline()
                                .label("Só o briefing")
                                .tooltip("Reúne o texto que seria enviado à IA, sem enviar nada e sem gastar créditos")
                                .disabled(!ready)
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Convert { briefing_only: true })),
                                ),
                        )
                        .into_any_element()
                }
            })
            .children(error.map(|error| Alert::error("error", error)))
            .children(self.output.clone().filter(|_| !busy).map(|dir| {
                let sofia = self.settings.read(cx).sofia_url();
                let on_deck = {
                    let dir = dir.clone();
                    cx.listener(move |_, _, _, cx| cx.emit(ProjectEvent::OpenInDeck(dir.clone())))
                };
                finished(dir, sofia, on_deck, cx)
            }))
            .when(!self.steps.is_empty(), |this| this.child(self.steps(busy, cx)))
            .when(!self.log.is_empty(), |this| this.child(self.log(cx)))
            .when(self.steps.is_empty() && self.log.is_empty() && self.selection.maps.is_some(), |this| {
                this.child(muted(
                    "Gerar envia o texto das discussões ao provedor de IA configurado e consome créditos. \
                     Use “Só o briefing” antes para conferir esse texto.",
                    cx,
                ))
            })
    }
}
