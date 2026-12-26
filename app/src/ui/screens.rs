//! Testes de janela das duas telas, em largura estreita e larga, com um projeto fictício.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{h_flex, scroll::ScrollableElement as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, Bounds, Context, Entity, ListOffset, TestAppContext, Window, WindowBounds, WindowOptions, div, px,
    size,
};

use super::activity::Activity;
use super::layout::{SIDEBAR_WIDTH, sidebar_beside};
use super::project::{ProjectEvent, ProjectView};
use super::reader::Reader;
use crate::engine::{Event, Map, Project, Step, StepStatus};
use crate::settings::Settings;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("foz-telas-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("epicos")).unwrap();
    let index = "# Horta comunitária\n\n- [Briefing](00-briefing.md)\n- [Contexto](01-contexto.md)\n\
                 - [Personas](02-personas.md)\n- [Épico: Cadastro: moradores e vizinhos](epicos/01-cadastro.md)\n\
                 - [Épico: Calendário de regas](epicos/02-regas.md)\n- [Decisões, premissas e riscos](decisoes.md)\n";
    std::fs::write(dir.join("README.md"), index).unwrap();
    let document = "# Cadastro: moradores e vizinhos\n\nPermite que cada pessoa do bairro entre na horta, escolha um \
                    canteiro e receba os avisos da semana. O cadastro é curto de propósito: quanto menos campos, mais \
                    gente termina.\n\n## Funcionalidades\n\n- Convite por link\n- Escolha do canteiro\n- Avisos por \
                    e-mail\n\n## Histórias de usuário\n\n### Entrar na horta\n\nComo moradora, quero me cadastrar em um \
                    minuto para começar a plantar.\n\n**Critérios de aceite**\n\nO canteiro fica reservado.\n\n## \
                    Cenários BDD\n\n#### Cadastro concluído\n\n- **Dado** um convite válido\n- **Quando** informo nome \
                    e e-mail\n- **Então** vejo os canteiros livres\n\n| Campo | Obrigatório |\n| --- | --- |\n| Nome | \
                    sim |\n| Telefone | não |\n\nVeja o [índice](../README.md).\n";
    std::fs::write(dir.join("epicos/01-cadastro.md"), document).unwrap();
    for file in ["00-briefing.md", "01-contexto.md", "02-personas.md", "epicos/02-regas.md", "decisoes.md"] {
        std::fs::write(dir.join(file), "# Documento\n\nTexto.\n").unwrap();
    }
    dir
}

fn step(id: &str, name: &str, status: StepStatus, file: &str) -> Step {
    let file = (status == StepStatus::Done).then(|| file.to_string());
    Step { id: id.into(), name: name.into(), status, file }
}

fn steps(stories: StepStatus) -> Vec<Step> {
    use StepStatus::{Done, Pending};
    let first = "epicos/01-cadastro.md";
    let second = "epicos/02-regas.md";
    let long = "Cadastro: moradores e vizinhos";
    vec![
        step("contexto", "Contexto", Done, "01-contexto.md"),
        step("personas", "Personas", Done, "02-personas.md"),
        step("epicos", "Épicos", Done, "README.md"),
        step("cenarios:1", &format!("{long}: cenários BDD"), Done, first),
        step("historias:1", &format!("{long}: histórias"), Done, first),
        step("cenarios:2", "Calendário de regas: cenários BDD", Done, second),
        step("historias:2", "Calendário de regas: histórias", stories, second),
        step("roadmap", "Roadmap", Pending, ""),
        step("decisoes", "Decisões", Pending, ""),
    ]
}

fn project(activity: Entity<Activity>, settings: Entity<Settings>) -> ProjectView {
    let project = Project { id: "p".into(), title: "Horta comunitária".into(), lab: "Laboratório do bairro".into() };
    ProjectView::new(project, activity, settings)
}

fn settings() -> Settings {
    Settings { output: Some("/Users/voce/Documentos/Foz".into()), ..Default::default() }
}

