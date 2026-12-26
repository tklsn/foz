import { createState, exportProject, importProject } from '@tklsn/generation-core'
import { Users } from '@tklsn/strateegia-sdk'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { buildBriefing, hasContent } from '../src/briefing.ts'
import { importFile, STATE_FILE } from '../src/deliverables.ts'
import { findApiKey, generate, resolveProvider, type Step } from '../src/generate.ts'
import { signInWithApp } from '../src/login.ts'
import { mock } from './mock.ts'
import {
  createClient,
  getProject,
  listProjects,
  plainText,
  readProject,
  SessionExpiredError,
  signIn,
  toTree,
  withoutNames,
} from '../src/strateegia.ts'

const position = (col: number) => ({ row: 0, col })
const author = { id: 'u', name: 'Fulana de Tal', username: 'fulana' }

const API: Record<string, unknown> = {
  '/v1/project/p1': {
    title: 'Horta Urbana',
    description: '<p>Hortas &amp; vizinhos</p>',
    maps: [
      { id: 'm1', title: 'Descoberta' },
      { id: 'm2', title: 'Vazio' },
    ],
  },
  '/v1/map/m2': { points: [] },
  '/v1/map/m1': {
    points: [
      { id: 'c1', point_type: 'CONVERGENCE', visible: true, position: position(2) },
      { id: 'd1', point_type: 'DIVERGENCE', visible: true, position: position(1) },
      { id: 'd2', point_type: 'DIVERGENCE', visible: false, position: position(3) },
      { id: 's1', point_type: 'STATUS', visible: true, position: position(4) },
      { id: 'e1', point_type: 'ESSAY', visible: true, position: position(5) },
      { id: 'k1', point_type: 'CONVERSATION', visible: true, position: position(6) },
      { id: 'n1', point_type: 'NOTICE', visible: true, position: position(7) },
      { id: 'o1', point_type: 'MONITOR', visible: true, position: position(8) },
      { id: 'broken', point_type: 'NOTICE', visible: true, position: position(9) },
    ],
  },
  '/v1/divergence-point/d1': { tool: { title: 'Personas', description: 'Quem usa?' } },
  '/v1/divergence-point/d1/question': {
    questions: [
      { id: 'q1', question: 'Quem são os usuários?' },
      { id: 'q2', question: 'Inativa', active: false },
    ],
  },
  '/v1/divergence-point/d1/comment/report': [
    {
      id: 'q1',
      comments: [
        { id: 'a', text: 'Moradores', author, agreements: [] },
        { id: 'b', text: 'Escolas', author, agreements: [{}, {}] },
        { id: 'c', text: 'Públicas primeiro', parent_id: 'b', author, agreements: [] },
        { id: 'x', text: 'Apagado', active: false, author, agreements: [] },
      ],
    },
  ],
  '/v1/convergence-point/c1': {
    name: 'Prioridade',
    status: 'CLOSED',
    questions: [
      {
        text: 'Por onde começar?',
        options: [
          { text: 'Web', belief: 0.2 },
          { text: 'Celular', belief: 0.8 },
        ],
      },
    ],
  },
  '/v1/status-point/s1': {
    name: 'Pesquisa',
    questions: [
      { id: 'sq2', order: 2, text: 'Por quê?', options: [] },
      {
        id: 'sq1',
        order: 1,
        text: 'Usaria?',
        options: [
          { id: 'yes', label: 'Sim' },
          { id: 'no', label: 'Não' },
        ],
      },
    ],
  },
  '/v1/status-point/s1/answer/responses': {
    responses: [
      {
        answered_questions: [
          { answer: { question_id: 'sq1', selected_option_ids: ['yes'] } },
          { answer: { question_id: 'sq2', text: 'É perto' } },
        ],
      },
    ],
  },
  '/v1/essay-point/e1': { name: 'Ensaio', theme: 'Futuro da horta', support_texts: ['Leia antes'] },
  '/v1/essay-point/e1/responses': [{ title: 'Minha visão', text: 'Tudo verde', author, agreements: [], responses: [] }],
  '/v1/checkpoint/k1': { description: 'Reunião inicial' },
  '/v1/checkpoint/k1/comment?0': { content: [{ id: '1', text: 'Página um' }], last: false },
  '/v1/checkpoint/k1/comment?1': { content: [{ id: '2', text: 'Página dois' }], last: true },
  '/v1/notice-point/n1': { title: 'Aviso', description: 'Prazo curto' },
  '/v1/monitor-point/o1': { name: 'Mudas', description: 'Plantar', goal: 50, conclusion_date: '2027-01-31T00:00:00' },
}

