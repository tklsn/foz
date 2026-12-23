//! Conversa com o motor em Node (`src/cli.ts --json`) e com o processo de login.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use smol::io::{AsyncBufReadExt, BufReader};
use smol::process::Command;
use smol::stream::StreamExt;

use crate::{login, settings};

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
    pub name: String,
    pub status: StepStatus,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Projects { projects: Vec<Project> },
    Maps { maps: Vec<Map> },
    Steps { steps: Vec<Step> },
    Log { message: String },
    Warning { message: String },
    Done { dir: PathBuf },
    Error { message: String, expired: bool },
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
    /// Modelo e chave da IA.
    config: PathBuf,
}

const CONFIG_TEMPLATE: &str = include_str!("../assets/configuracao.txt");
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
        match (bundled, settings::dir()) {
            (Some(engine), Some(config)) => Self {
                node: node.unwrap_or_else(|| engine.join(NODE)),
                script: engine.join("foz.mjs"),
                config: config.join("configuracao.txt"),
            },
            _ => {
                let root = home.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
                let root = root.canonicalize().unwrap_or(root);
                Self {
                    node: node.unwrap_or_else(|| "node".into()),
                    script: root.join("src").join("cli.ts"),
                    config: root.join(".env"),
                }
            }
        }
    }

    /// O arquivo de configuração da IA, criado na primeira vez.
    pub fn config(&self) -> Result<&Path> {
        if !self.config.exists() {
            if let Some(dir) = self.config.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            // Guarda uma chave: só o dono pode ler.
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(&self.config)?.write_all(CONFIG_TEMPLATE.as_bytes())?;
        }
        Ok(&self.config)
    }

    /// Endereço da SofIA, em `SOFIA_URL`, no ambiente ou no arquivo de configuração.
    pub fn sofia_url(&self) -> Option<String> {
        let value = std::env::var("SOFIA_URL").ok().filter(|value| !value.trim().is_empty());
        web_url(&value.or_else(|| config_value(&std::fs::read_to_string(&self.config).ok()?, "SOFIA_URL"))?)
    }

    /// Roda um comando do CLI. Largar o future encerra o processo.
    pub async fn run(&self, args: &[String], token: &str, mut on_event: impl FnMut(Event)) -> Result<Outcome> {
        let mut env_file = OsString::from("--env-file-if-exists=");
        env_file.push(&self.config);
        let mut command = Command::new(&self.node);
        // Sem isto, o Node abre uma janela de console.
        #[cfg(windows)]
        smol::process::windows::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command
            .arg(env_file)
            .arg(&self.script)
            .arg("--json")
            .args(args)
            // Pelo ambiente, e não por argumento, que outros processos podem ler.
            .env("STRATEEGIA_TOKEN", token)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Não foi possível iniciar o Node ({})", self.node.display()))?;

        let mut lines = BufReader::new(child.stdout.take().context("sem stdout")?).lines();
        let mut failure = None;
        while let Some(line) = lines.next().await {
            match serde_json::from_str(&line?) {
                Ok(Event::Error { expired: true, .. }) => failure = Some(Ok(Outcome::Expired)),
                Ok(Event::Error { message, .. }) => failure = Some(Err(anyhow::anyhow!(message))),
                Ok(event) => on_event(event),
                // Texto solto de alguma dependência.
                Err(_) => {}
            }
        }
        let status = child.status().await?;
        match failure {
            Some(outcome) => outcome,
            None if status.success() => Ok(Outcome::Finished),
            None => bail!("O motor parou sem explicar o motivo ({status})."),
        }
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

/// O valor de uma linha `NOME=valor`, sem aspas nem comentário; a última vale, como no Node.
fn config_value(text: &str, name: &str) -> Option<String> {
    let value = text.lines().rev().find_map(|line| line.trim().strip_prefix(name)?.trim_start().strip_prefix('='))?;
    Some(value.split('#').next()?.trim().trim_matches(['"', '\'']).to_string())
}

/// Só http e https, sem a barra do fim.
fn web_url(value: &str) -> Option<String> {
    let url = value.trim().trim_end_matches('/');
    let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    (!host.is_empty()).then(|| url.to_string())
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

    #[test]
    fn creates_the_config_once() {
        let dir = std::env::temp_dir().join(format!("foz-config-{}", std::process::id()));
        let engine = Engine { node: "node".into(), script: "".into(), config: dir.join("configuracao.txt") };
        std::fs::write(engine.config().unwrap(), "minha").unwrap();
        assert_eq!(std::fs::read_to_string(engine.config().unwrap()).unwrap(), "minha");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_the_sofia_address() {
        let read = |text: &str| web_url(&config_value(text, "SOFIA_URL")?);
        assert_eq!(read("AI_MODEL=x\nSOFIA_URL = \"https://a.b/\" # nota\n").unwrap(), "https://a.b");
        assert_eq!(read("SOFIA_URL=http://localhost:3000").unwrap(), "http://localhost:3000");
        for text in ["", "# SOFIA_URL=https://a.b", "SOFIA_URL=", "SOFIA_URL=https://", "SOFIA_URL=file:///x"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    /// Usa o CLI de verdade; a validação dos argumentos acontece antes de qualquer acesso à rede.
    #[test]
    fn reports_the_error_of_the_cli() {
        let engine = Engine::from_env();
        let args = ["convert", "p", "--max-chars", "x"].map(String::from);
        let error = smol::block_on(engine.run(&args, "t", |_| {})).err().unwrap();
        assert!(error.to_string().contains("--max-chars"), "{error}");
    }
}
