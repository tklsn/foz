#!/usr/bin/env node
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { parseArgs } from 'node:util'
import { buildBriefing, hasContent } from './briefing.ts'
import { importFile, slugify, writeBriefing } from './deliverables.ts'
import { findApiKey, generate, resolveProvider } from './generate.ts'
import { signInWithApp, signOut } from './login.ts'
import { isProviderId, listModels, PROVIDER_IDS } from './providers.ts'
import { createGet, getProject, listProjects, readProject, SessionExpiredError, signIn } from './strateegia.ts'

const HELP = `Uso:
  pnpm start list                      lista os seus projetos no Strateegia
  pnpm start maps <id do projeto>      lista os mapas do projeto
  pnpm start convert <id do projeto>   gera os entregáveis do projeto
  pnpm start import <arquivo>          grava os entregáveis de um projeto do D.E.C.K, da SofIA ou do Castor
  pnpm start models <provedor>         lista os modelos do provedor de IA
  pnpm start logout                    apaga a sessão salva do Strateegia

Opções do convert:
  --map <id>          usa só este mapa (pode repetir)
  --base <pasta>      onde criar a pasta do projeto (padrão: entregaveis)
  --out <pasta>       a própria pasta do projeto (padrão: <base>/<projeto>)
  --model <p/modelo>  provedor/modelo (padrão: AI_MODEL)
  --lang <idioma>     idioma dos documentos (padrão: pt-BR)
  --profile compact   para modelos locais pequenos
  --max-chars <n>     limita o tamanho do briefing (padrão: sem limite)
  --briefing-only     só lê o Strateegia e grava o briefing, sem IA
  --fresh             descarta o que já foi gerado na pasta e recomeça

  --json              um evento JSON por linha (usado pelo app)

Provedores de IA:
  ${PROVIDER_IDS.slice(0, 9).join(', ')},
  ${PROVIDER_IDS.slice(9).join(', ')}

O login do Strateegia abre numa janela do app (pnpm app:build) e a sessão fica salva.
As outras credenciais vêm do ambiente ou do arquivo .env (ver .env.example).`

const JSON_MODE = process.argv.includes('--json')

/** Um evento para o app ou o texto equivalente para o terminal. */
function emit(event: { type: string; [key: string]: unknown }, text?: string) {
  if (JSON_MODE) console.log(JSON.stringify(event))
  else if (text !== undefined) (event.type === 'warning' ? console.warn : console.log)(text)
}
const log = (message: string) => emit({ type: 'log', message }, message)
const warn = (message: string) => emit({ type: 'warning', message }, `! ${message}`)

async function askCode() {
  if (!process.stdin.isTTY)
    throw new Error('A conta usa verificação em duas etapas: rode num terminal ou use STRATEEGIA_TOKEN.')
  const rl = createInterface({ input: process.stdin, output: process.stderr })
  try {
    return (await rl.question('Código de verificação do Strateegia: ')).trim()
  } finally {
    rl.close()
  }
}