const httpError = (status: number) => Object.assign(new Error('Bearer segredo'), { response: { status } })
type Answer = (path: string, page?: number) => unknown
const answer: Answer = (path, page) => {
  const key = page === undefined ? path : `${path}?${page}`
  if (!(key in API)) throw httpError(403)
  return API[key]
}
/** O cliente de verdade do SDK, com as respostas dadas por `reply` no lugar da rede. */
const client = (reply: Answer = answer) =>
  createClient('t', {
    adapter: async (config) => {
      const data = reply(config.url!, config.params?.pageable?.page)
      return { data, status: 200, statusText: 'OK', headers: {}, config }
    },
  })
/** As respostas de sempre, com algumas trocadas ou acrescentadas. */
const having = (changes: Record<string, unknown>) =>
  client((path, page) => (path in changes ? changes[path] : answer(path, page)))

describe('leitura do Strateegia', () => {
  it('lê todos os tipos de ponto na ordem do mapa, sem nomes de autores', async () => {
    const project = await readProject(client(), 'p1')
    expect(project.warnings).toEqual(['Mapa "Descoberta", Informe broken: HTTP 403'])
    const { text, omitted } = buildBriefing(project, 60_000)
    expect(omitted).toBe(0)
    expect(text).toMatchSnapshot()
    expect(text).not.toContain('Fulana')
    expect(text).not.toContain('Apagado')
  })

  it('filtra por mapa e recusa mapa de outro projeto', async () => {
    const project = await readProject(client(), 'p1', ['m2'])
    expect(project.maps.map((m) => m.id)).toEqual(['m2'])
    expect(hasContent(project)).toBe(false)
    await expect(readProject(client(), 'p1', ['zzz'])).rejects.toThrow('zzz')
  })

  it('não expõe a credencial que vem no erro HTTP', async () => {
    const error = await readProject(client(), 'outro').catch((e: Error) => e)
    expect((error as Error).message).toBe('Não foi possível ler o projeto outro (HTTP 403).')
  })

  it('para quando a sessão expira no meio da leitura', async () => {
    const expired = client((path, page) => {
      if (path.includes('notice-point')) throw httpError(401)
      return answer(path, page)
    })
    await expect(readProject(expired, 'p1')).rejects.toThrow('sessão')
  })

  it('distingue sessão vencida de projeto ilegível', async () => {
    const failing = (status: number, data?: object) =>
      client(() => {
        throw { response: { status, data } }
      })
    await expect(getProject(failing(401), 'p')).rejects.toThrow(SessionExpiredError)
    await expect(getProject(failing(404), 'p')).rejects.toThrow('HTTP 404')
    await expect(getProject(failing(403), 'p')).rejects.toThrow('HTTP 403')
    const invalidToken = failing(403, { instructions: 'Check authorization field in header' })
    await expect(getProject(invalidToken, 'p')).rejects.toThrow(SessionExpiredError)
  })

  it('lista os projetos até uma página sem novidades', async () => {
    const page = [{ lab: { owner_name: 'Ana' }, projects: [{ id: 'p1', title: 'Horta' }] }]
    // Mesmo que o servidor ignore a paginação e repita a página, termina.
    expect(await listProjects(client(() => page))).toEqual([{ id: 'p1', title: 'Horta', lab: 'Ana' }])
  })

  it('inclui resumos em dia, consenso, monitoramento e a marca de assistente', async () => {
    const question = '/v1/divergence-point/d1/question/q1'
    const report = structuredClone(API['/v1/divergence-point/d1/comment/report']) as any[]
    report[0].comments[0].author = { ...author, name: 'Robô', is_assistant: true }
    const project = await readProject(
      having({
        '/v1/project/p1': { ...(API['/v1/project/p1'] as object), ai_enabled: true },
        '/v1/divergence-point/d1/comment/report': report,
        [`${question}/summary`]: { summary: 'Fulana de Tal e @fulana\nquerem escolas', outdated: false },
        [`${question}/analysis`]: {
          outdated: false,
          propositions: ['Começar por escolas, disse Fulana'],
          roles: { motivators: ['Fulana de Tal'] },
          maturity: { rating: 4 },
        },
        '/v1/convergence-point/c1': {
          status: 'CLOSED',
          questions: [{ text: 'X?', options: [], convergence_consensus_index: 0.7, lateo_decision: 'SECURE' }],
        },
        '/v1/monitor-point/o1/comments': [
          { value: '10', message: 'Início', created_at: '2027-01-01T10:00:00', agreements: [], author },
          {
            value: '30',
            message: 'Metade',
            created_at: '2027-01-15T10:00:00',
            agreements: [{}],
            author,
            replies: [{ text: 'Ótimo', agreements: [], author }],
          },
        ],
      }),
      'p1',
    )
    const { text } = buildBriefing(project)
    expect(text).toContain('- Moradores [assistente de IA]\n')
    expect(text).toContain('- Resumo da IA do Strateegia: participante e participante querem escolas\n')
    expect(text).toContain('- Proposição da IA do Strateegia: Começar por escolas, disse participante\n')
    expect(text).toContain('segundo a IA do Strateegia: 4\n')
    expect(text).toContain('- Avaliação da votação: índice de consenso: 0.7; decisão segura\n')
    expect(text).toContain('- 2027-01-15 · 30 · Metade [1 apoio]\n  - Ótimo\n- 2027-01-01 · 10 · Início')
    expect(text).not.toMatch(/fulana/i)
  })

  it('só pede resumos se o projeto usa a IA, e ignora os desatualizados', async () => {
    const asked: string[] = []
    const reading = (ai_enabled: boolean) =>
      client((path, page) => {
        if (path === '/v1/project/p1') return { ...(API[path] as object), ai_enabled }
        if (!/\/(summary|analysis)$/.test(path)) return answer(path, page)
        asked.push(path)
        return { summary: 'velho', outdated: true }
      })
    await readProject(reading(false), 'p1')
    expect(asked).toEqual([])
    const project = await readProject(reading(true), 'p1')
    // Só a pergunta ativa que tem contribuições.
    expect(asked).toHaveLength(2)
    expect(buildBriefing(project).text).not.toContain('velho')
  })

  it('tenta de novo uma falha passageira nos dados extras e avisa se ela continuar', async () => {
    const failing = (times: number) =>
      client((path, page) => {
        if (path !== '/v1/monitor-point/o1/comment-status' && !path.includes('o1/')) return answer(path, page)
        if (times-- > 0) throw httpError(500)
        return [{ value: '10', message: 'Início', agreements: [], replies: [] }]
      })
    const recovered = await readProject(failing(1), 'p1')
    expect(buildBriefing(recovered).text).toContain('Início')
    expect(recovered.warnings).toHaveLength(1)
    const failed = await readProject(failing(9), 'p1')
    expect(failed.warnings).toContain('atualizações do monitoramento (HTTP 500)')
  })

  it('tira nomes inteiros, sem mexer em pedaços de palavras', () => {
    expect(withoutNames('Ana e Anabela; Ana Luz.', [{ name: 'Ana Luz' }])).toBe('participante e Anabela; participante.')
    expect(withoutNames('nada', [])).toBe('nada')
    const maria = [{ name: 'maria da Luz Silva', username: 'mari' }]
    expect(withoutNames('Silva, MARIA e @mari pedem luz da rua; maria da luz silva concorda', maria)).toBe(
      'participante, participante e participante pedem luz da rua; participante concorda',
    )
  })

  it('resolve respostas órfãs e HTML', () => {
    expect(toTree([{ id: '1', text: 'a', parent_id: 'sumiu' }])).toHaveLength(1)
    expect(plainText('<p>a &lt;b&gt;</p><p>1 < 2</p>')).toBe('a <b>\n1 < 2')
  })
})

