import {
  createState,
  importProject,
  retryArtifact,
  runPipeline,
  type PipelineOptions,
  type PipelineState,
  type Provider,
} from '@tklsn/generation-core'
import { copyFileSync, existsSync, readFileSync, renameSync } from 'node:fs'
import { join } from 'node:path'
import { BACKUP_FILE, saveState, STATE_FILE, stepFile, writeBriefing, writeDeliverables } from './deliverables.ts'
import { createLLMProvider, isProviderId, PROVIDER_IDS, PROVIDERS } from './providers.ts'
import {
  createWorkflow,
  EPIC_STEPS,
  filters,
  fozWorkflow,
  keepEditedSupport,
  PROJECT_STEPS,
  trackSupport,
} from './workflow.ts'

export interface Step {
  /** Nome curto da etapa; nas de épico, com o número do arquivo dele: `historias:2`. */
  id: string
  name: string
  status: 'pending' | 'running' | 'done' | 'failed'
  /** Onde ler o resultado, relativo à pasta do projeto; só nas etapas prontas. */
  file?: string
}

/** Cerca de um passo por épico em um projeto comum; acima disso rende pouco e aumenta o risco de erro 429. */
const REMOTE_CONCURRENCY = 9

const STEP_STATUS: Record<string, Step['status']> = { DOING: 'running', SUCCESS: 'done', FAILURE: 'failed' }

export interface RunInput {
  dir: string
  provider: Provider
  providerName: string
  model: string
  profile?: PipelineOptions['profile']
  /** Quantos passos de épico (BDD e histórias) gerar ao mesmo tempo. Padrão: 1. */
  concurrency?: number
  log?: (message: string) => void
  /** Tentativas que falharam e serão refeitas. */
  warn?: (message: string) => void
  /** Todas as etapas conhecidas, a cada mudança. As de cada épico aparecem quando os épicos existem. */
  onSteps?: (steps: Step[]) => void
  /** Quantos caracteres a etapa já escreveu na resposta em andamento. */
  onProgress?: (id: string, chars: number) => void
  /** Cancela os pedidos em andamento; o que ficou pronto é gravado. */
  signal?: AbortSignal
  retryDelayMs?: number
}

export interface GenerateInput extends RunInput {
  title: string
  briefing: string
  language: string
  /** Descarta o que já foi gerado em `dir`. */
  fresh?: boolean
}

export interface RedoInput extends RunInput {
  /** O `id` de uma etapa, ou `cenarios` e `historias` sem número para todos os épicos. */
  step: string
}

export interface GenerateResult {
  state: PipelineState
  files: string[]
  failed: string[]
  cancelled: boolean
  /** O `redo` não terminou a etapa pedida e a geração anterior foi mantida. */
  restored?: boolean
}

/** `AI_API_KEY` ou a variável usual do provedor (ex.: `OPENAI_API_KEY`), que nunca é enviada a uma URL alternativa. */
export function findApiKey(model: string, env: NodeJS.ProcessEnv): string | undefined {
  if (env.AI_API_KEY || env.AI_BASE_URL) return env.AI_API_KEY
  return env[`${model.split('/')[0]!.toUpperCase()}_API_KEY`]
}

/** `provedor/modelo` → provedor pronto, nome do modelo e quantos pedidos ele atende ao mesmo tempo. */
export function resolveProvider(value: string, apiKey?: string, baseURL?: string) {
  const slash = value.indexOf('/')
  const name = value.slice(0, slash)
  const model = value.slice(slash + 1)
  if (slash < 1 || !model || !isProviderId(name)) {
    throw new Error(`Modelo inválido: "${value}". Use provedor/modelo, com ${PROVIDER_IDS.join(', ')}.`)
  }
  return {
    provider: createLLMProvider(name, { apiKey, baseURL }),
    providerName: name,
    model,
    // Servidor local costuma atender um pedido por vez.
    concurrency: 'local' in PROVIDERS[name] ? 1 : REMOTE_CONCURRENCY,
  }
}

/** O projeto salvo em `dir`, de qualquer versão do formato; `undefined` se não há um. */
function readState(dir: string): PipelineState | undefined {
  const file = join(dir, STATE_FILE)
  if (!existsSync(file)) return undefined
  const state = importProject(readFileSync(file, 'utf8'), { preserveIds: true, workflow: fozWorkflow })
  keepEditedSupport(state)
  return state
}

function loadState(input: GenerateInput): PipelineState {
  const target = { provider: input.providerName, model: input.model }
  const state = input.fresh ? undefined : readState(input.dir)
  if (!state) return createState({ title: input.title, prompt: input.briefing, language: input.language, ...target })
  if (state.prompt !== input.briefing || state.language !== input.language) {
    throw new Error(
      `O projeto ou o idioma mudou desde a geração salva em ${input.dir}. ` +
        'Use --fresh para gerar tudo de novo (substitui os arquivos) ou --out para outra pasta. ' +
        'Se apareceu um aviso de “Não lido”, tente de novo antes: a leitura pode ter ficado incompleta.',
    )
  }
  return Object.assign(state, target)
}

