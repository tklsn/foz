<img src="brand/foz-icon.svg" width="96" alt="">

# Foz

**Das discussões às entregas.** O Foz converte um projeto do [Strateegia](https://strateegia.digital) em entregáveis, usando o motor de geração do **Sofia** e do **D.E.C.K** ([`@tklsn/generation-core`](https://github.com/tklsn/generation-core)).

```
projeto do Strateegia → briefing → contexto → requisitos → plano → escopo → arquitetura → épicos (histórias + BDD)
```

## Instalar

Requer Node 22.18+ e pnpm. Os pacotes `@tklsn/*` são privados: coloque um token do GitHub com `read:packages` no seu `~/.npmrc` (não no do projeto):

```
//npm.pkg.github.com/:_authToken=<seu token>
```

```bash
pnpm install
cp .env.example .env   # escolha o modelo; a chave pode vir do shell (ex.: OPENAI_API_KEY)
```

## Usar

```bash
pnpm start list                              # ids dos seus projetos
pnpm start convert <id> --briefing-only      # confere o que será enviado à IA
pnpm start convert <id>                      # gera os entregáveis
pnpm start import <arquivo>                  # grava os entregáveis de um projeto já exportado
```

`pnpm start --help` mostra todas as opções. Se a geração for interrompida ou algum artefato falhar, rode o mesmo comando: ela continua de onde parou. Se o projeto mudou no Strateegia, use `--fresh` para gerar tudo de novo.

O `import` lê um projeto exportado do D.E.C.K, da SofIA ou do Castor e grava os mesmos arquivos, sem usar a IA nem o Strateegia. Se a pasta já tiver um projeto, ele para sem mudar nada: use `--fresh` para substituir ou `--out <pasta>` para gravar em outra.

## App

```bash
pnpm app
```

Abre uma janela para entrar no Strateegia, escolher o projeto, os mapas e a pasta onde salvar, e gerar os entregáveis, com o progresso na tela. A pasta escolhida é lembrada, e cada projeto ganha uma subpasta própria. É feito em Rust com [GPUI](https://gpui.rs) e usa o CLI em Node por trás.

*Importar arquivo*, na barra lateral, faz o mesmo que o comando `import`. Como o resto do app, ele aparece depois de entrar no Strateegia. Na primeira vez, sem uma pasta de saída, o botão pede a pasta; clique de novo para escolher o arquivo.

Quando os entregáveis ficam prontos, além de *Abrir pasta*:

- **Abrir no D.E.C.K** abre o projeto no D.E.C.K instalado, que precisa ser de uma versão que aceite endereços `deck://import`.
- **Abrir na SofIA** abre a SofIA no navegador e a pasta do projeto: em *Importar projeto*, escolha o `projeto.deck.json`. Nada do projeto vai no endereço. O botão só aparece com `SOFIA_URL` no ambiente ou `"sofia"` nas preferências do app (`strateegia-deliverables/settings.json`, na pasta de configuração do sistema), por exemplo `http://localhost:3000`.

Os dois não aparecem depois de *Só o briefing*, que não gera o `projeto.deck.json`.

Em *Provedores de IA*, escolha onde gerar (Ollama, LM Studio e outros no seu computador; OpenAI, Anthropic, Gemini, OpenRouter e outros na nuvem; ou qualquer endpoint compatível com a OpenAI), teste a conexão e escolha o modelo. A chave fica no cofre de senhas do sistema; sem um cofre, vale até fechar o app. O app não usa o `.env`, que é só dos comandos do terminal.

Requer o [Rust](https://rustup.rs) estável atualizado (`rustup update`). A primeira compilação leva alguns minutos.

| Sistema | Também precisa de |
| --- | --- |
| macOS | `xcode-select --install` |
| Windows | Visual Studio Build Tools (C++); o WebView2 já vem no Windows 11 |
| Linux | WebKitGTK 4.1 e as [dependências do GPUI](https://gpui.rs/docs/installation/#system-dependencies) |

### Instaladores

O app instalado leva junto o motor e o Node: quem usa não precisa do Node, do Rust nem deste repositório.

| Sistema | Arquivo |
| --- | --- |
| Windows (x64) | `.exe`, instala só para o usuário |
| macOS (Apple Silicon) | `.dmg` |
| Ubuntu 24.04+ e Debian 13+ (x64) | `.deb` |
| Outras distribuições Linux (x64) | `.AppImage`, com WebKitGTK 4.1 e glibc 2.39 ou mais nova no sistema |

Para gerar o instalador do sistema em que você está, use o Node oficial de [nodejs.org](https://nodejs.org), que é copiado para dentro do app:

```bash
cargo install cargo-packager --locked
pnpm app:package                       # em app/dist/instaladores/
pnpm app:appimage                      # no Linux, depois do .deb
```

O workflow *Instaladores* gera todos. Rodado à mão, ele só os guarda como artefatos; uma tag `v*`, igual à versão em `app/Cargo.toml`, também publica um release. Criar o release pela página do GitHub dá no mesmo: os instaladores são anexados a ele quando ficam prontos.

Os instaladores não são assinados com certificado. No macOS, se a abertura for bloqueada, libere em *Ajustes do Sistema → Privacidade e Segurança*. No Windows, o SmartScreen pede para confirmar em *Mais informações → Executar assim mesmo*.

### Login no Strateegia

O login abre a página do Strateegia no WebView do sistema, com e-mail e senha, verificação em duas etapas, Google ou Microsoft. O Google pode recusar o login dentro de um WebView. A sessão fica salva nos cookies dessa janela; para sair ou trocar de conta, use *Sair* no app ou `pnpm start logout`.

Os comandos do terminal usam a mesma janela e a mesma sessão, depois de `pnpm app:build`. Sem o app ou em automações, preencha `STRATEEGIA_TOKEN`, ou `STRATEEGIA_EMAIL` e `STRATEEGIA_PASSWORD`, no `.env`; quando preenchidos, os comandos do terminal os usam no lugar da janela.

## O que é gerado

No terminal, a pasta padrão é `entregaveis/`; use `--base <pasta>` para trocar.

```
entregaveis/<projeto>/
  README.md             índice
  00-briefing.md        discussões do Strateegia, como foram enviadas à IA
  01-contexto.md … 05-arquitetura.md
  epicos/01-….md        um arquivo por épico, com histórias de usuário e cenários BDD
  decisoes.md           decisões, premissas e riscos, se o projeto importado tiver
  projeto.deck.json     o projeto completo, para abrir no D.E.C.K ou no Sofia
```

- **D.E.C.K:** use *Abrir no D.E.C.K* no app ou, no D.E.C.K, *Importar projeto* e escolha o `projeto.deck.json`.
- **SofIA:** em *Criar projeto*, use *Importar projeto* e escolha o `projeto.deck.json`. O botão chega à SofIA junto desta mudança e ainda não foi publicado.

## O que é lido do Strateegia

Pontos visíveis dos mapas: divergência, convergência, ensaio, conversação, status, monitoramento e informes. Um ponto que não puder ser lido gera um aviso e o resto continua.

O briefing inclui todas as contribuições. Se ele não couber no modelo, use `--map` para escolher mapas ou `--max-chars <n>` para limitar o tamanho: ficam as contribuições com mais apoios de cada pergunta, e o total omitido é informado.

Com provedor remoto, até 4 passos de épicos (cenários BDD e histórias) são gerados ao mesmo tempo. Com servidor local, um por vez.

## Privacidade

O texto das discussões é enviado ao provedor de IA escolhido. O nome de quem escreveu não é incluído, mas nomes citados dentro dos textos são. Para não enviar nada para fora, use um modelo local (Ollama ou LM Studio, por exemplo).

## Desenvolver

```bash
pnpm test && pnpm typecheck && pnpm lint && pnpm fmt:check
cd app && cargo test && cargo clippy --all-targets && cargo fmt --check
```

| Arquivo | O que faz |
| --- | --- |
| `src/strateegia.ts` | login e leitura do projeto |
| `src/login.ts` | pede o token à janela de login do app |
| `app/src/ui/` | telas do app, um componente por arquivo; `workspace.rs` liga todas |
| `app/src/engine.rs` | roda o CLI com `--json` e lê os eventos |
| `app/src/settings.rs` | preferências salvas (pasta de saída, provedor e modelo) |
| `app/src/keys.rs` | chaves de API no cofre do sistema |
| `app/src/providers.rs`, `src/providers.ts` | provedores de IA, na tela e no motor |
| `scripts/prepare-engine.mjs` | monta o motor que vai no instalador |
| `brand/` | logo, cores e uso da marca |
| `app/src/login.rs` | janela de login (WebView do sistema) |
| `src/briefing.ts` | conteúdo do projeto → texto para a IA |
| `src/generate.ts` | roda ou continua o pipeline |
| `src/deliverables.ts` | grava Markdown e `.deck.json` |
