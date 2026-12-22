import {
  createProvider,
  createState,
  importProject,
  PROVIDER_URLS,
  runPipeline,
  type PipelineOptions,
  type PipelineState,
  type Provider,
  type ProviderName,
} from '@tklsn/generation-core'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { DOCUMENTS, saveState, STATE_FILE, writeBriefing, writeDeliverables } from './deliverables.ts'

export interface Step {
  name: string
  status: 'pending' | 'running' | 'done' | 'failed'
}

const STEP_STATUS: Record<string, Step['status']> = { DOING: 'running', SUCCESS: 'done', FAILURE: 'failed' }

export interface GenerateInput {
  dir: string
  title: string
  briefing: string
  language: string
  provider: Provider
  providerName: string
  model: string
  profile?: PipelineOptions['profile']
  /** Descarta o que já foi gerado em `dir`. */
  fresh?: boolean
  log?: (message: string) => void
  /** Tentativas que falharam e serão refeitas. */
  warn?: (message: string) => void
  /** Todas as etapas conhecidas, a cada mudança. As de cada épico aparecem quando os épicos existem. */
  onSteps?: (steps: Step[]) => void
  retryDelayMs?: number
}

/** `AI_API_KEY` ou a variável usual do provedor (ex.: `OPENAI_API_KEY`), que nunca é enviada a uma URL alternativa. */
export function findApiKey(model: string, env: NodeJS.ProcessEnv): string | undefined {
  if (env.AI_API_KEY || env.AI_BASE_URL) return env.AI_API_KEY
  return env[`${model.split('/')[0]!.toUpperCase()}_API_KEY`]
}

/** `provedor/modelo` → provedor pronto e nome do modelo. */
export function resolveProvider(value: string, apiKey?: string, baseURL?: string) {
  const slash = value.indexOf('/')
  const name = value.slice(0, slash)
  const model = value.slice(slash + 1)
  if (slash < 1 || !model || !Object.hasOwn(PROVIDER_URLS, name)) {
    throw new Error(`Modelo inválido: "${value}". Use provedor/modelo, com ${Object.keys(PROVIDER_URLS).join(', ')}.`)
  }
  const provider = name as ProviderName
  if (!apiKey && provider !== 'ollama' && provider !== 'lmstudio')
    throw new Error(`Defina AI_API_KEY para usar ${name}.`)
  return { provider: createProvider({ provider, apiKey, baseURL: baseURL || undefined }), providerName: name, model }
}

function loadState(input: GenerateInput): PipelineState {
  const file = join(input.dir, STATE_FILE)
  const target = { provider: input.providerName, model: input.model }
  if (!input.fresh && existsSync(file)) {
    const state = importProject(readFileSync(file, 'utf8'), { preserveIds: true })
    if (state.prompt !== input.briefing || state.language !== input.language) {
      throw new Error(
        `O projeto ou o idioma mudou desde a geração salva em ${input.dir}. ` +
          'Use --fresh para gerar tudo de novo (substitui os arquivos) ou --out para outra pasta.',
      )
    }
    return Object.assign(state, target)
  }
  return createState({ title: input.title, prompt: input.briefing, language: input.language, ...target })
}

/** Etapas na ordem dos arquivos gerados, com nomes para mostrar ao usuário. */
function listSteps(state: PipelineState): Step[] {
  const step = (name: string, status?: string): Step => ({ name, status: STEP_STATUS[status ?? ''] ?? 'pending' })
  return [
    ...DOCUMENTS.map(([kind, , title]) => step(title, state.status[kind])),
    step('Épicos', state.status.epics),
    ...state.epics.flatMap((e) => [
      step(`${e.name}: cenários BDD`, e.status.bdd),
      step(`${e.name}: histórias`, e.status.userStories),
    ]),
  ]
}

/** Gera (ou continua) os entregáveis em `dir`, salvando o progresso a cada artefato. */
export async function generate(
  input: GenerateInput,
): Promise<{ state: PipelineState; files: string[]; failed: string[] }> {
  const state = loadState(input)
  const log = input.log ?? (() => {})
  writeBriefing(input.dir, input.briefing)

  const reported = new Set<string>()
  const report = () => {
    const steps = listSteps(state)
    for (const { name, status } of steps) {
      if (status === 'done' && !reported.has(name)) {
        reported.add(name)
        log(`✓ ${name}`)
      }
    }
    input.onSteps?.(steps)
  }
  report()

  await runPipeline(state, {
    provider: input.provider,
    profile: input.profile,
    retryDelayMs: input.retryDelayMs,
    onChange: (s) => {
      saveState(input.dir, s)
      report()
    },
    onError: ({ key, attempt, attempts, error }) =>
      input.warn?.(
        `${DOCUMENTS.find(([kind]) => kind === key)?.[2] ?? key}: tentativa ${attempt}/${attempts} falhou (${error instanceof Error ? error.message : 'erro'})`,
      ),
  })
  saveState(input.dir, state)

  const failed = listSteps(state).flatMap(({ name, status }) => (status === 'done' ? [] : [name]))
  return { state, files: writeDeliverables(input.dir, state), failed }
}