async function connect() {
  const { STRATEEGIA_TOKEN: token, STRATEEGIA_EMAIL: email, STRATEEGIA_PASSWORD: password } = process.env
  if (token) return createGet(token)
  if (email && password) return createGet(await signIn(email, password, askCode))
  return createGet(await signInWithApp())
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      map: { type: 'string', multiple: true },
      base: { type: 'string', default: 'entregaveis' },
      out: { type: 'string' },
      model: { type: 'string' },
      lang: { type: 'string', default: 'pt-BR' },
      profile: { type: 'string', default: 'default' },
      'max-chars': { type: 'string' },
      'briefing-only': { type: 'boolean', default: false },
      fresh: { type: 'boolean', default: false },
      json: { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  })
  const [command, projectId, ...extra] = positionals
  if (values.help || !command) return console.log(HELP)

  if (command === 'logout') {
    await signOut()
    return console.log('Sessão do Strateegia apagada.')
  }
  // O segundo argumento do `models` é o provedor.
  if (command === 'models' && projectId && !extra.length) {
    if (!isProviderId(projectId))
      throw new Error(`Provedor desconhecido: "${projectId}". Use ${PROVIDER_IDS.join(', ')}.`)
    const apiKey = findApiKey(projectId, process.env)
    const models = await listModels(projectId, { apiKey, baseURL: process.env.AI_BASE_URL })
    return emit({ type: 'models', models }, models.map((m) => m.id).join('\n'))
  }
  if (command === 'list') {
    const projects = await listProjects(await connect())
    return emit({ type: 'projects', projects }, projects.map((p) => `${p.id}  ${p.title}  (${p.lab})`).join('\n'))
  }
  if (command === 'maps' && projectId && !extra.length) {
    const { title, maps } = await getProject(await connect(), projectId)
    const items = maps.map((m) => ({ id: m.id, title: m.title }))
    return emit({ type: 'maps', title, maps: items }, items.map((m) => `${m.id}  ${m.title}`).join('\n'))
  }
  if (command === 'import' && projectId && !extra.length) {
    const { dir, files } = importFile(
      projectId,
      (title) => values.out ?? join(values.base, slugify(title) || 'projeto'),
      values.fresh,
    )
    return emit({ type: 'done', dir: resolve(dir) }, `${files.length} arquivos em ${dir}`)
  }
  if (command !== 'convert' || !projectId || extra.length) throw new Error(`Comando inválido.\n\n${HELP}`)

  const limit = values['max-chars']
  const maxChars = limit === undefined ? Infinity : Number(limit)
  if (limit !== undefined && (!Number.isInteger(maxChars) || maxChars < 1))
    throw new Error('--max-chars deve ser um número inteiro positivo.')
  const { profile } = values
  if (profile !== 'default' && profile !== 'compact') throw new Error('--profile deve ser default ou compact.')
  // Antes de ler o projeto: configuração errada falha logo.
  const model = values.model ?? process.env.AI_MODEL ?? ''
  const ai = values['briefing-only']
    ? undefined
    : resolveProvider(model, findApiKey(model, process.env), process.env.AI_BASE_URL)

  log('Lendo o projeto no Strateegia…')
  const project = await readProject(await connect(), projectId, values.map)
  for (const warning of project.warnings) warn(`Não lido: ${warning}`)
  if (!hasContent(project)) throw new Error('O projeto não tem conteúdo visível para gerar entregáveis.')

  const briefing = buildBriefing(project, maxChars)
  log(`Briefing: ${briefing.text.length} caracteres`)
  if (briefing.omitted) {
    warn(`${briefing.omitted} contribuições menos apoiadas ficaram fora do briefing (limite: ${maxChars} caracteres).`)
  }

  const dir = values.out ?? join(values.base, slugify(project.title) || projectId)
  if (!ai) {
    writeBriefing(dir, briefing.text)
    return emit({ type: 'done', dir: resolve(dir) }, `Briefing gravado em ${join(dir, '00-briefing.md')}`)
  }

  log(`Gerando com ${ai.providerName}/${ai.model}…`)
  const { state, files, failed } = await generate({
    dir,
    title: project.title,
    briefing: briefing.text,
    language: values.lang,
    ...ai,
    profile,
    fresh: values.fresh,
    // O app acompanha pelas etapas.
    log: JSON_MODE ? undefined : log,
    warn,
    onSteps: (steps) => emit({ type: 'steps', steps }),
  })
  if (state.usage) log(`Tokens: ${state.usage.inputTokens} de entrada, ${state.usage.outputTokens} de saída`)
  if (failed.length) {
    throw new Error(`Faltou gerar: ${failed.join(', ')}. Rode o mesmo comando para continuar de onde parou.`)
  }
  emit({ type: 'done', dir: resolve(dir) }, `\n${files.length} arquivos em ${dir}`)
}

main().catch((error: unknown) => {
  // Só a mensagem: o erro do axios inclui a credencial.
  const message = error instanceof Error ? error.message : 'erro desconhecido'
  if (JSON_MODE) emit({ type: 'error', message, expired: error instanceof SessionExpiredError })
  else console.error(`Erro: ${message}`)
  process.exitCode = 1
})
