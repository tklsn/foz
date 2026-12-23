//! Andamento da geração: etapas e mensagens do motor.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, spinner::Spinner, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, div};

use super::ProjectView;
use crate::engine::StepStatus;
use crate::ui::widgets::section;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum LineKind {
    Info,
    Warning,
}

impl ProjectView {
    pub(super) fn steps(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let done = self.steps.iter().filter(|step| step.status == StepStatus::Done).count();
        let rows = self.steps.iter().map(|step| {
            let icon = |name: IconName, color| Icon::new(name).small().text_color(color).into_any_element();
            // Parada no meio (cancelada ou com erro), a etapa não está mais em andamento.
            let running = step.status == StepStatus::Running && busy;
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
