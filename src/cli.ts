#!/usr/bin/env node
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { parseArgs } from 'node:util'
import { buildBriefing, hasContent } from './briefing.ts'
import { importFile, slugify, writeBriefing } from './deliverables.ts'
import {
  findApiKey,
  generate,
  type GenerateResult,
  redo,
  resolveProvider,
  type RunInput,
  savedSteps,
} from './generate.ts'
import { signInWithApp, signOut } from './login.ts'
import { isProviderId, listModels, PROVIDER_IDS } from './providers.ts'
import { createClient, getProject, listProjects, readProject, SessionExpiredError, signIn } from './strateegia.ts'

const HELP = `Uso:
  pnpm start list                      lista os seus projetos no Strateegia
  pnpm start maps <id do projeto>      lista os mapas do projeto
  pnpm start convert <id do projeto>   gera os entregáveis do projeto
  pnpm start redo <pasta> <etapa>      gera de novo uma etapa (e as que vêm depois dela)
  pnpm start import <arquivo>          grava os entregáveis de um projeto do D.E.C.K, da SofIA ou do Castor
  pnpm start models <provedor>         lista os modelos do provedor de IA
  pnpm start logout                    apaga a sessão salva do Strateegia

Etapas do redo: contexto, personas, requisitos, plano, escopo, arquitetura, epicos, roadmap, decisoes e,
por épico, cenarios:<n> e historias:<n> (sem o número, em todos os épicos).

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
  (--model e --profile valem também no redo)

Ctrl+C cancela a geração e guarda o que ficou pronto.

  --json              um evento JSON por linha (usado pelo app)

Provedores de IA:
  ${PROVIDER_IDS.slice(0, 9).join(', ')},
  ${PROVIDER_IDS.slice(9).join(', ')}

O login do Strateegia abre numa janela do app (pnpm app:build) e a sessão fica salva.
As outras credenciais vêm do ambiente ou do arquivo .env (ver .env.example).`

const JSON_MODE = process.argv.includes('--json')

/** Linha de andamento do terminal, trocada no lugar. */
const LIVE = !JSON_MODE && process.stderr.isTTY === true
const showLive = (text: string) => {
  if (LIVE) process.stderr.write(`\r\x1b[K${text}`)
}

/** Um evento para o app ou o texto equivalente para o terminal. */
function emit(event: { type: string; [key: string]: unknown }, text?: string) {
  if (JSON_MODE) return console.log(JSON.stringify(event))
  if (text === undefined) return
  showLive('')
  ;(event.type === 'warning' ? console.warn : console.log)(text)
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
  if (token) return createClient(token)
  if (email && password) return createClient(await signIn(email, password, askCode))
  return createClient(await signInWithApp())
}

const PROGRESS_INTERVAL_MS = 250

/** Avisa quanto cada etapa já escreveu, sem repetir a cada pedaço de texto. */
function createProgress() {
  const last = new Map<string, number>()
  return (id: string, chars: number) => {
    const now = Date.now()
    if (now - (last.get(id) ?? 0) < PROGRESS_INTERVAL_MS) return
    last.set(id, now)
    if (JSON_MODE) emit({ type: 'progress', id, chars })
    else showLive(`… ${id}: ${chars.toLocaleString('pt-BR')} caracteres`)
  }
}

/**
 * Cancelamento pedido com Ctrl+C ou, pelo app, com a linha `cancel` na entrada (o Windows não tem sinais).
 * Até `begin`, não há nada a salvar: o processo termina na hora.
 */
function listenForCancel() {
  const controller = new AbortController()
  let generating = false
  const exit = () => {
    const line = JSON_MODE ? `${JSON.stringify({ type: 'cancelled' })}\n` : '\n'
    process.stdout.write(line, () => process.exit(JSON_MODE ? 0 : 130))
  }
  const cancel = () => {
    if (!generating || controller.signal.aborted) return exit()
    log('Cancelando… (Ctrl+C de novo encerra sem gravar os arquivos)')
    controller.abort()
  }
  process.on('SIGINT', cancel)
  if (JSON_MODE) {
    let input = ''
    process.stdin.setEncoding('utf8').on('data', (chunk) => {
      input += chunk
      if (!/^cancel\r?\n/m.test(input)) return
      input = ''
      cancel()
    })
  }
  return {
    signal: controller.signal,
    begin: () => {
      generating = true
    },
    close: () => {
      process.off('SIGINT', cancel)
      // Aberta, a entrada manteria o processo vivo.
      if (JSON_MODE) process.stdin.destroy()
    },
  }
}

