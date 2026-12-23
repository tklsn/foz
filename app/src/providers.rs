//! Provedores de IA que a tela oferece. Os ids e as URLs são os do motor (`src/providers.ts`).

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Vazia quando só o usuário sabe.
    pub url: &'static str,
    pub kind: Kind,
    /// Formato da chave, para reconhecer se colou a certa.
    pub key_example: &'static str,
    /// Aparece sem precisar de "Mostrar todos".
    pub featured: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Roda no computador: pede só a URL.
    Local,
    /// Pede só a chave.
    Cloud,
    /// Pede a URL e aceita uma chave.
    Custom,
}

impl Provider {
    pub fn needs_key(&self) -> bool {
        self.kind == Kind::Cloud
    }

    pub fn accepts_key(&self) -> bool {
        self.kind != Kind::Local
    }

    pub fn accepts_url(&self) -> bool {
        self.kind != Kind::Cloud
    }
}

pub fn find(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

const fn local(
    id: &'static str,
    name: &'static str,
    url: &'static str,
    description: &'static str,
    featured: bool,
) -> Provider {
    Provider { id, name, description, url, kind: Kind::Local, key_example: "", featured }
}

const fn cloud(
    id: &'static str,
    name: &'static str,
    url: &'static str,
    key_example: &'static str,
    description: &'static str,
    featured: bool,
) -> Provider {
    Provider { id, name, description, url, kind: Kind::Cloud, key_example, featured }
}

pub static PROVIDERS: &[Provider] = &[
    local("ollama", "Ollama", "http://localhost:11434/v1/", "Modelos rodando no Ollama.", true),
    local("lmstudio", "LM Studio", "http://localhost:1234/v1/", "Servidor local do LM Studio.", true),
    local("llamacpp", "llama.cpp", "http://localhost:8080/v1/", "llama-server do llama.cpp.", false),
    local("jan", "Jan", "http://localhost:1337/v1/", "Servidor local do Jan.", false),
    local("vllm", "vLLM", "http://localhost:8000/v1/", "Servidor do vLLM, na sua máquina ou na rede.", false),
    cloud("openai", "OpenAI", "https://api.openai.com/v1/", "sk-proj-...", "Modelos GPT da OpenAI.", true),
    cloud(
        "anthropic",
        "Anthropic",
        "https://api.anthropic.com/v1/",
        "sk-ant-api03-...",
        "Modelos Claude da Anthropic.",
        true,
    ),
    cloud(
        "gemini",
        "Google Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai/",
        "AIza...",
        "Modelos Gemini do Google AI Studio.",
        true,
    ),
    cloud(
        "openrouter",
        "OpenRouter",
        "https://openrouter.ai/api/v1/",
        "sk-or-v1-...",
        "Centenas de modelos de vários fornecedores com uma chave só.",
        true,
    ),
    cloud("groq", "Groq", "https://api.groq.com/openai/v1/", "gsk_...", "Modelos abertos com inferência rápida.", true),
    cloud(
        "opencode",
        "OpenCode Zen",
        "https://opencode.ai/zen/v1/",
        "sk-...",
        "Modelos abertos do OpenCode Zen que usam Chat Completions (GLM, Kimi, Qwen).",
        false,
    ),
    cloud("deepseek", "DeepSeek", "https://api.deepseek.com/v1/", "sk-...", "Modelos DeepSeek.", false),
    cloud("mistral", "Mistral", "https://api.mistral.ai/v1/", "", "Modelos da Mistral AI.", false),
    cloud("xai", "xAI", "https://api.x.ai/v1/", "xai-...", "Modelos Grok da xAI.", false),
    Provider {
        id: "custom",
        name: "Endpoint compatível",
        description: "Qualquer API compatível com a da OpenAI (Together, Fireworks, Azure OpenAI, LocalAI...).",
        url: "",
        kind: Kind::Custom,
        key_example: "",
        featured: true,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_engine() {
        let engine = include_str!("../../src/providers.ts");
        for provider in PROVIDERS {
            assert!(engine.contains(&format!("  {}: {{", provider.id)), "{} não existe no motor", provider.id);
            assert!(engine.contains(&format!("'{}'", provider.url)), "a URL de {} é outra no motor", provider.id);
        }
    }
}
