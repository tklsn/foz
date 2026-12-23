//! Preferências guardadas entre uma abertura e outra. As chaves de API não entram aqui: ver `keys`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::providers::{self, Provider};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// Onde a pasta de cada projeto é criada.
    pub output: Option<PathBuf>,
    /// Endereço da SofIA; `SOFIA_URL`, no ambiente, vale mais. Ainda sem tela: edite o arquivo.
    pub sofia: Option<String>,
    /// Id do provedor usado para gerar.
    pub provider: Option<String>,
    pub providers: BTreeMap<String, ProviderSettings>,
    /// Chaves já lidas do cofre ou que ele não pôde guardar. Nunca vão para o arquivo.
    #[serde(skip)]
    pub session_keys: HashMap<String, String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct ProviderSettings {
    /// `None` usa a URL padrão do provedor.
    pub url: Option<String>,
    pub model: String,
    /// Fim da chave que está no cofre do sistema; `None` se não há chave lá.
    pub key_hint: Option<String>,
}

/// O provedor em uso, com tudo o que a geração precisa, menos a chave.
#[derive(Clone)]
pub struct Active {
    pub provider: &'static Provider,
    pub url: String,
    pub model: String,
}

fn dir() -> Option<PathBuf> {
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

    pub fn has_key(&self, provider: &Provider) -> bool {
        self.session_keys.contains_key(provider.id)
            || self.providers.get(provider.id).is_some_and(|saved| saved.key_hint.is_some())
    }

    pub fn sofia_url(&self) -> Option<String> {
        let env = std::env::var("SOFIA_URL").ok().filter(|url| !url.trim().is_empty());
        web_url(env.as_deref().or(self.sofia.as_deref())?)
    }

    /// `None` enquanto falta escolher o provedor, o modelo ou a chave.
    pub fn active(&self) -> Option<Active> {
        let provider = providers::find(self.provider.as_deref()?)?;
        let saved = self.providers.get(provider.id)?;
        let url = saved.url.clone().unwrap_or_else(|| provider.url.into());
        let ready = !saved.model.is_empty() && !url.is_empty() && (!provider.needs_key() || self.has_key(provider));
        ready.then(|| Active { provider, url, model: saved.model.clone() })
    }
}

/// Só http e https, sem a barra do fim.
fn web_url(value: &str) -> Option<String> {
    let url = value.trim().trim_end_matches('/');
    let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    (!host.is_empty()).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn using(id: &str, saved: ProviderSettings) -> Settings {
        Settings { provider: Some(id.into()), providers: [(id.into(), saved)].into(), ..Default::default() }
    }

    #[test]
    fn is_active_only_when_complete() {
        let model = || ProviderSettings { model: "m".into(), ..Default::default() };
        assert!(Settings::default().active().is_none());
        assert_eq!(using("ollama", model()).active().unwrap().url, "http://localhost:11434/v1/");
        assert!(using("ollama", ProviderSettings::default()).active().is_none());
        assert!(using("custom", model()).active().is_none());
        assert!(using("não existe", model()).active().is_none());

        let mut openai = using("openai", model());
        assert!(openai.active().is_none());
        openai.session_keys.insert("openai".into(), "k".into());
        assert!(openai.active().is_some());
    }

    #[test]
    fn accepts_only_web_addresses() {
        assert_eq!(web_url(" https://a.b/ ").unwrap(), "https://a.b");
        assert_eq!(web_url("http://localhost:3000").unwrap(), "http://localhost:3000");
        for url in ["", "https://", "file:///x", "a.b"] {
            assert_eq!(web_url(url), None, "{url}");
        }
    }

    #[test]
    fn never_writes_keys_to_the_file() {
        let mut settings = using("openai", ProviderSettings::default());
        settings.session_keys.insert("openai".into(), "segredo".into());
        assert!(!serde_json::to_string(&settings).unwrap().contains("segredo"));
    }

    #[test]
    fn reads_the_file_of_older_versions() {
        let settings: Settings = serde_json::from_str(r#"{"output":"/x"}"#).unwrap();
        assert_eq!(settings.output, Some("/x".into()));
    }
}
