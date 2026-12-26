// Lê um projeto do Strateegia pelo SDK.
import { Projects, Users } from '@tklsn/strateegia-sdk'
import { setTimeout } from 'node:timers/promises'

/** Contribuição de uma pessoa, sem o nome de quem escreveu. */
export interface Contribution {
  text: string
  agreements: number
  replies: Contribution[]
  /** Escrita por um assistente de IA do Strateegia, e não por uma pessoa. */
  assistant?: boolean
}

export interface Topic {
  question: string
  /** Resultado já consolidado (opções votadas, contagens). Nunca é cortado do briefing. */
  results: string[]
  contributions: Contribution[]
}

export interface Point {
  type: string
  title: string
  description: string
  topics: Topic[]
}

export interface ProjectContent {
  id: string
  title: string
  description: string
  maps: { id: string; title: string; points: Point[] }[]
  /** Pontos que não puderam ser lidos. */
  warnings: string[]
}

export interface ProjectSummary {
  id: string
  title: string
  lab: string
}

type Client = Projects<string>
type ClientConfig = ConstructorParameters<typeof Projects<string>>[0]

const PAGE_SIZE = 100
const CONCURRENCY = 5

/** Texto simples: o editor do Strateegia pode gravar HTML. */
export function plainText(value: string | undefined | null): string {
  return (value ?? '')
    .replace(/<br\s*\/?>|<\/(p|div|li|h\d)>/gi, '\n')
    .replace(/<\/?[a-z][^<>]*>/gi, '')
    .replace(/&nbsp;/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, '&')
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
}

const statusOf = (error: unknown) => (error as { response?: { status?: number } }).response?.status

/** O token não vale mais: é preciso entrar de novo. */
export class SessionExpiredError extends Error {
  constructor() {
    super('A sessão do Strateegia expirou.')
  }
}

/** A API responde 403 tanto para token inválido quanto para falta de permissão; só o primeiro cita o cabeçalho. */
function isExpired(error: unknown): boolean {
  if (statusOf(error) === 401) return true
  const { data } = (error as { response?: { data?: { instructions?: string } } }).response ?? {}
  return statusOf(error) === 403 && /authorization/i.test(data?.instructions ?? '')
}

/** Mensagem segura: o erro do axios carrega os cabeçalhos com a credencial, então nunca é repassado inteiro. */
function describe(error: unknown): string {
  const status = statusOf(error)
  return status ? `HTTP ${status}` : error instanceof Error ? error.message : 'erro desconhecido'
}

export async function signIn(
  email: string,
  password: string,
  askCode: () => Promise<string>,
  { v1 }: Users<unknown> = new Users(),
): Promise<string> {
  const tokens = async (request: Promise<{ data: object }>): Promise<Record<string, string | undefined>> => {
    try {
      return { ...(await request).data }
    } catch (error) {
      throw new Error(`Não foi possível entrar no Strateegia (${describe(error)}).`)
    }
  }

  const basic = Buffer.from(`${email}:${password}`).toString('base64')
  let data = await tokens(v1.signIn({ keep_connected: false }, { headers: { Authorization: `Basic ${basic}` } }))
  if (data.challenge_token) {
    const { challenge_token } = data
    data = await tokens(v1.verifyTwoFactor({ challenge_token, code: await askCode(), trust_device: false }))
  }
  if (!data.access_token) throw new Error('O Strateegia não devolveu um token de acesso.')
  return data.access_token
}

export function createClient(token: string, config: ClientConfig = {}): Client {
  const client = new Projects<string>({
    securityWorker: (t) => ({ headers: { Authorization: `Bearer ${t}` } }),
    timeout: 30_000,
    ...config,
  })
  client.setSecurityData(token)
  client.instance.interceptors.response.use(undefined, (error: unknown) => {
    throw isExpired(error) ? new SessionExpiredError() : error
  })
  return client
}

/** Título, descrição e mapas do projeto, sem o conteúdo dos pontos. */
export async function getProject({ v1 }: Client, projectId: string) {
  try {
    return (await v1.getProjectById(encodeURIComponent(projectId))).data
  } catch (error) {
    if (error instanceof SessionExpiredError) throw error
    throw new Error(`Não foi possível ler o projeto ${projectId} (${describe(error)}).`)
  }
}

export async function listProjects({ v1 }: Client): Promise<ProjectSummary[]> {
  const all: ProjectSummary[] = []
  const seen = new Set<string>()
  for (let page = 0; ; page++) {
    const { data: labs } = await v1.getAllProjectsByUser({ pageable: { page, size: PAGE_SIZE } })
    const fresh = labs.flatMap(({ lab, projects }) =>
      projects
        .filter((p) => !seen.has(p.id))
        .map((p) => ({ id: p.id, title: p.title, lab: lab.name || lab.owner_name })),
    )
    // A resposta não informa o total: acaba quando uma página não traz nada novo.
    if (!fresh.length) return all
    for (const project of fresh) seen.add(project.id)
    all.push(...fresh)
  }
}

