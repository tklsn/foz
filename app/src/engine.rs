//! Conversa com o motor em Node (`src/cli.ts --json`) e com o processo de login.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use smol::channel::Receiver;
use smol::io::{AsyncBufReadExt, AsyncWriteExt as _, BufReader};
use smol::process::{ChildStdin, Command};
use smol::stream::StreamExt;

use crate::login;
use crate::settings::Active;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub lab: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Map {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Step {
    /// Nome curto, para pedir a etapa de novo: `roadmap`, `historias:2`.
    pub id: String,
    pub name: String,
    pub status: StepStatus,
    /// Onde ler o resultado, relativo à pasta do projeto.
    pub file: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Projects {
        projects: Vec<Project>,
    },
    Maps {
        maps: Vec<Map>,
    },
    Models {
        models: Vec<Model>,
    },
    /// `dir` é a pasta do projeto a que as etapas pertencem.
    Steps {
        dir: PathBuf,
        steps: Vec<Step>,
    },
    /// Quanto a etapa já escreveu.
    Progress {
        id: String,
        chars: usize,
    },
    Log {
        message: String,
    },
    Warning {
        message: String,
    },
    Done {
        dir: PathBuf,
    },
    /// Sem `dir`, nada chegou a ser gerado.
    Cancelled {
        dir: Option<PathBuf>,
    },
    Error {
        message: String,
        expired: bool,
    },
}

pub enum Outcome {
    Finished,
    /// O token venceu: entre de novo e repita.
    Expired,
}

pub enum Session {
    Token(String),
    None,
}

#[derive(Clone)]
pub struct Engine {
    node: PathBuf,
    script: PathBuf,
}

/// O que o motor recebe pelo ambiente, e não por argumentos, que outros processos podem ler.
#[derive(Default)]
pub struct Access {
    pub token: Option<String>,
    pub ai: Option<Active>,
    pub key: Option<String>,
}

/// Quanto o motor tem para salvar e sair depois de um pedido de cancelamento.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(10);

const NODE: &str = if cfg!(windows) { "node.exe" } else { "node" };

/// O motor que vai no instalador, conforme onde cada sistema guarda os recursos do app.
fn installed(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let resources = if cfg!(target_os = "macos") {
        dir.parent()?.join("Resources")
    } else if cfg!(windows) {
        dir.to_path_buf()
    } else {
        dir.parent()?.join("lib").join("foz")
    };
    Some(resources.join("engine")).filter(|engine| engine.join("foz.mjs").is_file())
}

impl Engine {
    /// Instalado, usa o motor e o Node que vieram junto; senão, os do repositório.
    /// `STRATEEGIA_HOME` e `STRATEEGIA_NODE` trocam a pasta do projeto e o executável do Node.
    pub fn from_env() -> Self {
        let home = std::env::var_os("STRATEEGIA_HOME").map(PathBuf::from);
        let bundled = std::env::current_exe().ok().and_then(|exe| installed(&exe)).filter(|_| home.is_none());
        let node = std::env::var_os("STRATEEGIA_NODE").map(PathBuf::from);
        match bundled {
            Some(engine) => Self { node: node.unwrap_or_else(|| engine.join(NODE)), script: engine.join("foz.mjs") },
            None => {
                let root = home.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
                let root = root.canonicalize().unwrap_or(root);
                Self { node: node.unwrap_or_else(|| "node".into()), script: root.join("src").join("cli.ts") }
            }
        }
    }

    /// Roda um comando do CLI. Largar o future encerra o processo; uma mensagem em `cancel` pede que ele salve
    /// o que ficou pronto e saia.
    pub async fn run(
        &self,
        args: &[String],
        access: &Access,
        cancel: Option<&Receiver<()>>,
        mut on_event: impl FnMut(Event),
    ) -> Result<Outcome> {
        let mut command = Command::new(&self.node);
        // Sem isto, o Node abre uma janela de console.
        #[cfg(windows)]
        smol::process::windows::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command
            .arg(&self.script)
            .arg("--json")
            .args(args)
            .env("STRATEEGIA_TOKEN", access.token.as_deref().unwrap_or_default())
            // Sempre definidas: o que estiver no shell de quem abriu o app não vale aqui.
            .env(
                "AI_MODEL",
                access.ai.as_ref().map(|ai| format!("{}/{}", ai.provider.id, ai.model)).unwrap_or_default(),
            )
            .env("AI_BASE_URL", access.ai.as_ref().map(|ai| ai.url.as_str()).unwrap_or_default())
            .env("AI_API_KEY", access.key.as_deref().unwrap_or_default())
            .stdin(if cancel.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Não foi possível iniciar o Node ({})", self.node.display()))?;

        let stdin = child.stdin.take();
        let mut lines = BufReader::new(child.stdout.take().context("sem stdout")?).lines();
        let mut failure = None;
        let read = async {
            while let Some(line) = lines.next().await {
                match serde_json::from_str(&line?) {
                    Ok(Event::Error { expired: true, .. }) => failure = Some(Ok(Outcome::Expired)),
                    Ok(Event::Error { message, .. }) => failure = Some(Err(anyhow::anyhow!(message))),
                    Ok(event) => on_event(event),
                    // Texto solto de alguma dependência.
                    Err(_) => {}
                }
            }
            Ok(())
        };
        match (cancel, stdin) {
            (Some(cancel), Some(stdin)) => smol::future::or(read, stop_when_asked(cancel, stdin)).await?,
            _ => read.await?,
        }
        let status = child.status().await?;
        match failure {
            Some(outcome) => outcome,
            None if status.success() => Ok(Outcome::Finished),
            None => bail!("O motor parou sem explicar o motivo ({status})."),
        }
    }

    /// Os modelos que o provedor oferece. Serve também para testar a conexão.
    pub async fn models(&self, ai: Active, key: Option<String>) -> Result<Vec<Model>> {
        let args = ["models".to_string(), ai.provider.id.to_string()];
        let mut found = Vec::new();
        let access = Access { ai: Some(ai), key, ..Default::default() };
        self.run(&args, &access, None, |event| {
            if let Event::Models { models } = event {
                found = models;
            }
        })
        .await?;
        Ok(found)
    }

    /// Token da sessão salva; com `interactive`, abre a janela de login se não houver uma.
    pub async fn login(&self, interactive: bool) -> Result<Session> {
        let args: &[&str] = if interactive { &["login"] } else { &["login", "--silent"] };
        let output = self_command(args)?.output().await?;
        let token = String::from_utf8(output.stdout)?.trim().to_string();
        match output.status.code() {
            Some(login::OK) if !token.is_empty() => Ok(Session::Token(token)),
            Some(login::OK | login::CANCELLED | login::SIGNED_OUT) => Ok(Session::None),
            _ => bail!("Não foi possível entrar: {}", String::from_utf8_lossy(&output.stderr).trim()),
        }
    }

    pub async fn logout(&self) -> Result<()> {
        let output = self_command(&["logout"])?.output().await?;
        if !output.status.success() {
            bail!("Não foi possível sair: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(())
    }
}

/// Só termina se o motor não sair a tempo: quem espera por isto larga o processo.
async fn stop_when_asked(cancel: &Receiver<()>, mut stdin: ChildStdin) -> Result<()> {
    if cancel.recv().await.is_err() {
        return smol::future::pending().await;
    }
    // Se a escrita falhar, o motor já está saindo.
    let _ = stdin.write_all(b"cancel\n").await;
    let _ = stdin.flush().await;
    smol::Timer::after(CANCEL_TIMEOUT).await;
    bail!("A geração não parou a tempo e foi encerrada. O que já estava pronto continua salvo.")
}

fn self_command(args: &[&str]) -> Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(args).stdin(Stdio::null()).kill_on_drop(true);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_events_of_the_cli() {
        let parse = |line: &str| serde_json::from_str::<Event>(line).unwrap();
        assert_eq!(
            parse(r#"{"type":"maps","title":"P","maps":[{"id":"1","title":"M"}]}"#),
            Event::Maps { maps: vec![Map { id: "1".into(), title: "M".into() }] }
        );
        assert_eq!(parse(r#"{"type":"done","dir":"/x"}"#), Event::Done { dir: "/x".into() });
        assert_eq!(
            parse(
                r#"{"type":"steps","dir":"/x","steps":[{"id":"historias:2","name":"H","status":"done","file":"epicos/02-b.md"}]}"#
            ),
            Event::Steps {
                dir: "/x".into(),
                steps: vec![Step {
                    id: "historias:2".into(),
                    name: "H".into(),
                    status: StepStatus::Done,
                    file: Some("epicos/02-b.md".into())
                }]
            }
        );
        assert_eq!(
            parse(r#"{"type":"progress","id":"plano","chars":12}"#),
            Event::Progress { id: "plano".into(), chars: 12 }
        );
        assert_eq!(parse(r#"{"type":"cancelled"}"#), Event::Cancelled { dir: None });
    }

    #[test]
    fn finds_the_installed_engine() {
        let base = std::env::temp_dir().join(format!("foz-teste-{}", std::process::id()));
        let (exe, engine) = if cfg!(target_os = "macos") {
            ("MacOS/foz", "Resources/engine")
        } else if cfg!(windows) {
            ("foz.exe", "engine")
        } else {
            ("bin/foz", "lib/foz/engine")
        };
        assert_eq!(installed(&base.join(exe)), None);
        std::fs::create_dir_all(base.join(engine)).unwrap();
        std::fs::write(base.join(engine).join("foz.mjs"), "").unwrap();
        assert_eq!(installed(&base.join(exe)), Some(base.join(engine)));
        std::fs::remove_dir_all(base).unwrap();
    }

    /// Usa o CLI de verdade; a validação dos argumentos acontece antes de qualquer acesso à rede.
    #[test]
    fn reports_the_error_of_the_cli() {
        let engine = Engine::from_env();
        let args = ["convert", "p", "--max-chars", "x"].map(String::from);
        let error = smol::block_on(engine.run(&args, &Access::default(), None, |_| {})).err().unwrap();
        assert!(error.to_string().contains("--max-chars"), "{error}");
    }

    /// O servidor aceita o pedido e nunca responde: sem o cancelamento, o comando não terminaria.
    #[test]
    fn cancels_a_running_generation() {
        let dir = std::env::temp_dir().join(format!("foz-cancelar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = r#"{"schemaVersion":3,"exportedAt":"2026-12-25T00:00:00.000Z",
            "project":{"id":"p","title":"P","prompt":"x","language":"pt-BR","createdAt":"2026-12-25T00:00:00.000Z"},
            "generation":{"promptsVersion":"v2"},"status":{},"artifacts":[],"epics":[]}"#;
        std::fs::write(dir.join("projeto.deck.json"), state).unwrap();

        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/", server.local_addr().unwrap());
        let ai = Active { provider: crate::providers::find("ollama").unwrap(), url, model: "m".into() };
        let access = Access { ai: Some(ai), ..Default::default() };
        let args = ["redo".to_string(), dir.display().to_string(), "contexto".into()];
        let (ask, cancel) = smol::channel::bounded(1);
        let mut last = None;
        let outcome = smol::block_on(Engine::from_env().run(&args, &access, Some(&cancel), |event| {
            if matches!(&event, Event::Steps { steps, .. } if steps[0].status == StepStatus::Running) {
                let _ = ask.try_send(());
            }
            last = Some(event);
        }));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(outcome, Ok(Outcome::Finished)));
        assert!(matches!(last, Some(Event::Cancelled { dir: Some(_) })), "{last:?}");
    }

    #[test]
    fn lists_the_models_of_a_provider() {
        use std::io::{Read as _, Write as _};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/", server.local_addr().unwrap());
        let request = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 2048];
            let length = stream.read(&mut request).unwrap();
            let body = r#"{"data":[{"id":"m"}]}"#;
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                .unwrap();
            String::from_utf8_lossy(&request[..length]).to_lowercase()
        });
        let ai = Active { provider: crate::providers::find("custom").unwrap(), url, model: String::new() };
        let models = smol::block_on(Engine::from_env().models(ai, Some("k-123".into()))).unwrap();
        assert_eq!(models, [Model { id: "m".into(), name: "m".into() }]);
        let request = request.join().unwrap();
        assert!(request.starts_with("get /v1/models "), "{request}");
        assert!(request.contains("authorization: bearer k-123"), "{request}");
    }
}