describe('login', () => {
  const users = (...answers: object[]) => {
    const calls: { url?: string; headers: Record<string, unknown>; body: any }[] = []
    const api = new Users({
      adapter: async (config) => {
        calls.push({ url: config.url, headers: config.headers, body: JSON.parse(config.data) })
        return { data: answers.shift(), status: 200, statusText: 'OK', headers: {}, config }
      },
    })
    return { calls, api }
  }

  it('entra com e-mail e senha', async () => {
    const { api, calls } = users({ access_token: 't' })
    expect(await signIn('a@b.c', 'x', async () => '', api)).toBe('t')
    expect(calls[0]!.headers.Authorization).toBe(`Basic ${btoa('a@b.c:x')}`)
  })

  it('pede o código na verificação em duas etapas', async () => {
    const { api, calls } = users({ challenge_token: 'c' }, { access_token: 't' })
    expect(await signIn('a', 'x', async () => '123456', api)).toBe('t')
    expect(calls[1]!.body).toEqual({ challenge_token: 'c', code: '123456', trust_device: false })
  })

  it('usa o token da janela e explica quando não há um', async () => {
    const window = (code: number, stdout = '', stderr = '') => signInWithApp(async () => ({ code, stdout, stderr }))
    expect(await window(0, 't\n')).toBe('t')
    await expect(window(2)).rejects.toThrow('Login cancelado')
    await expect(window(0)).rejects.toThrow('Login cancelado')
    await expect(window(1, '', 'sem rede')).rejects.toThrow('sem rede')
  })
})

