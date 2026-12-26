//! Andamento da geração: etapas e mensagens do motor.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, ElementId, FontWeight, SharedString, div, px};

use super::groups::{Row, rows, tally};
use super::status::count;
use super::{ProjectEvent, ProjectView};
use crate::engine::{Step, StepStatus};
use crate::ui::finished::INDEX;
use crate::ui::widgets::muted;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum LineKind {
    Info,
    Warning,
}

impl ProjectView {
    pub(super) fn steps(&self, busy: bool, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let tally = tally(&self.steps);
        // Durante a geração a contagem já está junto da barra.
        let heading = if busy { "Etapas".into() } else { count(&tally) };
        let rows: Vec<_> = rows(&self.steps)
            .into_iter()
            .enumerate()
            .map(|(ix, row)| {
                let row = match row {
                    Row::Single(step) => self.single(step, busy, narrow, cx),
                    Row::Epic { name, scenarios, stories } => {
                        let parts = [("cenários", "Cenários", scenarios), ("histórias", "Histórias", stories)];
                        self.epic(ix, name, parts, busy, narrow, cx)
                    }
                };
                row.when(ix > 0, |this| this.border_t_1().border_color(cx.theme().border))
            })
            .collect();
        // Com o aviso de “Pronto” na tela, os mesmos botões já estão nele.
        let dir = self.dir.clone().filter(|_| self.output.is_none() && self.steps.iter().any(|s| s.file.is_some()));
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(div().flex_1().min_w(px(180.)).text_sm().font_weight(FontWeight::MEDIUM).child(heading))
                    .children(dir.map(|dir| {
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("read-index")
                                    .outline()
                                    .small()
                                    .label("Ler tudo")
                                    .on_click(cx.listener(|this, _, _, cx| this.read(INDEX, cx))),
                            )
                            .child(
                                Button::new("open-dir")
                                    .outline()
                                    .small()
                                    .label("Abrir pasta")
                                    .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                            )
                    })),
            )
            .child(v_flex().rounded_md().border_1().border_color(cx.theme().border).children(rows))
    }

    fn read(&self, file: &str, cx: &mut Context<Self>) {
        if let Some(dir) = self.dir.clone() {
            cx.emit(ProjectEvent::Read { dir, file: file.into() });
        }
    }

    /// O nome da linha. Com resultado, clicar nele abre a leitura.
    fn name(&self, id: ElementId, name: &str, file: Option<String>, muted: bool, cx: &mut Context<Self>) -> AnyElement {
        // O botão não quebra linha por conta própria.
        let text = div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_sm()
            .when(muted, |this| this.text_color(cx.theme().muted_foreground))
            .child(SharedString::from(name));
        let Some(file) = file else {
            return div().flex_1().min_w_0().px_2p5().child(text).into_any_element();
        };
        Button::new(id)
            .ghost()
            .flex_1()
            .min_w_0()
            .h_auto()
            .py_1()
            .accessibility_label(format!("Ler {name}"))
            // Depois de duas linhas vêm as reticências, e o nome inteiro fica na dica.
            .tooltip(SharedString::from(name))
            .child(text.line_clamp(2).text_ellipsis())
            .on_click(cx.listener(move |this, _, _, cx| this.read(&file, cx)))
            .into_any_element()
    }

    /// Parada no meio (cancelada ou com erro), a etapa não está mais em andamento.
    fn running(&self, ix: usize, busy: bool) -> bool {
        self.steps[ix].status == StepStatus::Running && busy
    }

    fn written(&self, ix: usize, busy: bool) -> Option<usize> {
        self.progress.get(&self.steps[ix].id).copied().filter(|_| self.running(ix, busy))
    }

    fn single(&self, ix: usize, busy: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let step = &self.steps[ix];
        let running = self.running(ix, busy);
        let quiet = !running && step.status != StepStatus::Done;
        let written = self.written(ix, busy).map(writing);
        let (beside, below) = if narrow { (None, written) } else { (written, None) };
        let line = h_flex()
            .min_h_7()
            .gap_1()
            .child(status_icon(step.status, running, cx))
            .child(self.name(("step", ix).into(), &step.name, step.file.clone(), quiet, cx))
            .children(beside.map(|text| muted(text, cx)))
            .when(step.status == StepStatus::Failed, |this| this.child(failed(cx)))
            .child(self.redo(ix, &step.name, busy, cx));
        v_flex()
            .px_2()
            .py_1()
            .child(line)
            .children(below.map(|text| muted(text, cx).pl_8().text_xs()))
            .children(self.confirmation(ix, None, cx))
    }

    fn epic(
        &self,
        row: usize,
        name: &str,
        parts: [(&'static str, &'static str, Option<usize>); 2],
        busy: bool,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let present = || parts.iter().filter_map(|(_, _, ix)| *ix);
        let running = present().any(|ix| self.running(ix, busy));
        let status = combined(present().map(|ix| self.steps[ix].status));
        let file = present().find_map(|ix| self.steps[ix].file.clone());
        let quiet = !running && file.is_none();
        let chips: Vec<_> = parts
            .iter()
            .filter_map(|(_, label, ix)| ix.map(|ix| (*label, ix)))
            .map(|(label, ix)| {
                let step = &self.steps[ix];
                let running = self.running(ix, busy);
                h_flex()
                    .flex_none()
                    .gap_1()
                    .child(status_icon(step.status, running, cx))
                    .child(
                        div()
                            .text_xs()
                            .map(|this| match step.status {
                                StepStatus::Failed => this.text_color(cx.theme().danger),
                                StepStatus::Done => this,
                                _ => this.text_color(cx.theme().muted_foreground),
                            })
                            .child(label),
                    )
                    .child(self.redo(ix, &step.name, busy, cx))
            })
            .collect();
        let chips = h_flex().gap_1().children(chips);
        // Estreito, os botões tirariam o espaço do nome: descem para a linha de baixo.
        let (beside, below) = if narrow { (None, Some(chips)) } else { (Some(chips.flex_none()), None) };
        let line = h_flex()
            .min_h_7()
            .gap_1()
            .child(status_icon(status, running, cx))
            .child(self.name(("epic", row).into(), name, file, quiet, cx))
            .children(beside);
        // Embaixo do nome, para a linha não mudar de largura enquanto escreve.
        let writing: Vec<_> = parts
            .iter()
            .filter_map(|(kind, _, ix)| {
                ix.and_then(|ix| self.written(ix, busy)).map(|chars| format!("{kind}: {}", writing(chars)))
            })
            .collect();
        let confirmations: Vec<_> =
            parts.iter().filter_map(|(kind, _, ix)| ix.and_then(|ix| self.confirmation(ix, Some(kind), cx))).collect();
        v_flex()
            .px_2()
            .py_1()
            .child(line)
            .children(below.map(|chips| chips.flex_wrap().gap_x_4().pl_7()))
            .when(!writing.is_empty(), |this| this.child(muted(writing.join(" · "), cx).pl_8().text_xs()))
            .children(confirmations)
    }

    /// Discreto, mas sempre na tela e na ordem do teclado. Sem ele, o espaço fica para alinhar.
    fn redo(&self, ix: usize, name: &str, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let step = &self.steps[ix];
        if step.status != StepStatus::Done || busy {
            return div().flex_none().size_6().into_any_element();
        }
        let id = step.id.clone();
        Button::new(("redo", ix))
            .ghost()
            .small()
            .icon(Icon::new(IconName::RotateCcw).text_color(cx.theme().muted_foreground))
            .tooltip(format!("Refazer {name}"))
            .accessibility_label(format!("Refazer {name}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.confirming = Some(id.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    /// Depois do primeiro clique em refazer: o que será apagado e a confirmação.
    fn confirmation(&self, ix: usize, kind: Option<&str>, cx: &mut Context<Self>) -> Option<Div> {
        let id = self.steps[ix].id.clone();
        if self.confirming.as_ref() != Some(&id) || self.activity.read(cx).busy() {
            return None;
        }
        let text = match kind {
            Some(kind) => format!("Refazer {kind}? {}", warning(&self.steps, ix)),
            None => warning(&self.steps, ix),
        };
        Some(
            h_flex()
                // Sem largura, os botões descem para baixo do texto.
                .flex_wrap()
                .gap_2()
                .pl_8()
                .py_1()
                .child(div().flex_1().min_w(px(220.)).child(muted(text, cx)))
                // Os dois botões juntos: um não fica sozinho numa linha.
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(("confirm-redo", ix))
                                .danger()
                                .small()
                                .label("Refazer")
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(ProjectEvent::Redo(id.clone())))),
                        )
                        .child(Button::new(("keep", ix)).ghost().small().label("Voltar").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.confirming = None;
                                cx.notify();
                            },
                        ))),
                ),
        )
    }

    pub(super) fn log(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex().gap_1().text_sm().children(self.log.iter().map(|(kind, line)| {
            div()
                .text_color(match kind {
                    LineKind::Info => cx.theme().muted_foreground,
                    LineKind::Warning => cx.theme().warning,
                })
                .child(line.clone())
        }))
    }
}

