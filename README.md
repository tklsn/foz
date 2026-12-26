<img src="brand/foz-icon.svg" width="96" alt="">

# Foz

**Das discussões às entregas.** O Foz converte um projeto do [Strateegia](https://strateegia.digital) em entregáveis, com o provedor de IA que você escolher, inclusive no seu computador. A geração usa o [`@tklsn/generation-core`](https://github.com/tklsn/generation-core), o mesmo motor do [D.E.C.K](https://github.com/tklsn/deck).

```
projeto do Strateegia → briefing → contexto → personas → requisitos → plano → escopo → arquitetura
                      → épicos (BDD + histórias) → roadmap → decisões, premissas e riscos
```

**In English:** Foz turns the discussions of a Strateegia project into software project documents (brief, requirements, plan, scope, architecture, epics, user stories and BDD scenarios), using the AI provider you choose. The app and its documentation are in Brazilian Portuguese.

Só quer usar? Baixe o instalador na [página de releases](https://github.com/tklsn/foz/releases/latest) e veja [Instaladores](#instaladores). Para rodar a partir do código, siga abaixo.

## Instalar

Requer Node 22.18+ e pnpm. Os pacotes `@tklsn/*` ficam no GitHub Packages, que pede um token até para pacotes públicos. Crie um [token clássico](https://github.com/settings/tokens) com `read:packages` e coloque-o no seu `~/.npmrc` (não no do projeto):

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
pnpm start redo <pasta> <etapa>              # gera de novo uma etapa, ex.: roadmap ou historias:2
pnpm start import <arquivo>                  # grava os entregáveis de um projeto já exportado
```

`pnpm start --help` mostra todas as opções. Se a geração for interrompida ou algum artefato falhar, rode o mesmo comando: ela continua de onde parou. Se o projeto mudou no Strateegia, use `--fresh` para gerar tudo de novo.

Ctrl+C cancela a geração e guarda o que ficou pronto; um segundo Ctrl+C encerra na hora.

O `redo` usa a geração salva na pasta, sem ler o Strateegia. Refazer uma etapa de projeto apaga também **todas as seguintes**, inclusive os épicos; refazer `cenarios:<n>` ou `historias:<n>` mexe só naquele épico. O roadmap não é refeito junto com as histórias: peça-o depois, se precisar. Se a etapa pedida não ficar pronta (IA fora do ar ou cancelamento), tudo volta a ser como era; se ficar, a geração anterior continua em `projeto.anterior.deck.json`.

O `import` lê um projeto exportado do D.E.C.K, da SofIA ou do Castor e grava os mesmos arquivos, sem usar a IA nem o Strateegia. Se a pasta já tiver um projeto, ele para sem mudar nada: use `--fresh` para substituir ou `--out <pasta>` para gravar em outra.

## App

```bash
pnpm app
```

Abre uma janela para entrar no Strateegia, escolher o projeto, os mapas e a pasta onde salvar, e gerar os entregáveis, com o progresso na tela. A pasta escolhida é lembrada, e cada projeto ganha uma subpasta própria. É feito em Rust com [GPUI](https://gpui.rs) e usa o CLI em Node por trás.

Durante a geração, cada etapa mostra quanto já escreveu, e *Cancelar* salva o que ficou pronto. *Refazer*, ao lado de uma etapa pronta, faz o mesmo que o comando `redo` e avisa antes o que será apagado.

Os entregáveis podem ser lidos no próprio app: clicar em uma etapa pronta abre o documento dela, até durante a geração, com a lista dos outros ao lado, e *Ler tudo* abre o índice. É só leitura; para editar, use *Abrir arquivo*.

*Importar arquivo*, na barra lateral, faz o mesmo que o comando `import`. Como o resto do app, ele aparece depois de entrar no Strateegia. Na primeira vez, sem uma pasta de saída, o botão pede a pasta; clique de novo para escolher o arquivo.

Quando os entregáveis ficam prontos, além de *Abrir pasta*:

- **Abrir no D.E.C.K** abre o projeto no D.E.C.K instalado, que precisa ser a versão 2.3.1 ou mais nova.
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

O workflow *Instaladores* gera todos. Rodado à mão, ele só os guarda como artefatos; uma tag `v*`, criada pelo `pnpm release`, também publica um release (veja o [CONTRIBUTING.md](CONTRIBUTING.md#publicar-uma-versão)).

Os instaladores não são assinados com certificado. No macOS, se a abertura for bloqueada, libere em *Ajustes do Sistema → Privacidade e Segurança*. No Windows, o SmartScreen pede para confirmar em *Mais informações → Executar assim mesmo*.

### Login no Strateegia

O login abre a página do Strateegia no WebView do sistema, com e-mail e senha, verificação em duas etapas, Google ou Microsoft. O Google pode recusar o login dentro de um WebView. A sessão fica salva nos cookies dessa janela; para sair ou trocar de conta, use *Sair* no app ou `pnpm start logout`. Ela é guardada mesmo sem marcar “manter conectado”: em um computador compartilhado, use *Sair da conta* ao terminar.

Os comandos do terminal usam a mesma janela e a mesma sessão, depois de `pnpm app:build`. Sem o app ou em automações, preencha `STRATEEGIA_TOKEN`, ou `STRATEEGIA_EMAIL` e `STRATEEGIA_PASSWORD`, no `.env`; quando preenchidos, os comandos do terminal os usam no lugar da janela.

## O que é gerado

No terminal, a pasta padrão é `entregaveis/`; use `--base <pasta>` para trocar.

```
entregaveis/<projeto>/
  README.md             índice
  00-briefing.md        discussões do Strateegia, como foram enviadas à IA
  01-contexto.md … 05-arquitetura.md
  personas.md           quem usa o produto
  epicos/01-….md        um arquivo por épico, com histórias de usuário e cenários BDD
  roadmap.md            os épicos divididos em fases
  decisoes.md           decisões, premissas e riscos
  projeto.deck.json     o projeto completo, para abrir no D.E.C.K ou no Sofia
```

O `projeto.deck.json` sai na versão 4 do [formato do generation-core](https://github.com/tklsn/generation-core/blob/main/docs/formato-do-projeto.md), que versões do D.E.C.K anteriores à 2.3.1 recusam. O Foz continua lendo os arquivos antigos: uma geração feita por uma versão anterior ganha só as etapas que faltam. As decisões, premissas e riscos são sugestões da IA; as de um projeto importado, ou que você mudou no D.E.C.K, nunca são trocadas.

- **D.E.C.K:** use *Abrir no D.E.C.K* no app ou, no D.E.C.K, *Importar projeto* e escolha o `projeto.deck.json`.
- **SofIA:** em *Criar projeto*, use *Importar projeto* e escolha o `projeto.deck.json`.

## O que é lido do Strateegia

Pontos visíveis dos mapas: divergência, convergência, ensaio, conversação, status, monitoramento e informes. Um ponto que não puder ser lido gera um aviso e o resto continua.

Entram também, quando existem: o consenso das votações, as atualizações dos pontos de monitoramento e os resumos e análises que a IA do Strateegia já fez e estão em dia (o Foz não pede novos). As contribuições escritas por assistentes de IA vão marcadas.

O briefing inclui todas as contribuições. Se ele não couber no modelo, use `--map` para escolher mapas ou `--max-chars <n>` para limitar o tamanho: ficam as contribuições com mais apoios de cada pergunta, e o total omitido é informado.

Com provedor remoto, até 9 passos de épicos (cenários BDD e histórias) são gerados ao mesmo tempo. Com servidor local, um por vez.

## Privacidade

O texto das discussões é enviado ao provedor de IA escolhido. O nome de quem escreveu não é incluído, mas nomes citados dentro dos textos são. Nos resumos e análises da IA do Strateegia, os nomes de quem participou do debate são trocados por “participante”. Para não enviar nada para fora, use um modelo local (Ollama ou LM Studio, por exemplo).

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
| `app/src/ui/reader.rs` | leitura dos entregáveis no app |
| `app/src/engine.rs` | roda o CLI com `--json` e lê os eventos |
| `app/src/settings.rs` | preferências salvas (pasta de saída, provedor e modelo) |
| `app/src/keys.rs` | chaves de API no cofre do sistema |
| `app/src/providers.rs`, `src/providers.ts` | provedores de IA, na tela e no motor |
| `scripts/prepare-engine.mjs` | monta o motor que vai no instalador |
| `brand/` | logo, cores e uso da marca |
| `app/src/login.rs` | janela de login (WebView do sistema) |
| `src/briefing.ts` | conteúdo do projeto → texto para a IA |
| `src/workflow.ts` | passos da geração: os do pacote e os do Foz (personas, roadmap, decisões) |
| `src/generate.ts` | roda, continua, cancela ou refaz o pipeline |
| `src/deliverables.ts` | grava Markdown e `.deck.json` |

## Contribuir

Veja o [CONTRIBUTING.md](CONTRIBUTING.md). Para relatar uma falha de segurança, siga o [SECURITY.md](SECURITY.md).

## Licença

[MIT](LICENSE). O Foz é mantido pela TKLSN (The Koala Solution). É um produto à parte do Strateegia.