interface Author {
  is_assistant?: boolean
  assistant?: boolean
}

interface Comment {
  id?: string
  text: string
  parent_id?: string
  active?: boolean
  agreements?: unknown[]
  author?: Author
}

function contribution(text: string, from: { agreements?: unknown[]; author?: Author }, replies: Contribution[] = []) {
  const assistant = from.author?.is_assistant ?? from.author?.assistant
  return { text, agreements: from.agreements?.length ?? 0, replies, ...(assistant && { assistant }) }
}

/** Lista plana com `parent_id` → árvore, com as mais apoiadas primeiro. */
export function toTree(comments: Comment[]): Contribution[] {
  const active = comments.filter((c) => c.active !== false)
  const ids = new Set(active.map((c) => c.id))
  const children = Map.groupBy(active, (c) => (c.parent_id && ids.has(c.parent_id) ? c.parent_id : ''))
  const build = (parent: string): Contribution[] =>
    (children.get(parent) ?? [])
      .map((c) => contribution(plainText(c.text), c, c.id ? build(c.id) : []))
      .filter((c) => c.text || c.replies.length)
      .sort((a, b) => b.agreements - a.agreements)
  return build('')
}

/** Tira dos textos escritos pela IA do Strateegia os nomes de quem participou do debate. */
export function withoutNames(text: string, authors: { name?: string; username?: string }[]): string {
  const capitalized = (word: string) => word.charAt(0).toUpperCase() + word.slice(1).toLowerCase()
  const names = authors.flatMap(({ name = '', username }) => {
    const parts = name.trim().split(/\s+/)
    const full = parts.join(' ')
    return [
      ...(parts.length > 1 ? [full, full.toLowerCase(), full.toUpperCase(), parts.map(capitalized).join(' ')] : []),
      // Um nome sozinho só com maiúscula: “luz” e “rosa” também são palavras comuns.
      ...parts
        .filter((part) => !/^(das|dos|del|von|van)$/i.test(part))
        .flatMap((part) => [capitalized(part), part.toUpperCase(), ...(/^\p{Lu}/u.test(part) ? [part] : [])]),
      username ? `@${username}` : '',
    ]
  })
  const patterns = [...new Set(names)]
    .filter((name) => name.length > 2)
    .toSorted((a, b) => b.length - a.length)
    .map((name) => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
  if (!patterns.length) return text
  return text.replace(new RegExp(`(?<![\\p{L}\\p{N}])(${patterns.join('|')})(?![\\p{L}\\p{N}])`, 'gu'), 'participante')
}

type Limit = <T>(run: () => Promise<T>) => Promise<T>

/** No máximo `max` execuções ao mesmo tempo; as outras esperam a vez. */
function createLimit(max: number): Limit {
  let active = 0
  const waiting: (() => void)[] = []
  return async (run) => {
    if (active < max) active++
    else await new Promise<void>((resolve) => waiting.push(resolve))
    try {
      return await run()
    } finally {
      const next = waiting.shift()
      if (next) next()
      else active--
    }
  }
}

interface Reading {
  v1: Client['v1']
  /** O projeto usa a IA do Strateegia: pode haver resumos e análises prontos. */
  aiEnabled: boolean
  limit: Limit
  warn: (message: string) => void
}

const RETRY_DELAYS_MS = [500, 1500]

/**
 * Um dado extra: sem ele, o ponto continua útil. A API recusa o que não existe; já uma falha passageira é tentada
 * de novo e avisada, porque muda o briefing.
 */
async function optional<T>(
  { warn }: Reading,
  what: string,
  request: () => Promise<{ data: T }>,
): Promise<T | undefined> {
  for (let attempt = 0; ; attempt++) {
    try {
      return (await request()).data
    } catch (error) {
      if (error instanceof SessionExpiredError) throw error
      const status = statusOf(error)
      if (status && status < 500 && status !== 429) return undefined
      const delay = RETRY_DELAYS_MS[attempt]
      if (delay === undefined) {
        warn(`${what} (${describe(error)})`)
        return undefined
      }
      await setTimeout(delay)
    }
  }
}

/** Resumo e análise que já existem e estão em dia. Só lê: não pede à IA do Strateegia um novo. */
async function debateInsights(reading: Reading, pointId: string, questionId: string): Promise<string[]> {
  const { v1, limit } = reading
  const [summary, analysis] = await Promise.all([
    limit(() => optional(reading, 'resumo da IA do Strateegia', () => v1.getDebateSummary(pointId, questionId))),
    limit(() => optional(reading, 'análise da IA do Strateegia', () => v1.getDebateAnalysis(pointId, questionId))),
  ])
  const results: string[] = []
  if (summary?.summary && !summary.outdated) results.push(`Resumo da IA do Strateegia: ${plainText(summary.summary)}`)
  if (analysis && analysis.outdated === false) {
    // `roles` fica de fora: diz quem motivou e quem criticou.
    if (analysis.summary) results.push(`Análise da IA do Strateegia: ${plainText(analysis.summary)}`)
    for (const text of analysis.propositions ?? []) results.push(`Proposição da IA do Strateegia: ${plainText(text)}`)
    const { rating, quality_of_discussion: quality } = analysis.maturity ?? {}
    const maturity = [rating, quality && plainText(quality)].filter((part) => part !== undefined && part !== '')
    if (maturity.length) results.push(`Maturidade do debate, segundo a IA do Strateegia: ${maturity.join('. ')}`)
  }
  return results
}

async function checkpointComments(v1: Client['v1'], id: string) {
  const items: Comment[] = []
  for (let page = 0; ; page++) {
    const { data } = await v1.getAllCheckpointCommentsByCheckpointId(id, { pageable: { page, size: PAGE_SIZE } })
    items.push(...(data.content ?? []))
    if (data.last !== false || !data.content?.length) return items
  }
}

const DECISIONS = { SECURE: 'segura', TEMERARIOUS: 'temerária', INSECURE: 'insegura' }

type Reader = (reading: Reading, id: string) => Promise<Omit<Point, 'type'>>

const readers: Record<string, { label: string; read: Reader }> = {
  DIVERGENCE: {
    label: 'Ponto de divergência',
    async read(reading, id) {
      const { v1, aiEnabled } = reading
      const [{ data: point }, { data: list }, { data: groups }] = await Promise.all([
        v1.getDivergencePointById1(id),
        v1.getQuestionsDivergencePointById(id),
        v1.getCommentsGroupedByQuestionReport(id),
      ])
      const comments = new Map(groups.map((g) => [g.id, g.comments]))
      const authors = groups.flatMap((g) => g.comments.flatMap((c) => c.author ?? []))
      return {
        title: point.title || point.tool.title,
        description: plainText(point.introduction || point.tool.description),
        topics: await Promise.all(
          list.questions
            .filter((q) => q.active !== false)
            .map(async (q) => {
              const contributions = toTree(comments.get(q.id) ?? [])
              const insights = aiEnabled && contributions.length ? await debateInsights(reading, id, q.id) : []
              return {
                question: plainText(q.question),
                results: insights.map((text) => withoutNames(text, authors).replace(/\s*\n\s*/g, ' ')),
                contributions,
              }
            }),
        ),
      }
    },
  },
  CONVERGENCE: {
    label: 'Ponto de convergência',
    async read({ v1 }, id) {
      const { data: point } = await v1.getConvergencePoint(id)
      return {
        title: point.name || 'Convergência',
        description: point.status === 'OPEN' ? 'Votação ainda aberta.' : '',
        topics: point.questions.map((q) => {
          const consensus = [
            q.convergence_consensus_index !== undefined && `índice de consenso: ${q.convergence_consensus_index}`,
            q.lateo_decision && `decisão ${DECISIONS[q.lateo_decision]}`,
          ].filter(Boolean)
          return {
            question: plainText(q.text),
            results: [
              ...q.options
                .toSorted((a, b) => (b.belief ?? 0) - (a.belief ?? 0))
                .map((o) => plainText(o.text) + (o.belief === undefined ? '' : ` (crença: ${o.belief})`)),
              ...(consensus.length ? [`Avaliação da votação: ${consensus.join('; ')}`] : []),
            ],
            contributions: [],
          }
        }),
      }
    },
  },
  ESSAY: {
    label: 'Ponto de ensaio',
    async read({ v1 }, id) {
      const [{ data: point }, { data: answers }] = await Promise.all([
        v1.getEssayPoint(id),
        v1.getEssayPointResponses(id),
      ])
      return {
        title: point.name,
        description: (point.support_texts ?? []).map(plainText).filter(Boolean).join('\n\n'),
        topics: [
          {
            question: plainText(point.theme),
            results: [],
            contributions: answers.map((a) =>
              contribution(
                [a.title, a.text].map(plainText).filter(Boolean).join(': '),
                a,
                (a.responses ?? []).map((r) => contribution(plainText(r.text), r)),
              ),
            ),
          },
        ],
      }
    },
  },
  CONVERSATION: {
    label: 'Ponto de conversação',
    async read({ v1 }, id) {
      const [{ data: point }, comments] = await Promise.all([v1.getCheckpointById(id), checkpointComments(v1, id)])
      return {
        title: 'Conversação',
        description: '',
        topics: [{ question: plainText(point.description), results: [], contributions: toTree(comments) }],
      }
    },
  },
  NOTICE: {
    label: 'Informe',
    async read({ v1 }, id) {
      const { data: point } = await v1.getNoticePointById(id)
      return { title: point.title || 'Informe', description: plainText(point.description), topics: [] }
    },
  },
  MONITOR: {
    label: 'Ponto de monitoramento',
    async read(reading, id) {
      const { v1 } = reading
      const [{ data: point }, updates = []] = await Promise.all([
        // No SDK, este nome é o do ponto de monitoramento; o de divergência é `getDivergencePointById1`.
        v1.getDivergencePointById(id),
        optional(reading, 'atualizações do monitoramento', () => v1.getStatusCommentsGroupedByStatus(id)),
      ])
      const contributions = updates
        .toSorted((a, b) => (b.created_at ?? '').localeCompare(a.created_at ?? ''))
        .map((u) => {
          const text = [u.created_at?.slice(0, 10), plainText(u.value), plainText(u.message)]
            .filter(Boolean)
            .join(' · ')
          const replies = (u.replies ?? []).filter((r) => r.active !== false && plainText(r.text))
          return contribution(
            text,
            u,
            replies.map((r) => contribution(plainText(r.text), r)),
          )
        })
      return {
        title: point.name,
        description: [
          plainText(point.description),
          'goal' in point && point.goal !== undefined && `Meta: ${point.goal}`,
          point.conclusion_date && `Prazo: ${point.conclusion_date.slice(0, 10)}`,
        ]
          .filter(Boolean)
          .join('\n'),
        topics: contributions.length ? [{ question: 'Atualizações', results: [], contributions }] : [],
      }
    },
  },
  STATUS: {
    label: 'Ponto de status',
    async read({ v1 }, id) {
      const [{ data: point }, { data: answered }] = await Promise.all([v1.getById3(id), v1.responses(id)])
      const answers = answered.responses.flatMap((r) => r.answered_questions.map((q) => q.answer))
      return {
        title: point.name,
        description: plainText(point.description),
        topics: point.questions
          .toSorted((a, b) => a.order - b.order)
          .map((q) => {
            const own = answers.filter((a) => a.question_id === q.id)
            return {
              question: plainText(q.text),
              results: (q.options ?? []).map(
                (o) => `${plainText(o.label)}: ${own.filter((a) => a.selected_option_ids?.includes(o.id)).length}`,
              ),
              contributions: own.map((a) => contribution(plainText(a.text), {})).filter((a) => a.text),
            }
          }),
      }
    },
  },
}

/** Lê o projeto e os mapas (todos, ou só os de `mapIds`). Um ponto ilegível vira aviso; o resto continua. */
export async function readProject(client: Client, projectId: string, mapIds: string[] = []): Promise<ProjectContent> {
  const project = await getProject(client, projectId)

  const missing = mapIds.filter((id) => !project.maps.some((m) => m.id === id))
  if (missing.length) throw new Error(`Mapa não encontrado no projeto: ${missing.join(', ')}`)

  const warnings: string[] = []
  const reading: Reading = {
    v1: client.v1,
    aiEnabled: project.ai_enabled,
    limit: createLimit(CONCURRENCY),
    warn: (message) => warnings.push(message),
  }
  const maps: ProjectContent['maps'] = []
  for (const { id, title } of project.maps.filter((m) => !mapIds.length || mapIds.includes(m.id))) {
    const response = await client.v1.getMapById(id).catch((error: unknown) => {
      if (error instanceof SessionExpiredError) throw error
      warnings.push(`Mapa "${title}": ${describe(error)}`)
    })
    if (!response) continue

    const visible = response.data.points
      .filter((p) => p.visible)
      .toSorted((a, b) => a.position.row - b.position.row || a.position.col - b.position.col)
    const points: Point[] = []
    for (let i = 0; i < visible.length; i += CONCURRENCY) {
      const batch = await Promise.all(
        visible.slice(i, i + CONCURRENCY).map(async (p) => {
          const reader = readers[p.point_type]
          if (!reader) {
            warnings.push(`Mapa "${title}": tipo de ponto desconhecido (${p.point_type})`)
            return
          }
          try {
            return { type: reader.label, ...(await reader.read(reading, p.id)) }
          } catch (error) {
            if (error instanceof SessionExpiredError) throw error
            warnings.push(`Mapa "${title}", ${reader.label} ${p.id}: ${describe(error)}`)
          }
        }),
      )
      points.push(...batch.filter((p) => p !== undefined))
    }
    maps.push({ id, title, points })
  }
  return { id: projectId, title: project.title, description: plainText(project.description), maps, warnings }
}
