//! Chaves de API no cofre do sistema (Keychain, Gerenciador de Credenciais ou Secret Service).

use anyhow::{Context as _, Result};
use gpui_kit::{AsyncApp, Entity};

use crate::providers::Provider;
use crate::settings::Settings;

fn entry(provider: &Provider) -> String {
    format!("foz://provedores/{}", provider.id)
}

/// Os últimos caracteres, para reconhecer a chave; nada se ela for curta demais para isso ser seguro.
fn hint(key: &str) -> String {
    let length = key.chars().count();
    if length < 12 { String::new() } else { key.chars().skip(length - 4).collect() }
}

/// Guarda a chave. `false` se o sistema não tem cofre: ela vale só até fechar o app.
pub async fn save(settings: &Entity<Settings>, provider: &Provider, key: String, cx: &mut AsyncApp) -> bool {
    let write = cx.update(|cx| cx.write_credentials(&entry(provider), provider.id, key.as_bytes()));
    let stored = write.await.is_ok();
    settings.update(cx, |settings, _| {
        let saved = settings.providers.entry(provider.id.into()).or_default();
        saved.key_hint = stored.then(|| hint(&key));
        settings.session_keys.insert(provider.id.into(), key);
    });
    stored
}

pub async fn load(settings: &Entity<Settings>, provider: &Provider, cx: &mut AsyncApp) -> Result<Option<String>> {
    let (known, stored) = settings.read_with(cx, |settings, _| {
        let saved = settings.providers.get(provider.id);
        (settings.session_keys.get(provider.id).cloned(), saved.is_some_and(|saved| saved.key_hint.is_some()))
    });
    if known.is_some() || !stored {
        return Ok(known);
    }
    let read = cx.update(|cx| cx.read_credentials(&entry(provider)));
    let (_, key) = read
        .await
        .context("Não foi possível ler a chave de API no cofre do sistema")?
        .context("A chave de API não está mais no cofre do sistema. Informe de novo em Provedores de IA.")?;
    let key = String::from_utf8(key)?;
    settings.update(cx, |settings, _| settings.session_keys.insert(provider.id.into(), key.clone()));
    Ok(Some(key))
}

pub async fn remove(settings: &Entity<Settings>, provider: &Provider, cx: &mut AsyncApp) -> Result<()> {
    let stored = settings
        .read_with(cx, |settings, _| settings.providers.get(provider.id).is_some_and(|saved| saved.key_hint.is_some()));
    if stored {
        let delete = cx.update(|cx| cx.delete_credentials(&entry(provider)));
        delete.await.context("Não foi possível remover a chave do cofre do sistema")?;
    }
    settings.update(cx, |settings, _| {
        settings.session_keys.remove(provider.id);
        if let Some(saved) = settings.providers.get_mut(provider.id) {
            saved.key_hint = None;
        }
        settings.save()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_only_long_keys() {
        assert_eq!(hint("sk-proj-1234567890"), "7890");
        assert_eq!(hint("curta"), "");
    }
}