describe('limite do briefing', () => {
  it('mantém as mais apoiadas e conta as omitidas', () => {
    const contributions = Array.from({ length: 20 }, (_, i) => ({
      text: `ideia ${i} ${'x'.repeat(200)}`,
      agreements: 20 - i,
      replies: [],
    }))
    const topics = [{ question: 'O quê?', results: ['Celular'], contributions }]
    const points = [{ type: 'Ponto', title: 'T', description: '', topics }]
    const project = { id: 'p', title: 'P', description: '', maps: [{ id: 'm', title: 'M', points }], warnings: [] }

    expect(buildBriefing(project).omitted).toBe(0)
    const { text, omitted } = buildBriefing(project, 2_000)
    expect(text.length).toBeLessThanOrEqual(2_000)
    expect(text.length).toBeGreaterThan(1_700)
    expect(text.match(/ideia \d+/g)).toHaveLength(20 - omitted)
    expect(text).toContain('ideia 0 ')
    expect(text).toContain(`(mais ${omitted} omitidas)`)
    expect(text).toContain('Celular')
    expect(() => buildBriefing(project, 10)).toThrow('--max-chars')
  })
})

describe('geração', () => {
  let dir: string
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'entregaveis-'))
  })
  afterEach(() => rmSync(dir, { recursive: true, force: true }))

  const input = (provider = mock()) => ({
    dir,
    title: 'Horta Urbana',
    briefing: 'material',
    language: 'pt-BR',
    provider,
    providerName: 'openai',
    model: 'teste',
    retryDelayMs: 0,
  })

  it('grava os entregáveis e um arquivo que os outros apps importam', async () => {
    const progress: Step[][] = []
    const { state, files, failed } = await generate({ ...input(), onSteps: (steps) => progress.push(steps) })
    expect(failed).toEqual([])
    expect(progress[0]!.map((s) => s.name)).toEqual(expect.arrayContaining(['Contexto', 'Requisitos', 'Épicos']))
    expect(progress[0]!.every((s) => s.status === 'pending')).toBe(true)
    expect(progress.some((steps) => steps.some((s) => s.status === 'running'))).toBe(true)
    expect(progress.at(-1)!.every((s) => s.status === 'done')).toBe(true)
    expect(progress.at(-1)!).toHaveLength(9 + 2 * state.epics.length)
    for (const file of files) expect(existsSync(join(dir, file)), file).toBe(true)
    expect(files).toEqual(
      expect.arrayContaining([
        '02-requisitos.md',
        '05-arquitetura.md',
        'personas.md',
        'roadmap.md',
        'decisoes.md',
        STATE_FILE,
      ]),
    )
    expect(files.some((f) => f.startsWith('epicos/01-'))).toBe(true)

    const json = readFileSync(join(dir, STATE_FILE), 'utf8')
    expect(JSON.parse(json)).toMatchObject({ schemaVersion: 4, source: { app: 'foz', projectId: state.id } })
    const copy = importProject(json)
    expect(copy.title).toBe('Horta Urbana')
    expect(Object.keys(copy.documents)).toHaveLength(5)
    expect(Object.keys(copy.extras!)).toEqual(['personas', 'roadmap', 'decisoes'])
    expect(copy.epics).toHaveLength(state.epics.length)
  })

  it('continua de onde parou, sem refazer o que já está pronto', async () => {
    let down = true
    const flaky = mock()
    const original = flaky.chatWithTool.bind(flaky)
    let calls = 0
    const wrap =
      (fn: any) =>
      async (...args: any[]) => {
        if (down && ++calls > 2) throw new Error('fora do ar')
        return fn(...args)
      }
    flaky.chatWithTool = wrap(original)
    const first = await generate(input(flaky))
    expect(first.failed.length).toBeGreaterThan(0)
    const done = first.state.documents.expandedPrompt
    expect(done).toBeDefined()

    down = false
    const log: string[] = []
    const second = await generate({ ...input(flaky), log: (m) => log.push(m) })
    expect(second.failed).toEqual([])
    expect(second.state.id).toBe(first.state.id)
    expect(second.state.documents.expandedPrompt).toEqual(done)
  })

  it('não sobrescreve a geração quando o projeto mudou, a não ser com fresh', async () => {
    await generate(input())
    const before = readFileSync(join(dir, STATE_FILE), 'utf8')
    await expect(generate({ ...input(), briefing: 'outro' })).rejects.toThrow('--fresh')
    expect(readFileSync(join(dir, STATE_FILE), 'utf8')).toBe(before)
    expect(readFileSync(join(dir, '00-briefing.md'), 'utf8')).toBe('material\n')
    expect((await generate({ ...input(), briefing: 'outro', fresh: true })).state.prompt).toBe('outro')
  })

  it('usa a chave do provedor que está no shell', () => {
    const env = { OPENAI_API_KEY: 'shell' }
    expect(findApiKey('openai/m', env)).toBe('shell')
    expect(findApiKey('anthropic/m', env)).toBeUndefined()
    expect(findApiKey('openai/m', { ...env, AI_API_KEY: 'env' })).toBe('env')
    expect(findApiKey('openai/m', { ...env, AI_BASE_URL: 'https://outra' })).toBeUndefined()
  })

  it('gera vários épicos ao mesmo tempo, até o limite', async () => {
    let active = 0
    let max = 0
    const provider = mock({
      epics: ['A', 'B', 'C'],
      before: async () => {
        max = Math.max(max, ++active)
        await new Promise((r) => setTimeout(r, 5))
        active--
      },
    })
    const { state, failed } = await generate({ ...input(provider), concurrency: 2 })
    expect(max).toBe(2)
    expect(failed).toEqual([])
    expect(state.epics.map((e) => e.name)).toEqual(['A', 'B', 'C'])
  })

  it('valida provedor, modelo e chave', () => {
    expect(resolveProvider('openrouter/meta/llama', 'k')).toMatchObject({
      providerName: 'openrouter',
      model: 'meta/llama',
      concurrency: 9,
    })
    expect(resolveProvider('ollama/granite4:350m')).toMatchObject({ model: 'granite4:350m', concurrency: 1 })
    expect(() => resolveProvider('openai/x')).toThrow('AI_API_KEY')
    for (const bad of ['', 'gpt', 'toString/x', 'openai/'])
      expect(() => resolveProvider(bad, 'k')).toThrow('Modelo inválido')
  })
})

