import { execFile } from 'node:child_process'
import { createServer, type IncomingHttpHeaders, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { promisify } from 'node:util'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { resolveProvider } from '../src/generate.ts'
import { isProviderId, listModels, PROVIDER_IDS, PROVIDERS, type ProviderId } from '../src/providers.ts'

const KEY = 'sk-segredo-123'

let server: Server
let baseURL: string
let requests: { url?: string; headers: IncomingHttpHeaders; body: string }[]
/** Resposta do servidor; `undefined` deixa a requisição sem resposta. */
let reply: { status?: number; body: unknown } | undefined

beforeEach(async () => {
  requests = []
  reply = { body: { data: [{ id: 'm1' }] } }
  server = createServer(async (req, res) => {
    let body = ''
    for await (const chunk of req) body += chunk
    requests.push({ url: req.url, headers: req.headers, body })
    if (!reply) return
    res.writeHead(reply.status ?? 200, { 'content-type': 'application/json' })
    res.end(typeof reply.body === 'string' ? reply.body : JSON.stringify(reply.body))
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  baseURL = `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`
})

afterEach(close)

function close() {
  server.closeAllConnections()
  return new Promise<void>((done) => server.close(() => done()))
}

const failure = (id: ProviderId, conn = { apiKey: KEY, baseURL }, timeoutMs?: number) =>
  listModels(id, conn, timeoutMs).then(
    () => expect.unreachable('deveria falhar'),
    (error: Error) => error.message,
  )

describe('listModels', () => {
  it.each(PROVIDER_IDS)('envia os cabeçalhos de %s', async (id) => {
    await listModels(id, { apiKey: KEY, baseURL })
    // A lista do OpenRouter é pública: a chave é conferida antes, em outro endereço.
    expect(requests.map(({ url }) => url)).toEqual(id === 'openrouter' ? ['/v1/key', '/v1/models'] : ['/v1/models'])
    const { headers } = requests[0]!
    if (id === 'anthropic') {
      expect(headers).toMatchObject({ 'x-api-key': KEY, 'anthropic-version': '2023-06-01' })
      expect(headers.authorization).toBeUndefined()
    } else {
      // A chave configurada para a nuvem não vai para um servidor local.
      expect(headers.authorization).toBe(`Bearer ${'local' in PROVIDERS[id] ? id : KEY}`)
    }
    if (id === 'openrouter')
      expect(headers).toMatchObject({ 'http-referer': 'https://github.com/tklsn/foz', 'x-title': 'Foz' })
  })

  it('dispensa a chave no custom e aceita a URL já com barra', async () => {
    await listModels('custom', { baseURL: ` ${baseURL}/ ` })
    expect(requests[0]!.url).toBe('/v1/models')
    expect(requests[0]!.headers.authorization).toBeUndefined()
  })

  it('usa o nome amigável, ou o id', async () => {
    reply = { body: { data: [{ id: 'a', display_name: 'Claude A' }, { id: 'b', name: 'B' }, { id: 'c' }, {}, null] } }
    expect(await listModels('anthropic', { apiKey: KEY, baseURL })).toEqual([
      { id: 'a', name: 'Claude A' },
      { id: 'b', name: 'B' },
      { id: 'c', name: 'c' },
    ])
  })

  it('tira o prefixo "models/" do gemini', async () => {
    reply = { body: { data: [{ id: 'models/gemini-x' }] } }
    expect(await listModels('gemini', { apiKey: KEY, baseURL })).toEqual([{ id: 'gemini-x', name: 'gemini-x' }])
  })

  it.each([{ data: null }, {}, null, []])('tolera a resposta sem lista: %j', async (body) => {
    reply = { body }
    expect(await listModels('ollama', { baseURL })).toEqual([])
  })

  it('distingue as falhas, sem mostrar a chave', async () => {
    const messages: string[] = []
    for (const status of [401, 403, 500]) {
      // Há provedores que repetem a chave no corpo do erro.
      reply = { status, body: { error: { message: `Incorrect API key: ${KEY}` } } }
      messages.push(await failure('openai'))
    }
    reply = { body: '<html>' }
    messages.push(await failure('openai'))
    reply = undefined
    messages.push(await failure('openai', undefined, 50))
    await close()
    messages.push(await failure('openai'), await failure('ollama'))

    expect(messages).toEqual([
      expect.stringContaining('recusou a chave de API (HTTP 401)'),
      expect.stringContaining('recusou a chave de API (HTTP 403)'),
      expect.stringContaining('erro HTTP 500'),
      expect.stringContaining('não devolveu uma lista'),
      expect.stringContaining('não respondeu em 0.05 s'),
      expect.stringContaining('Não foi possível conectar'),
      expect.stringContaining('Confira se o servidor está aberto'),
    ])
    expect(messages.join()).not.toContain(KEY)
  })

  it('não mostra uma chave que o fetch recusaria', async () => {
    const message = await failure('openai', { apiKey: `${KEY}\n${KEY}`, baseURL })
    expect(message).toContain('caracteres inválidos')
    expect(message).not.toContain(KEY)
  })
})

describe('resolveProvider', () => {
  const ask = [{ role: 'user' as const, content: 'oi' }]
  const chat = async (value: string, apiKey?: string) => {
    reply = { body: { choices: [{ message: { content: 'olá' }, finish_reason: 'stop' }] } }
    const { provider, model } = resolveProvider(value, apiKey, baseURL)
    expect(await provider.chat(ask, model)).toBe('olá')
    const { url, headers, body } = requests.at(-1)!
    expect(url).toBe('/v1/chat/completions')
    return { headers, body: JSON.parse(body) }
  }

  it('mantém a amostragem dos servidores locais e desliga o raciocínio só no ollama', async () => {
    const sampling = { model: 'm', temperature: 0.2, max_tokens: 2048 }
    const ollama = await chat('ollama/m', KEY)
    expect(ollama.body).toMatchObject({ ...sampling, reasoning_effort: 'none' })
    expect(ollama.headers.authorization).toBe('Bearer ollama')
    for (const id of ['lmstudio', 'llamacpp', 'jan', 'vllm']) {
      const { body } = await chat(`${id}/m`)
      expect(body).toMatchObject(sampling)
      expect(body).not.toHaveProperty('reasoning_effort')
    }
  })

  it('não limita os provedores na nuvem', async () => {
    const { headers, body } = await chat('openrouter/meta/llama', KEY)
    expect(body).toEqual({ model: 'meta/llama', messages: ask })
    expect(headers).toMatchObject({ authorization: `Bearer ${KEY}`, 'x-title': 'Foz' })
    expect((await chat('gemini/models/gemini-x', KEY)).body.model).toBe('gemini-x')
    expect((await chat('custom/m')).body.model).toBe('m')
  })

  it('exige uma URL http(s), e sempre no custom', () => {
    expect(() => resolveProvider('custom/m')).toThrow('AI_BASE_URL')
    for (const bad of ['localhost:11434/v1', 'file:///etc', 'x'])
      expect(() => resolveProvider('ollama/m', undefined, bad)).toThrow('http://')
  })

  it('recusa provedor desconhecido', () => {
    expect(isProviderId('toString')).toBe(false)
    expect(() => resolveProvider('opencodeServer/m', KEY)).toThrow('Modelo inválido')
  })
})

describe('cli models', () => {
  // Ambiente sem credenciais do Strateegia: o comando não pode depender delas.
  const cli = (args: string[], env: NodeJS.ProcessEnv = {}) =>
    promisify(execFile)(process.execPath, ['src/cli.ts', ...args], { env: { AI_BASE_URL: baseURL, ...env } })

  it('emite os modelos em JSON ou um id por linha', async () => {
    reply = { body: { data: [{ id: 'granite4:350m' }, { id: 'qwen3.5' }] } }
    const { stdout } = await cli(['--json', 'models', 'ollama'])
    expect(
      stdout
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line)),
    ).toEqual([
      {
        type: 'models',
        models: [
          { id: 'granite4:350m', name: 'granite4:350m' },
          { id: 'qwen3.5', name: 'qwen3.5' },
        ],
      },
    ])
    expect((await cli(['models', 'ollama'])).stdout).toBe('granite4:350m\nqwen3.5\n')
  })

  it('emite o erro sem a chave', async () => {
    reply = { status: 401, body: {} }
    const error = await cli(['--json', 'models', 'openai'], { AI_API_KEY: KEY }).catch((e) => e)
    expect(error.code).toBe(1)
    expect(JSON.parse(error.stdout)).toMatchObject({ type: 'error', message: expect.stringContaining('HTTP 401') })
    expect(error.stdout + error.stderr).not.toContain(KEY)
  })

  it('recusa provedor desconhecido', async () => {
    const error = await cli(['--json', 'models', 'nada']).catch((e) => e)
    expect(JSON.parse(error.stdout).message).toContain('Provedor desconhecido')
  })
})