fn status_icon(status: StepStatus, running: bool, cx: &App) -> AnyElement {
    let icon = |name: IconName, color| Icon::new(name).small().text_color(color).into_any_element();
    let content = match status {
        _ if running => Spinner::new().small().into_any_element(),
        StepStatus::Done => icon(IconName::CircleCheck, cx.theme().success),
        StepStatus::Failed => icon(IconName::CircleX, cx.theme().danger),
        _ => icon(IconName::Circle, cx.theme().muted_foreground),
    };
    div().flex_none().child(content).into_any_element()
}

/// O estado da linha de um épico: falha vale mais que tudo; pronto só com as duas partes.
fn combined(statuses: impl Iterator<Item = StepStatus>) -> StepStatus {
    let statuses: Vec<_> = statuses.collect();
    if statuses.contains(&StepStatus::Failed) {
        StepStatus::Failed
    } else if statuses.iter().all(|status| *status == StepStatus::Done) {
        StepStatus::Done
    } else {
        StepStatus::Pending
    }
}

fn failed(cx: &App) -> Div {
    div().text_xs().text_color(cx.theme().danger).child("Falhou")
}

fn writing(chars: usize) -> String {
    format!("escrevendo… {} caracteres", thousands(chars))
}

/// Uma etapa de projeto leva junto todas as seguintes; a de um épico (`historias:2`), só ela.
fn warning(steps: &[Step], ix: usize) -> String {
    let following = if steps[ix].id.contains(':') { 0 } else { steps.len() - ix - 1 };
    match following {
        0 => "Substitui só esta etapa.".into(),
        1 => "Apaga também a etapa seguinte.".into(),
        n => format!("Apaga também as {n} etapas seguintes."),
    }
}

fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let groups: Vec<_> = digits.as_bytes().rchunks(3).rev().map(String::from_utf8_lossy).collect();
    groups.join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_will_be_erased() {
        let steps: Vec<_> = ["epicos", "cenarios:1", "roadmap", "decisoes"]
            .map(|id| Step { id: id.into(), name: id.into(), status: StepStatus::Done, file: None })
            .into();
        assert_eq!(warning(&steps, 0), "Apaga também as 3 etapas seguintes.");
        assert_eq!(warning(&steps, 1), "Substitui só esta etapa.");
        assert_eq!(warning(&steps, 2), "Apaga também a etapa seguinte.");
        assert_eq!(warning(&steps, 3), "Substitui só esta etapa.");
    }

    #[test]
    fn combines_the_two_parts_of_an_epic() {
        use StepStatus::*;
        assert_eq!(combined([Done, Done].into_iter()), Done);
        assert_eq!(combined([Done, Pending].into_iter()), Pending);
        assert_eq!(combined([Done, Failed].into_iter()), Failed);
    }

    #[test]
    fn groups_thousands() {
        assert_eq!([0, 999, 1234, 1_234_567].map(thousands), ["0", "999", "1.234", "1.234.567"]);
    }
}