describe('importar um projeto de outro app', () => {
  it('grava os entregáveis e as decisões, sem mexer no arquivo nem sobrescrever outro projeto', () => {
    const base = mkdtempSync(join(tmpdir(), 'foz-'))
    try {
      const state = createState({ title: 'Loja', prompt: 'Uma loja' })
      state.epics = [
        {
          id: 'e',
          name: 'Vendas',
          description: 'd',
          features: [],
          status: {},
          userStories: [{ id: 's', title: 'Comprar', description: 'd', priority: 'must' }],
        },
      ]
      state.support = {
        decisions: [
          {
            id: 'd',
            question: 'Qual banco?',
            state: 'DECIDED',
            chosenOptionId: 'o',
            justification: 'conhecido',
            options: [{ id: 'o', label: 'Postgres', origin: 'USER', inMatrix: true }],
            criteria: [],
            scores: [],
          },
        ],
        assumptions: [],
        risks: [],
      }
      const text = JSON.stringify(exportProject(state, 'sofia'))
      const file = join(base, 'loja.json')
      writeFileSync(file, text)
      const dirFor = (title: string) => join(base, title)

      const { dir } = importFile(file, dirFor)
      const read = (name: string) => readFileSync(join(dir, name), 'utf8')
      expect(read('00-briefing.md')).toBe('Uma loja\n')
      expect(read('epicos/01-vendas.md')).toContain('### Comprar')
      expect(read('decisoes.md')).toContain('- Postgres (**escolhida**)')
      expect(read('README.md')).toContain('(decisoes.md)')
      expect(read(STATE_FILE)).toBe(text)
      expect(() => importFile(file, dirFor)).toThrow(/Já existe/)
      expect(importFile(file, dirFor, true).dir).toBe(dir)
    } finally {
      rmSync(base, { recursive: true })
    }
  })
})