/** O que `convert` e `redo` têm em comum: acompanhar, cancelar e contar o resultado. */
async function follow(
  dir: string,
  { signal, begin }: ReturnType<typeof listenForCancel>,
  start: (events: Omit<RunInput, 'provider' | 'providerName' | 'model'>) => Promise<GenerateResult>,
) {
  begin()
  const { state, files, failed, cancelled, restored } = await start({
    dir,
    signal,
    // O app acompanha pelas etapas.
    log: JSON_MODE ? undefined : log,
    warn,
    onSteps: (steps) => emit({ type: 'steps', dir: resolve(dir), steps }),
    onProgress: createProgress(),
  })
  if (state.usage) log(`Tokens: ${state.usage.inputTokens} de entrada, ${state.usage.outputTokens} de saída`)
  if (restored) warn('A etapa não foi refeita. A geração anterior foi mantida.')
  if (cancelled) {
    emit(
      { type: 'cancelled', dir: resolve(dir) },
      restored ? 'Cancelado.' : `Cancelado. O que ficou pronto está em ${dir}; rode o convert para continuar.`,
    )
    if (!JSON_MODE) process.exitCode = 130
    return
  }
  if (restored) throw new Error(`Não foi possível refazer: ${failed[0]}. Confira o provedor de IA e tente de novo.`)
  if (failed.length) throw new Error(`Faltou gerar: ${failed.join(', ')}. Gere de novo para continuar de onde parou.`)
  emit({ type: 'done', dir: resolve(dir) }, `\n${files.length} arquivos em ${dir}`)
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

  const outputDir = (title: string, fallback = projectId!) =>
    values.out ?? join(values.base, slugify(title) || fallback)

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
    emit({ type: 'maps', title, maps: items }, items.map((m) => `${m.id}  ${m.title}`).join('\n'))
    const dir = outputDir(title)
    const steps = savedSteps(dir)
    return steps.length ? emit({ type: 'steps', dir: resolve(dir), steps }) : undefined
  }
  if (command === 'import' && projectId && !extra.length) {
    const { dir, files } = importFile(projectId, (title) => outputDir(title, 'projeto'), values.fresh)
    return emit({ type: 'done', dir: resolve(dir) }, `${files.length} arquivos em ${dir}`)
  }
  const redoing = command === 'redo' && projectId && extra.length === 1
  if (!redoing && (command !== 'convert' || !projectId || extra.length)) throw new Error(`Comando inválido.\n\n${HELP}`)

  const limit = values['max-chars']
  const maxChars = limit === undefined ? Infinity : Number(limit)
  if (limit !== undefined && (!Number.isInteger(maxChars) || maxChars < 1))
    throw new Error('--max-chars deve ser um número inteiro positivo.')
  const { profile } = values
  if (profile !== 'default' && profile !== 'compact') throw new Error('--profile deve ser default ou compact.')
  // Antes de ler o projeto: configuração errada falha logo.
  const model = values.model ?? process.env.AI_MODEL ?? ''
  const resolveAi = () => resolveProvider(model, findApiKey(model, process.env), process.env.AI_BASE_URL)

  const cancel = listenForCancel()
  try {
    if (redoing) {
      const ai = resolveAi()
      log(`Refazendo com ${ai.providerName}/${ai.model}…`)
      return await follow(projectId, cancel, (events) => redo({ ...events, ...ai, step: extra[0]!, profile }))
    }

    const ai = values['briefing-only'] ? undefined : resolveAi()
    log('Lendo o projeto no Strateegia…')
    const project = await readProject(await connect(), projectId, values.map)
    for (const warning of project.warnings) warn(`Não lido: ${warning}`)
    if (!hasContent(project)) throw new Error('O projeto não tem conteúdo visível para gerar entregáveis.')

    const briefing = buildBriefing(project, maxChars)
    log(`Briefing: ${briefing.text.length} caracteres`)
    if (briefing.omitted) {
      warn(
        `${briefing.omitted} contribuições menos apoiadas ficaram fora do briefing (limite: ${maxChars} caracteres).`,
      )
    }

    const dir = outputDir(project.title)
    if (!ai) {
      writeBriefing(dir, briefing.text)
      return emit({ type: 'done', dir: resolve(dir) }, `Briefing gravado em ${join(dir, '00-briefing.md')}`)
    }

    log(`Gerando com ${ai.providerName}/${ai.model}…`)
    await follow(dir, cancel, (events) =>
      generate({
        ...events,
        ...ai,
        title: project.title,
        briefing: briefing.text,
        language: values.lang,
        profile,
        fresh: values.fresh,
      }),
    )
  } finally {
    cancel.close()
  }
}

main().catch((error: unknown) => {
  // Só a mensagem: o erro do axios inclui a credencial.
  const message = error instanceof Error ? error.message : 'erro desconhecido'
  if (JSON_MODE) emit({ type: 'error', message, expired: error instanceof SessionExpiredError })
  else console.error(`Erro: ${message}`)
  process.exitCode = 1
})
