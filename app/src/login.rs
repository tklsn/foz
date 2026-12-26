//! Janela de login do Strateegia, no WebView do sistema (WKWebView, WebView2 ou WebKitGTK).
//!
//! Roda num processo próprio (`foz login`), porque o WebView e o GPUI têm cada um o seu
//! laço de eventos. Escreve só o token de acesso no stdout.

use std::io::Write;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::cookie::{Cookie, Expiration, time::OffsetDateTime};
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

pub const OK: i32 = 0;
pub const FAILED: i32 = 1;
pub const CANCELLED: i32 = 2;
/// Só com `--silent`: não há sessão salva.
pub const SIGNED_OUT: i32 = 3;

const APP: &str = "https://app.strateegia.digital/";
const LOAD_TIMEOUT: Duration = Duration::from_secs(25);
/// Quem decide se a sessão ainda vale é o Strateegia; isto só diz até quando guardá-la.
const KEEP_SESSION: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// A sessão fica em cookies HttpOnly. O app web marca `session` no localStorage quando o login termina
/// (inclusive com 2FA, Google ou Microsoft) e a renova por este endpoint, que devolve o token no corpo.
const SCRIPT: &str = r#"(() => {
  if (location.origin !== 'https://app.strateegia.digital' || window.top !== window) return
  const send = (message) => window.ipc.postMessage(JSON.stringify(message))
  let busy = false
  let failures = 0
  const check = async () => {
    if (busy) return
    if (localStorage.getItem('session') === null) return send({ type: 'signed_out' })
    busy = true
    try {
      const response = await fetch('https://api.strateegia.digital/users/v1/auth/refresh', {
        method: 'POST',
        credentials: 'include',
      })
      if (response.ok) return send({ type: 'token', token: (await response.json()).access_token })
      if (response.status >= 500) throw new Error(`HTTP ${response.status}`)
      localStorage.removeItem('session')
      location.replace('/signin')
    } catch (error) {
      if (++failures >= 5) send({ type: 'failed', message: String(error.message || error) })
    }
    busy = false
  }
  check()
  setInterval(check, 500)
})()"#;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Message {
    SignedOut,
    Token {
        token: String,
    },
    Failed {
        message: String,
    },
    #[serde(skip)]
    Loaded {
        host: String,
    },
}

/// Só páginas do próprio Strateegia podem entregar um token.
fn parse_message(page: &str, body: &str) -> Option<Message> {
    page.starts_with(APP).then(|| serde_json::from_str(body).ok())?
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or_default().to_string()
}

fn data_dir() -> Option<std::path::PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("strateegia-deliverables"))
}

/// O cookie com validade, se for um temporário do Strateegia; os do Google e da Microsoft ficam como estão.
fn kept(mut cookie: Cookie<'static>, until: OffsetDateTime) -> Option<Cookie<'static>> {
    let domain = cookie.domain()?.trim_start_matches('.');
    let ours = domain == "strateegia.digital" || domain.ends_with(".strateegia.digital");
    if !ours || cookie.expires_datetime().is_some() || cookie.max_age().is_some() {
        return None;
    }
    // Vale para todos os subdomínios, inclusive o da API, só com um ponto na frente. A leitura do cookie tira um
    // ponto, e regravá-lo sem ele o prenderia ao domínio principal: por isso são dois.
    if domain == "strateegia.digital" {
        cookie.set_domain("..strateegia.digital");
    }
    cookie.set_expires(Expiration::DateTime(until));
    Some(cookie)
}

/// Sem “manter conectado”, os cookies da sessão são temporários e somem com este processo: o app pediria login a
/// cada abertura. *Sair da conta* os apaga.
fn keep_session(webview: &WebView) -> wry::Result<()> {
    let until = OffsetDateTime::now_utc() + KEEP_SESSION;
    for cookie in webview.cookies()?.into_iter().filter_map(|cookie| kept(cookie, until)) {
        webview.set_cookie(&cookie)?;
    }
    Ok(())
}

pub enum Mode {
    /// Usa a sessão salva ou abre a janela.
    Interactive,
    /// Só a sessão salva.
    Silent,
    Logout,
}

pub fn run(mode: Mode) -> anyhow::Result<()> {
    let mut event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = &mut event_loop;

    let window = WindowBuilder::new()
        .with_title("Entrar no Strateegia")
        .with_inner_size(LogicalSize::new(480.0, 760.0))
        .with_visible(false)
        .build(&event_loop)?;

    let mut context = WebContext::new(data_dir());
    let messages = event_loop.create_proxy();
    let loads = event_loop.create_proxy();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_ipc_handler(move |request| {
            if let Some(message) = parse_message(&request.uri().to_string(), request.body()) {
                let _ = messages.send_event(message);
            }
        })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = loads.send_event(Message::Loaded { host: host_of(&url) });
            }
        })
        // Termos e privacidade abrem no navegador.
        .with_new_window_req_handler(|url, _| {
            if url.starts_with("https://") {
                let _ = open::that_detached(url);
            }
            NewWindowResponse::Deny
        });
    let logout = matches!(mode, Mode::Logout);
    let builder = if logout {
        builder.with_html("<!DOCTYPE html>")
    } else {
        builder.with_initialization_script(SCRIPT).with_url(format!("{APP}signin"))
    };

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("a janela tem um vbox"))?
    };

    #[cfg(target_os = "macos")]
    let _menu = edit_menu()?;

    if logout {
        webview.clear_all_browsing_data()?;
    }

    let started = Instant::now();
    let mut shown = false;
    event_loop.run(move |event, target, flow| {
        let _ = target;
        let mut finish = |code| *flow = ControlFlow::ExitWithCode(code);
        match event {
            Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. }) => {
                if logout {
                    // A limpeza é assíncrona: espera os cookies sumirem.
                    let empty = webview.cookies().is_ok_and(|cookies| cookies.is_empty());
                    if started.elapsed() > Duration::from_millis(700) && empty {
                        return finish(OK);
                    }
                    if started.elapsed() > Duration::from_secs(8) {
                        eprintln!("a sessão não foi apagada a tempo");
                        return finish(FAILED);
                    }
                    *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(200));
                } else if shown {
                    *flow = ControlFlow::Wait;
                } else if started.elapsed() >= LOAD_TIMEOUT {
                    eprintln!("o Strateegia não respondeu; confira a sua conexão");
                    finish(FAILED);
                } else {
                    *flow = ControlFlow::WaitUntil(started + LOAD_TIMEOUT);
                }
            }
            Event::UserEvent(Message::Token { token }) => {
                // Sem isto o login ainda vale para agora.
                if keep_session(&webview).is_err() {
                    eprintln!("a sessão não foi guardada para a próxima vez");
                }
                let mut out = std::io::stdout();
                let written = out.write_all(token.as_bytes()).and_then(|()| out.flush());
                finish(if written.is_ok() { OK } else { FAILED });
            }
            Event::UserEvent(Message::Failed { message }) => {
                eprintln!("{message}");
                finish(FAILED);
            }
            Event::UserEvent(Message::SignedOut) if matches!(mode, Mode::Silent) => finish(SIGNED_OUT),
            Event::UserEvent(Message::SignedOut) if !shown => {
                shown = true;
                *flow = ControlFlow::Wait;
                #[cfg(target_os = "macos")]
                {
                    use tao::platform::macos::{ActivationPolicy, EventLoopWindowTargetExtMacOS};
                    target.set_activation_policy_at_runtime(ActivationPolicy::Regular);
                }
                window.set_visible(true);
                window.set_focus();
            }
            // Mostra em que site a senha está sendo digitada.
            Event::UserEvent(Message::Loaded { host }) if !host.is_empty() => {
                window.set_title(&format!("Entrar no Strateegia — {host}"));
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => finish(CANCELLED),
            _ => {}
        }
    })
}