fn maps() -> Event {
    let map = |id: &str, title: &str| Map { id: id.into(), title: title.into() };
    Event::Maps { maps: vec![map("1", "Descoberta"), map("2", "Ideias para a horta")] }
}

/// Larguras de janela: sem barra lateral, e com ela ao lado de um conteúdo bem largo.
const NARROW: f32 = 420.;
const WIDE: f32 = 1600.;

/// Como no app: a barra lateral ocupa o lugar dela quando cabe, e a tela do projeto rola.
struct Frame(Entity<ProjectView>);

impl Render for Frame {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let side = sidebar_beside(window).then(|| div().flex_none().w(SIDEBAR_WIDTH).h_full());
        let content = v_flex().size_full().overflow_y_scrollbar().child(self.0.clone());
        h_flex().size_full().items_start().children(side).child(div().flex_1().min_w_0().h_full().child(content))
    }
}

fn options(width: f32) -> WindowOptions {
    let bounds = Bounds { origin: Default::default(), size: size(px(width), px(900.)) };
    WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() }
}

fn resize(cx: &mut TestAppContext, window: AnyWindowHandle, width: f32) {
    cx.simulate_window_resize(window, size(px(width), px(900.)));
    cx.run_until_parked();
}

type Events = Rc<RefCell<Vec<String>>>;

/// A tela do projeto com as etapas de uma geração parada no meio.
fn open_project(cx: &mut TestAppContext, width: f32) -> (AnyWindowHandle, Events) {
    cx.update(gpui_kit::init);
    let events = Events::default();
    let task = cx.update(|cx| {
        let events = events.clone();
        gpui_kit::open_window(options(width), cx, move |_, cx| {
            let activity = cx.new(|_| Activity::default());
            let settings = cx.new(|_| settings());
            let view = cx.new(|_| project(activity, settings));
            cx.subscribe(&view, move |_, event: &ProjectEvent, _| {
                events.borrow_mut().push(match event {
                    ProjectEvent::Read { file, .. } => format!("ler {file}"),
                    ProjectEvent::Redo(step) => format!("refazer {step}"),
                    _ => "outro".into(),
                });
            })
            .detach();
            view.update(cx, |view, cx| {
                view.apply(maps(), cx);
                view.apply(Event::Steps { dir: "/x".into(), steps: steps(StepStatus::Pending) }, cx);
            });
            cx.new(|_| Frame(view))
        })
    });
    cx.run_until_parked();
    let (window, _) = smol::block_on(task).unwrap();
    (window, events)
}

fn reads_and_redoes(cx: &mut TestAppContext, width: f32) {
    let (window, events) = open_project(cx, width);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // Recolhidas, as opções voltam com um clique.
        assert!(window.try_find("choose-output").is_none());
        window.click("toggle-setup", cx);
        window.render_frame(cx);
        assert!(window.try_find("choose-output").is_some());
        window.click("toggle-setup", cx);
        window.render_frame(cx);
        window.click(("step", 0usize), cx);
        // A quarta linha é o primeiro épico.
        window.click(("epic", 3usize), cx);
        window.render_frame(cx);
        // Estreito, o botão fica embaixo do nome; largo, na mesma linha.
        let name = window.find(("epic", 3usize)).bounds();
        let redo = window.find(("redo", 4usize)).bounds();
        assert_eq!(redo.origin.y >= name.bottom(), width == NARROW);
        assert!(redo.right() <= px(width));
        window.click(("redo", 4usize), cx);
        window.render_frame(cx);
        assert!(window.find(("keep", 4usize)).bounds().right() <= px(width));
        window.click(("confirm-redo", 4usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(*events.borrow(), ["ler 01-contexto.md", "ler epicos/01-cadastro.md", "refazer historias:1"]);
}

#[gpui_kit::test]
fn reads_and_redoes_from_the_steps_when_narrow(cx: &mut TestAppContext) {
    reads_and_redoes(cx, NARROW);
}

#[gpui_kit::test]
fn reads_and_redoes_from_the_steps_when_wide(cx: &mut TestAppContext) {
    reads_and_redoes(cx, WIDE);
}

#[gpui_kit::test]
fn keeps_the_confirmation_and_the_options_when_resized(cx: &mut TestAppContext) {
    let (window, events) = open_project(cx, WIDE);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("toggle-setup", cx);
        window.render_frame(cx);
        window.click(("redo", 4usize), cx);
    })
    .unwrap();
    resize(cx, window, NARROW);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("choose-output").is_some());
        assert!(window.try_find(("confirm-redo", 4usize)).is_some());
    })
    .unwrap();
    assert!(events.borrow().is_empty());
}

