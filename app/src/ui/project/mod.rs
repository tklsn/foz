//! Tela do projeto: o que gerar, onde salvar, o andamento e o resultado.

mod ai;
mod destination;
mod groups;
mod maps;
mod progress;
mod selection;
mod setup;
mod status;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui_kit::component::{alert::Alert, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, SharedString, Window, px};

use super::activity::Activity;
use super::finished::finished;
use super::layout::content_width;
use super::widgets::{muted, title};
use crate::engine::{Event, Project, Step, StepStatus};
use crate::settings::Settings;
use progress::LineKind;
use selection::{Selection, convert_args};

pub enum ProjectEvent {
    Convert {
        briefing_only: bool,
    },
    /// Gera de novo a etapa com este id.
    Redo(String),
    Cancel,
    ChooseOutput,
    ChooseAi,
    /// Abre no D.E.C.K o projeto desta pasta.
    OpenInDeck(PathBuf),
    /// Mostra um arquivo da pasta de um projeto.
    Read {
        dir: PathBuf,
        file: String,
    },
}

pub struct ProjectView {
    activity: Entity<Activity>,
    settings: Entity<Settings>,
    selection: Selection,
    steps: Vec<Step>,
    /// A pasta a que as etapas pertencem.
    dir: Option<PathBuf>,
    /// As etapas são da execução em andamento, e não de uma anterior.
    started: bool,
    /// Caracteres já escritos pelas etapas em andamento.
    progress: HashMap<String, usize>,
    /// A etapa que espera a confirmação para ser refeita.
    confirming: Option<String>,
    cancelled: bool,
    /// As opções reabertas pelo usuário enquanto as etapas estão em foco.
    setup_open: bool,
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
            dir: None,
            started: false,
            progress: HashMap::new(),
            confirming: None,
            cancelled: false,
            setup_open: false,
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
        self.dir = None;
        self.start_run(cx);
    }

    fn start_run(&mut self, cx: &mut Context<Self>) {
        self.started = false;
        self.progress.clear();
        self.confirming = None;
        self.cancelled = false;
        self.setup_open = false;
        self.log.clear();
        self.output = None;
        cx.notify();
    }

    /// Já há etapas da execução em andamento: cancelar pode salvar o que ficou pronto.
    pub fn started(&self) -> bool {
        self.started
    }

    /// Os argumentos para refazer a etapa; `None` se não há uma geração salva.
    pub fn start_redo(&mut self, step: &str, cx: &mut Context<Self>) -> Option<Vec<String>> {
        let dir = self.dir.as_ref()?.display().to_string();
        self.start_run(cx);
        Some(vec!["redo".into(), dir, step.into()])
    }

    /// O aviso de “Pronto” e as etapas não valem para a pasta nova.
    pub fn output_changed(&mut self, cx: &mut Context<Self>) {
        self.clear_results(cx);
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
            Event::Steps { dir, steps } => {
                let running = |id: &str| steps.iter().any(|s| s.id == id && s.status == StepStatus::Running);
                self.progress.retain(|id, _| running(id));
                // O descarte já aconteceu: da próxima vez, continua de onde esta execução parar.
                if steps.iter().any(|step| step.status == StepStatus::Running) && self.activity.read(cx).generating() {
                    self.selection.fresh = false;
                }
                self.steps = steps;
                self.dir = Some(dir);
                self.started = true;
            }
            Event::Progress { id, chars } => {
                self.progress.insert(id, chars);
            }
            Event::Cancelled { dir } => self.cancelled = dir.is_some(),
            Event::Log { message } => self.log.push((LineKind::Info, message.into())),
            Event::Warning { message } => self.log.push((LineKind::Warning, message.into())),
            Event::Done { dir } => self.output = Some(dir),
            Event::Projects { .. } | Event::Models { .. } | Event::Error { .. } => {}
        }
        cx.notify();
    }
}

impl Render for ProjectView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = content_width(window);
        // Em telas estreitas: margens menores e as partes de cada épico numa segunda linha.
        let margin = if width < px(560.) { px(16.) } else { px(32.) };
        let narrow = width < px(620.);
        let activity = self.activity.read(cx);
        let (busy, label, error) = (activity.busy(), activity.label(), activity.error());
        // Gerando ou com resultado, as etapas são o assunto e as opções se recolhem.
        let compact = activity.generating() || !self.steps.is_empty() || self.output.is_some();
        let ready = !busy && self.convert_args(Path::new(""), false).is_some();
        let loaded = self.selection.maps.is_some();
        let notice = (!busy).then(|| self.notice(error.is_some())).flatten();
        v_flex()
            .w_full()
            .max_w(px(720.))
            .mx_auto()
            .px(margin)
            .pt_4()
            .pb_8()
            .gap_4()
            .child(
                v_flex()
                    .gap_1()
                    .child(title(&self.selection.project.title).text_2xl())
                    .child(muted(&self.selection.project.lab, cx)),
            )
            .when(loaded, |this| this.child(self.setup(compact, busy, cx)))
            .child(self.actions(label, ready, cx))
            .children(error.map(|error| Alert::error("error", error)))
            .children(notice)
            .children(self.output.clone().filter(|_| !busy).map(|dir| {
                let sofia = self.settings.read(cx).sofia_url();
                let on_deck = {
                    let dir = dir.clone();
                    cx.listener(move |_, _, _, cx| cx.emit(ProjectEvent::OpenInDeck(dir.clone())))
                };
                let on_read = {
                    let (dir, view) = (dir.clone(), cx.entity());
                    move |file: &str, _: &mut Window, cx: &mut App| {
                        let event = ProjectEvent::Read { dir: dir.clone(), file: file.into() };
                        view.update(cx, |_, cx| cx.emit(event));
                    }
                };
                finished(dir, sofia, on_read, on_deck, cx)
            }))
            .when(!self.steps.is_empty(), |this| this.child(self.steps(busy, narrow, cx)))
            .when(!self.log.is_empty(), |this| this.child(self.log(cx)))
            .when(self.steps.is_empty() && self.log.is_empty() && loaded, |this| {
                this.child(muted(
                    "Gerar envia o texto das discussões ao provedor de IA configurado e consome créditos. \
                     Use “Só o briefing” antes para conferir esse texto.",
                    cx,
                ))
            })
    }
}