/// No macOS, ⌘V só funciona nos campos se existir um menu Editar.
#[cfg(target_os = "macos")]
fn edit_menu() -> anyhow::Result<muda::Menu> {
    use muda::{Menu, PredefinedMenuItem as Item, Submenu};
    let menu = Menu::new();
    menu.append(&Submenu::with_items("Strateegia", true, &[&Item::quit(Some("Cancelar login"))])?)?;
    menu.append(&Submenu::with_items(
        "Editar",
        true,
        &[
            &Item::undo(Some("Desfazer")),
            &Item::redo(Some("Refazer")),
            &Item::separator(),
            &Item::cut(Some("Recortar")),
            &Item::copy(Some("Copiar")),
            &Item::paste(Some("Colar")),
            &Item::select_all(Some("Selecionar tudo")),
        ],
    )?)?;
    menu.append(&Submenu::with_items("Janela", true, &[&Item::close_window(Some("Fechar"))])?)?;
    menu.init_for_nsapp();
    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_tokens_only_from_strateegia() {
        let body = r#"{"type":"token","token":"t"}"#;
        assert!(matches!(
            parse_message("https://app.strateegia.digital/signin", body),
            Some(Message::Token { token }) if token == "t"
        ));
        for page in ["https://accounts.google.com/", "https://app.strateegia.digital.evil.com/", "about:blank"] {
            assert!(parse_message(page, body).is_none(), "{page}");
        }
        assert!(parse_message(APP, "lixo").is_none());
    }

    #[test]
    fn keeps_only_temporary_cookies_of_strateegia() {
        let until = OffsetDateTime::UNIX_EPOCH + KEEP_SESSION;
        let kept = |text: &str| kept(Cookie::parse(text.to_string()).unwrap(), until);
        let cookie = kept("s=1; Domain=api.strateegia.digital; Path=/; HttpOnly; Secure").unwrap();
        assert_eq!(cookie.expires_datetime(), Some(until));
        assert_eq!((cookie.http_only(), cookie.secure(), cookie.path()), (Some(true), Some(true), Some("/")));
        // É assim que o WebView recebe o domínio.
        assert_eq!(cookie.domain(), Some("api.strateegia.digital"));
        assert_eq!(kept("s=1; Domain=.strateegia.digital").unwrap().domain(), Some(".strateegia.digital"));
        for other in [
            "s=1",
            "s=1; Domain=accounts.google.com",
            "s=1; Domain=notstrateegia.digital",
            "s=1; Domain=strateegia.digital; Max-Age=60",
        ] {
            assert!(kept(other).is_none(), "{other}");
        }
    }

    #[test]
    fn extracts_the_host() {
        assert_eq!(host_of("https://login.microsoftonline.com/x?y=https://z"), "login.microsoftonline.com");
        assert_eq!(host_of("about:blank"), "about:blank");
    }
}