fn open_reader(cx: &mut TestAppContext, dir: &std::path::Path, width: f32) -> (AnyWindowHandle, Entity<Reader>) {
    cx.update(gpui_kit::init);
    let task = cx.update(|cx| {
        let dir = dir.to_path_buf();
        gpui_kit::open_window(options(width), cx, move |_, cx| cx.new(|_| Reader::new(&dir, "README.md")))
    });
    cx.run_until_parked();
    let (window, reader) = smol::block_on(task).unwrap();
    (window, reader)
}

fn opens_from_the_list(cx: &mut TestAppContext, width: f32, name: &str) {
    let dir = folder(name);
    let (window, reader) = open_reader(cx, &dir, width);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // Estreito, a lista abre pelo botão; largo, já está ao lado.
        assert_eq!(window.try_find("reader-list").is_some(), width == NARROW);
        if width == NARROW {
            assert!(window.try_find(("doc", 0usize)).is_none());
            window.click("reader-list", cx);
            window.render_frame(cx);
        }
        // O índice e os seis documentos dele.
        assert!(window.try_find(("doc", 6usize)).is_some());
        assert!(window.find("reader-close").bounds().right() <= px(width));
        window.click(("doc", 3usize), cx);
        window.render_frame(cx);
        assert_eq!(reader.read(cx).current(), Some("02-personas.md".as_ref()));
        window.click("reader-back", cx);
        window.render_frame(cx);
        assert_eq!(reader.read(cx).current(), Some("README.md".as_ref()));
    })
    .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[gpui_kit::test]
fn opens_a_document_from_the_list_when_narrow(cx: &mut TestAppContext) {
    opens_from_the_list(cx, NARROW, "lista-estreita");
}

#[gpui_kit::test]
fn opens_a_document_from_the_list_when_wide(cx: &mut TestAppContext) {
    opens_from_the_list(cx, WIDE, "lista-larga");
}

#[gpui_kit::test]
fn keeps_the_document_and_the_position_when_resized(cx: &mut TestAppContext) {
    let dir = folder("posicao");
    let long: String = (1..80).map(|n| format!("Parágrafo {n} do documento.\n\n")).collect();
    std::fs::write(dir.join("README.md"), long).unwrap();
    let (window, reader) = open_reader(cx, &dir, WIDE);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let state = reader.read(cx).view().unwrap();
        state.read(cx).list_state().scroll_to(ListOffset { item_ix: 30, offset_in_item: px(0.) });
    })
    .unwrap();
    let top = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            reader.read(cx).view().unwrap().read(cx).list_state().logical_scroll_top().item_ix
        })
        .unwrap()
    };
    assert_eq!(top(cx), 30);
    resize(cx, window, NARROW);
    assert_eq!(top(cx), 30);
    // A lista por cima do texto, e de volta à janela larga.
    cx.update_window(window, |_, window, cx| window.click("reader-list", cx)).unwrap();
    resize(cx, window, WIDE);
    assert_eq!(top(cx), 30);
    assert_eq!(reader.read_with(cx, |reader, _| reader.current().map(PathBuf::from)), Some("README.md".into()));
    std::fs::remove_dir_all(dir).unwrap();
}
