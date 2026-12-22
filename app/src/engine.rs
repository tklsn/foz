//! Conversa com o motor em Node (`src/cli.ts --json`) e com o processo de login.

use std::path::PathBuf;
use std::process::Stdio;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use smol::io::{AsyncBufReadExt, BufReader};
use smol::process::Command;
use smol::stream::StreamExt;

use crate::login;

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
    root: PathBuf,
    node: PathBuf,
}

impl Engine {
    /// `STRATEEGIA_HOME` e `STRATEEGIA_NODE` trocam a pasta do projeto e o executável do Node.
    pub fn from_env() -> Self {
        let root = std::env::var_os("STRATEEGIA_HOME")
            .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."), PathBuf::from);
        Self {
            root: root.canonicalize().unwrap_or(root),
            node: std::env::var_os("STRATEEGIA_NODE").map_or_else(|| "node".into(), PathBuf::from),
        }
    }

    /// Roda um comando do CLI. Largar o future encerra o processo.
    pub async fn run(&self, args: &[String], token: &str, mut on_event: impl FnMut(Event)) -> Result<Outcome> {
        let mut child = Command::new(&self.node)
            .args(["--env-file-if-exists=.env", "src/cli.ts", "--json"])
            .args(args)
            .current_dir(&self.root)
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

    /// Usa o CLI de verdade; a validação dos argumentos acontece antes de qualquer acesso à rede.
    #[test]
    fn reports_the_error_of_the_cli() {
        let engine = Engine::from_env();
        let args = ["convert", "p", "--max-chars", "x"].map(String::from);
        let error = smol::block_on(engine.run(&args, "t", |_| {})).err().unwrap();
        assert!(error.to_string().contains("--max-chars"), "{error}");
    }
}
