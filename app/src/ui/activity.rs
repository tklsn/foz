use gpui_kit::{Context, SharedString, Task};

/// O que está em andamento e o erro da última tentativa.
/// O `Workspace` é o dono e o único que altera; as outras telas só leem.
#[derive(Default)]
pub struct Activity {
    /// Largar a tarefa encerra o processo dela.
    running: Option<(SharedString, Task<()>)>,
    generating: bool,
    error: Option<SharedString>,
}

impl Activity {
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn generating(&self) -> bool {
        self.generating
    }

    pub fn label(&self) -> Option<SharedString> {
        self.running.as_ref().map(|(label, _)| label.clone())
    }

    pub fn error(&self) -> Option<SharedString> {
        self.error.clone()
    }

    /// Troca a tarefa em andamento por outra.
    pub fn begin(&mut self, label: &'static str, task: Task<()>, cx: &mut Context<Self>) {
        self.running = Some((label.into(), task));
        self.generating = false;
        self.error = None;
        cx.notify();
    }

    /// A tarefa em andamento é uma geração.
    pub fn mark_generating(&mut self, cx: &mut Context<Self>) {
        self.generating = true;
        cx.notify();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.running = None;
        self.generating = false;
        cx.notify();
    }

    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }
}
