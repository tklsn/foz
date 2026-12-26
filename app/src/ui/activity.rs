use gpui_kit::{Context, SharedString, Task};
use smol::channel::Sender;

/// O que está em andamento e o erro da última tentativa.
/// O `Workspace` é o dono e o único que altera; as outras telas só leem.
#[derive(Default)]
pub struct Activity {
    /// Largar a tarefa encerra o processo dela.
    running: Option<(SharedString, Task<()>)>,
    generating: bool,
    /// Pede ao motor que salve e pare. Só enquanto o pedido não foi feito.
    cancel: Option<Sender<()>>,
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
        self.cancel = None;
        self.error = None;
        cx.notify();
    }

    /// A tarefa em andamento é uma geração. Com `cancel`, ela sabe parar sem perder o que ficou pronto.
    pub fn mark_generating(&mut self, cancel: Option<Sender<()>>, cx: &mut Context<Self>) {
        self.generating = true;
        self.cancel = cancel;
        cx.notify();
    }

    /// Pede que a geração pare. `false` se não dá para pedir, ou se o pedido já foi feito: resta `stop`.
    pub fn ask_to_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let asked = self.cancel.take().is_some_and(|cancel| cancel.try_send(()).is_ok());
        if let Some((label, _)) = self.running.as_mut().filter(|_| asked) {
            *label = "Cancelando e salvando o que ficou pronto…".into();
            cx.notify();
        }
        asked
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.running = None;
        self.generating = false;
        self.cancel = None;
        cx.notify();
    }

    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }
}
