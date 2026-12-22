//! Preferências guardadas entre uma abertura e outra.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// Onde a pasta de cada projeto é criada.
    pub output: Option<PathBuf>,
}

/// Preferências e configuração da IA.
pub fn dir() -> Option<PathBuf> {
    // `STRATEEGIA_CONFIG` serve para testar sem mexer nas preferências reais.
    let dir = std::env::var_os("STRATEEGIA_CONFIG").map(PathBuf::from).or_else(dirs::config_dir)?;
    // O nome de antes do Foz, para não perder as preferências de quem já usava.
    Some(dir.join("strateegia-deliverables"))
}

fn file() -> Option<PathBuf> {
    Some(dir()?.join("settings.json"))
}

impl Settings {
    /// Uma pasta que não existe mais é esquecida, para o app pedir outra.
    pub fn load() -> Self {
        let mut settings: Self = file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        settings.output = settings.output.filter(|dir| dir.is_dir());
        settings
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(file) = file() else { return Ok(()) };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(std::fs::write(file, serde_json::to_string_pretty(self)?)?)
    }
}
