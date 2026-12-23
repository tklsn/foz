// Os mesmos provedores do D.E.C.K (app/core/adapters/LLMsManagement/providers.ts), todos pela API
// compatível com a da OpenAI.
import { OpenAICompatibleProvider, type Provider } from '@tklsn/generation-core'

type ProviderOptions = ConstructorParameters<typeof OpenAICompatibleProvider>[0]

interface ProviderDef {
  label: string
  /** Termina em `/`. Vazia no `custom`, que o usuário informa. */
  url: string
  /** Roda na máquina do usuário: não pede chave. */
  local?: boolean
  structuredMode: ProviderOptions['structuredMode']
  headers?: Record<string, string>
  normalizeModel?: (model: string) => string
  /** Onde conferir a chave, quando a lista de modelos é pública e não a confere. */
  keyPath?: string
}

export const PROVIDERS = {
  openai: {
    label: 'OpenAI',
    url: 'https://api.openai.com/v1/',
    structuredMode: 'structured_outputs',
    normalizeModel: (m) => m.replace('openai/', ''),
  },
  anthropic: {
    label: 'Anthropic',
    url: 'https://api.anthropic.com/v1/',
    structuredMode: 'tools',
    headers: { 'anthropic-version': '2023-06-01' },
  },
  gemini: {
    label: 'Google Gemini',
    url: 'https://generativelanguage.googleapis.com/v1beta/openai/',
    structuredMode: 'tools',
    // A listagem devolve "models/gemini-...".
    normalizeModel: (m) => m.replace(/^models\//, ''),
  },
  openrouter: {
    label: 'OpenRouter',
    url: 'https://openrouter.ai/api/v1/',
    structuredMode: 'tools',
    headers: { 'HTTP-Referer': 'https://github.com/tklsn/foz', 'X-Title': 'Foz' },
    keyPath: 'key',
  },
  // Só os modelos servidos por Chat Completions (GLM, Kimi, Qwen, DeepSeek...).
  opencode: { label: 'OpenCode Zen', url: 'https://opencode.ai/zen/v1/', structuredMode: 'tools' },
  groq: { label: 'Groq', url: 'https://api.groq.com/openai/v1/', structuredMode: 'tools' },
  deepseek: { label: 'DeepSeek', url: 'https://api.deepseek.com/v1/', structuredMode: 'tools' },
  mistral: { label: 'Mistral', url: 'https://api.mistral.ai/v1/', structuredMode: 'tools' },
  xai: { label: 'xAI', url: 'https://api.x.ai/v1/', structuredMode: 'tools' },
  custom: { label: 'Endpoint compatível', url: '', structuredMode: 'tools' },
  ollama: { label: 'Ollama', url: 'http://localhost:11434/v1/', local: true, structuredMode: 'json_schema' },
  lmstudio: { label: 'LM Studio', url: 'http://localhost:1234/v1/', local: true, structuredMode: 'json_schema' },
  llamacpp: { label: 'llama.cpp', url: 'http://localhost:8080/v1/', local: true, structuredMode: 'json_schema' },
  jan: { label: 'Jan', url: 'http://localhost:1337/v1/', local: true, structuredMode: 'json_schema' },
  vllm: { label: 'vLLM', url: 'http://localhost:8000/v1/', local: true, structuredMode: 'json_schema' },
} satisfies Record<string, ProviderDef>

export type ProviderId = keyof typeof PROVIDERS

export const PROVIDER_IDS = Object.keys(PROVIDERS) as ProviderId[]

export function isProviderId(value: string): value is ProviderId {
  return Object.hasOwn(PROVIDERS, value)
}

export interface Connection {
  apiKey?: string
  /** Sem ela, a URL padrão do provedor. */
  baseURL?: string
}

/** Confere chave e URL. As mensagens não repetem o que foi digitado: pode ser a chave no campo errado. */
function resolveConnection(id: ProviderId, conn: Connection) {
  const def: ProviderDef = PROVIDERS[id]
  // Como no createProvider do generation-core: a AI_API_KEY de outro provedor não vai para um servidor local.
  const apiKey = def.local ? id : conn.apiKey?.trim()
  if (!apiKey && id !== 'custom') throw new Error(`Defina AI_API_KEY para usar ${id}.`)
  // O fetch recusaria a chave com um erro que a mostra por inteiro.
  if (apiKey && !/^[\x21-\x7e]+$/.test(apiKey)) throw new Error('A chave de API tem espaços ou caracteres inválidos.')

  const baseURL = conn.baseURL?.trim() || def.url
  if (!baseURL) throw new Error(`Defina AI_BASE_URL para usar ${id}: ele não tem endereço padrão.`)
  if (!/^https?:$/.test(URL.parse(baseURL)?.protocol ?? ''))
    throw new Error('Endereço da IA inválido: AI_BASE_URL deve começar com http:// ou https://.')
  return { def, apiKey, baseURL: baseURL.endsWith('/') ? baseURL : `${baseURL}/` }
}

// O Ollama liga o raciocínio por padrão: modelos como o qwen3.5 gastam o contexto inteiro pensando
// e devolvem resposta vazia.
const withoutReasoning: typeof fetch = (input, init) => {
  if (typeof init?.body === 'string') {
    init = { ...init, body: JSON.stringify({ ...JSON.parse(init.body), reasoning_effort: 'none' }) }
  }
  return fetch(input, init)
}

export function createLLMProvider(id: ProviderId, conn: Connection = {}): Provider {
  const { def, apiKey, baseURL } = resolveConnection(id, conn)
  return new OpenAICompatibleProvider({
    baseURL,
    // O SDK exige uma chave mesmo quando o servidor não pede.
    apiKey: apiKey || id,
    structuredMode: def.structuredMode,
    defaultHeaders: def.headers,
    normalizeModel: def.normalizeModel,
    fetch: id === 'ollama' ? withoutReasoning : undefined,
    // Os mesmos limites do createProvider do generation-core: modelos pequenos se perdem com o padrão do servidor.
    ...(def.local && { sampling: { max_tokens: 2048 }, chatSampling: { temperature: 0.2, max_tokens: 2048 } }),
  })
}

export interface Model {
  id: string
  name: string
}

/** Modelos que o provedor oferece agora. Os erros nunca incluem a chave nem a causa original, que pode contê-la. */
export async function listModels(id: ProviderId, conn: Connection = {}, timeoutMs?: number): Promise<Model[]> {
  const { def, apiKey, baseURL } = resolveConnection(id, conn)
  const headers = { ...def.headers }
  if (id === 'anthropic') headers['x-api-key'] = apiKey!
  else if (apiKey) headers.Authorization = `Bearer ${apiKey}`

  const timeout = timeoutMs ?? (def.local ? 5000 : 10_000)
  const where = `${def.label} (${new URL(baseURL).origin})`
  const get = async (path: string) => {
    let response: Response
    let text: string
    try {
      response = await fetch(baseURL + path, { headers, signal: AbortSignal.timeout(timeout) })
      text = await response.text()
    } catch (error) {
      if (error instanceof Error && error.name === 'TimeoutError')
        throw new Error(`${where} não respondeu em ${timeout / 1000} s.`)
      throw new Error(
        `Não foi possível conectar a ${where}. ${def.local ? 'Confira se o servidor está aberto.' : 'Confira o endereço e a internet.'}`,
      )
    }
    if (response.status === 401 || response.status === 403)
      throw new Error(`${where} recusou a chave de API (HTTP ${response.status}).`)
    if (!response.ok) throw new Error(`${where} respondeu com erro HTTP ${response.status} ao listar os modelos.`)
    return text
  }
  if (def.keyPath) await get(def.keyPath)
  const text = await get('models')

  let body: { data?: unknown } | null
  try {
    body = JSON.parse(text)
  } catch {
    throw new Error(`${where} não devolveu uma lista de modelos. Confira o endereço.`)
  }
  // O Ollama sem modelos devolve `data: null`.
  const items: { id?: unknown; name?: unknown; display_name?: unknown }[] = Array.isArray(body?.data) ? body.data : []
  return items.flatMap((item) => {
    if (typeof item?.id !== 'string' || !item.id) return []
    const model = def.normalizeModel?.(item.id) ?? item.id
    const name = [item.display_name, item.name].find((n) => typeof n === 'string' && n !== '')
    return [{ id: model, name: (name as string | undefined) ?? model }]
  })
}
