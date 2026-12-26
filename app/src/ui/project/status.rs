//! O que está acontecendo: botões de gerar, andamento e avisos de cancelado ou incompleto.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    h_flex,
    progress::Progress,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, SharedString};

use super::groups::{Tally, tally};
use super::{ProjectEvent, ProjectView};
use crate::ui::widgets::{muted, progress_row};

impl ProjectView {
    /// Com algo em andamento, o que é e quanto falta; senão, os botões de gerar.
    pub(super) fn actions(&self, label: Option<SharedString>, ready: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(label) = label else { return self.buttons(ready, cx) };
        let generating = self.activity.read(cx).generating() && self.started && !self.steps.is_empty();
        v_flex()
            .gap_2()
            .child(progress_row(label, cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Cancel))).flex_wrap())
            .when(generating, |this| {
                let tally = tally(&self.steps);
                let text = count(&tally);
                this.child(
                    Progress::new("progress")
                        .color(cx.theme().primary)
                        .value(tally.done as f32 * 100. / tally.total as f32)
                        .accessibility_label(text.clone()),
                )
                .child(muted(text, cx))
            })
            .into_any_element()
    }

    fn buttons(&self, ready: bool, cx: &mut Context<Self>) -> AnyElement {
        let tally = tally(&self.steps);
        let resuming = tally.done > 0 && tally.done < tally.total && !self.selection.fresh;
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("convert")
                    .primary()
                    .label(if resuming { "Continuar geração" } else { "Gerar entregáveis" })
                    .disabled(!ready)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Convert { briefing_only: false }))),
            )
            .child(
                Button::new("briefing")
                    .outline()
                    .label("Só o briefing")
                    .tooltip("Reúne o texto que seria enviado à IA, sem enviar nada e sem gastar créditos")
                    .disabled(!ready)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ProjectEvent::Convert { briefing_only: true }))),
            )
            .into_any_element()
    }

    /// O aviso do que ficou pela metade. Com erro na tela, ele já explica.
    pub(super) fn notice(&self, failed_run: bool) -> Option<Alert> {
        let Tally { done, total, failed, .. } = tally(&self.steps);
        // Só um “Refazer” cancelado termina com tudo pronto: a geração anterior volta.
        if self.cancelled && done == total {
            return Some(Alert::info("cancelled", "Cancelado. Os entregáveis continuam como estavam."));
        }
        if self.cancelled {
            return Some(Alert::warning(
                "cancelled",
                "Geração cancelada. O que ficou pronto foi salvo: gere de novo para continuar de onde parou.",
            ));
        }
        if failed_run || self.output.is_some() || done == total {
            return None;
        }
        Some(if failed > 0 {
            Alert::warning("incomplete", "Há etapa com falha. Gere de novo para tentar outra vez.")
        } else {
            Alert::info("incomplete", format!("{done} de {total} etapas prontas. Gere de novo para continuar."))
        })
    }
}

/// “3 de 8 etapas”, avisando quando o total ainda vai crescer.
pub(super) fn count(tally: &Tally) -> String {
    let mut text = format!("{} de {} etapas", tally.done, tally.total);
    if tally.failed > 0 {
        text += &format!(" · {} com falha", tally.failed);
    }
    if tally.epics_pending {
        text += " · o total aumenta quando os épicos forem definidos";
    }
    text
}
