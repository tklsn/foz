# strateegia-deliverables

Converte um projeto do [Strateegia](https://strateegia.digital) em entregáveis, usando o motor de geração do **Sofia** e do **D.E.C.K** ([`@tklsn/generation-core`](https://github.com/tklsn/generation-core)).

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
cp .env.example .env   # preencha as credenciais do Strateegia e da IA
```

## Usar

```bash
pnpm start list                              # ids dos seus projetos
pnpm start convert <id> --briefing-only      # confere o que será enviado à IA
pnpm start convert <id>                      # gera os entregáveis
```

`pnpm start --help` mostra todas as opções. Se a geração for interrompida ou algum artefato falhar, rode o mesmo comando: ela continua de onde parou. Se o projeto mudou no Strateegia, use `--fresh` para gerar tudo de novo.

## O que é gerado

```
entregaveis/<projeto>/
  README.md             índice
  00-briefing.md        discussões do Strateegia, como foram enviadas à IA
  01-contexto.md … 05-arquitetura.md
  epicos/01-….md        um arquivo por épico, com histórias de usuário e cenários BDD
  projeto.deck.json     o projeto completo, para abrir no D.E.C.K ou no Sofia
```

- **D.E.C.K:** use *Importar projeto* e escolha o `projeto.deck.json`.
- **Sofia:** a API aceita o arquivo em `POST /api/project/starter/import` (com sessão iniciada). O app ainda não tem um botão para isso.

## O que é lido do Strateegia

Pontos visíveis dos mapas: divergência, convergência, ensaio, conversação, status, monitoramento e informes. Um ponto que não puder ser lido gera um aviso e o resto continua.

O briefing tem no máximo 60 mil caracteres (`--max-chars`). Acima disso, ficam as contribuições com mais apoios de cada pergunta, e o total omitido é informado.

## Privacidade

O texto das discussões é enviado ao provedor de IA escolhido. O nome de quem escreveu não é incluído, mas nomes citados dentro dos textos são. Para não enviar nada para fora, use um modelo local (`ollama/…` ou `lmstudio/…`).

## Desenvolver

```bash
pnpm test && pnpm typecheck && pnpm lint && pnpm fmt:check
```

| Arquivo | O que faz |
| --- | --- |
| `src/strateegia.ts` | login e leitura do projeto |
| `src/briefing.ts` | conteúdo do projeto → texto para a IA |
| `src/generate.ts` | roda ou continua o pipeline |
| `src/deliverables.ts` | grava Markdown e `.deck.json` |