/** Etapas na ordem em que são geradas, com nomes para mostrar ao usuário. */
function listSteps(state: PipelineState, dir: string): Step[] {
  const { steps } = createWorkflow(state)
  const step = (id: string, name: string, kind: string, rawStatus?: string, epicIndex?: number): Step => {
    const status = STEP_STATUS[rawStatus ?? ''] ?? 'pending'
    const file = status === 'done' ? stepFile(dir, state, kind, epicIndex) : undefined
    return { id, name, status, ...(file && { file }) }
  }
  const statuses: Record<string, string | undefined> = state.status
  const project = (from: typeof steps) =>
    from.flatMap(({ kind, scope }) => {
      const info = PROJECT_STEPS[kind]
      return scope === 'project' && info
        ? [step(info.id, info.title, kind, statuses[kind] ?? state.extras?.[kind]?.status)]
        : []
    })
  const epics = steps.findIndex(({ kind }) => kind === 'epics') + 1
  return [
    ...project(steps.slice(0, epics)),
    ...state.epics.flatMap((epic, i) =>
      Object.entries(EPIC_STEPS).map(([kind, { id, title }]) =>
        step(`${id}:${i + 1}`, `${epic.name}: ${title}`, kind, epic.status[kind as keyof typeof epic.status], i),
      ),
    ),
    ...project(steps.slice(epics)),
  ]
}

/** As etapas de uma geração salva; nenhuma se não há uma que dê para ler. */
export function savedSteps(dir: string): Step[] {
  try {
    const state = readState(dir)
    return state ? listSteps(state, dir) : []
  } catch {
    return []
  }
}

/** O passo do pipeline que um `id` de etapa indica. */
function findStep(state: PipelineState, dir: string, id: string): { kind: string; epicId?: string } {
  const kindOf = (from: typeof PROJECT_STEPS, name?: string) =>
    Object.keys(from).find((kind) => from[kind]!.id === name)
  const [name, number] = id.split(':')
  const ids = listSteps(state, dir).map((step) => step.id)
  const epicKind = kindOf(EPIC_STEPS, name)
  if (ids.includes(id)) {
    return epicKind
      ? { kind: epicKind, epicId: state.epics[Number(number) - 1]!.id }
      : { kind: kindOf(PROJECT_STEPS, name)! }
  }
  if (id === name && epicKind && state.epics.length) return { kind: epicKind }
  throw new Error(`Etapa desconhecida: "${id}". Use ${ids.join(', ')}.`)
}

type Start = (state: PipelineState, options: PipelineOptions) => Promise<PipelineState>

/** Roda o pipeline salvando o progresso a cada artefato e, no fim ou ao cancelar, grava os entregáveis. */
async function run(state: PipelineState, input: RunInput, start: Start): Promise<GenerateResult> {
  const log = input.log ?? (() => {})
  const syncSupport = trackSupport(state)

  const reported = new Set<string>()
  const report = () => {
    let finished = false
    for (const { id, name, status } of listSteps(state, input.dir)) {
      if (status !== 'done') reported.delete(id)
      else if (!reported.has(id)) {
        reported.add(id)
        finished = true
        log(`✓ ${name}`)
      }
    }
    // Cada etapa pode ser lida assim que termina, sem esperar as outras.
    if (finished) writeDeliverables(input.dir, state)
    input.onSteps?.(listSteps(state, input.dir))
  }
  report()

  const stepId = (kind: string, epicId?: string) =>
    epicId
      ? `${EPIC_STEPS[kind]?.id ?? kind}:${state.epics.findIndex((epic) => epic.id === epicId) + 1}`
      : (PROJECT_STEPS[kind]?.id ?? kind)

  await start(state, {
    provider: input.provider,
    profile: input.profile,
    concurrency: input.concurrency,
    retryDelayMs: input.retryDelayMs,
    signal: input.signal,
    workflow: createWorkflow(state),
    filters,
    onProgress: (kind, partial, epicId) => input.onProgress?.(stepId(kind, epicId), partial.length),
    onChange: () => {
      syncSupport()
      saveState(input.dir, state)
      report()
    },
    onError: ({ key, attempt, attempts, error }) => {
      const id = stepId(...(key.split(':') as [string, string?]))
      const name = listSteps(state, input.dir).find((step) => step.id === id)?.name ?? key
      const reason = error instanceof Error ? error.message : 'erro'
      input.warn?.(`${name}: tentativa ${attempt}/${attempts} falhou (${reason})`)
    },
  })
  saveState(input.dir, state)

  const failed = listSteps(state, input.dir).flatMap(({ name, status }) => (status === 'done' ? [] : [name]))
  const cancelled = failed.length > 0 && input.signal?.aborted === true
  return { state, files: writeDeliverables(input.dir, state), failed, cancelled }
}

/** Gera (ou continua) os entregáveis em `dir`. */
export async function generate(input: GenerateInput): Promise<GenerateResult> {
  const state = loadState(input)
  writeBriefing(input.dir, input.briefing)
  return run(state, input, runPipeline)
}

/**
 * Refaz uma etapa de uma geração salva, sem ler o Strateegia. Uma etapa de projeto apaga também as seguintes;
 * a de um épico, só ela. Se a etapa pedida não ficar pronta, tudo volta a ser como era.
 */
export async function redo(input: RedoInput): Promise<GenerateResult> {
  const state = readState(input.dir)
  if (!state) throw new Error(`Não há uma geração salva em ${input.dir}.`)
  const { kind, epicId } = findStep(state, input.dir, input.step)
  Object.assign(state, { provider: input.providerName, model: input.model })
  const [file, backup] = [join(input.dir, STATE_FILE), join(input.dir, BACKUP_FILE)]
  copyFileSync(file, backup)
  const restore = () => {
    renameSync(backup, file)
    const previous = readState(input.dir)!
    const files = writeDeliverables(input.dir, previous)
    input.onSteps?.(listSteps(previous, input.dir))
    return { state: previous, files }
  }
  let result: GenerateResult
  try {
    result = await run(state, input, (current, options) => retryArtifact(current, options, kind, epicId))
  } catch (error) {
    restore()
    throw error
  }
  const redone = listSteps(result.state, input.dir).some(
    ({ id, status }) => status === 'done' && (id === input.step || id.startsWith(`${input.step}:`)),
  )
  return redone ? result : { ...result, ...restore(), restored: true }
}
