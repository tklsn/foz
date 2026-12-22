// Lê um projeto do Strateegia. O SDK cuida de URL, autenticação e transporte; os caminhos são chamados
// diretamente porque os nomes dos métodos gerados mudam entre versões do SDK (ex.: `getById3`).
import { Projects, Users } from '@tklsn/strateegia-sdk'

/** Contribuição de uma pessoa, sem o nome de quem escreveu. */
export interface Contribution {
  text: string
  agreements: number
  replies: Contribution[]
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

type Get = <T>(path: string, query?: Record<string, unknown>) => Promise<T>

interface HttpClient {
  request<T>(params: object): Promise<{ data: T }>
}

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
  if (error instanceof SessionExpiredError || statusOf(error) === 401) return true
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
  users: HttpClient = new Users() as unknown as HttpClient,
): Promise<string> {
  const post = async (path: string, body: object, headers?: Record<string, string>) => {
    try {
      const { data } = await users.request<Record<string, string>>({
        path,
        method: 'POST',
        body,
        type: 'application/json',
        headers,
      })
      return data
    } catch (error) {
      throw new Error(`Não foi possível entrar no Strateegia (${describe(error)}).`)
    }
  }

  let data = await post(
    '/v1/auth/signin',
    { keep_connected: false },
    { Authorization: `Basic ${Buffer.from(`${email}:${password}`).toString('base64')}` },
  )
  if (data.challenge_token) {
    const code = await askCode()
    data = await post('/v1/auth/2fa/verify', { challenge_token: data.challenge_token, code, trust_device: false })
  }
  if (!data.access_token) throw new Error('O Strateegia não devolveu um token de acesso.')
  return data.access_token
}

export function createGet(token: string): Get {
  const client = new Projects<string>({
    securityWorker: (t) => ({ headers: { Authorization: `Bearer ${t}` } }),
    timeout: 30_000,
  })
  client.setSecurityData(token)
  return async <T>(path: string, query?: Record<string, unknown>) => {
    try {
      return (await client.request<T>({ path, method: 'GET', query, secure: true })).data
    } catch (error) {
      throw isExpired(error) ? new SessionExpiredError() : error
    }
  }
}

interface RawProject {
  title: string
  description?: string
  maps: { id: string; title: string }[]
}

/** Título, descrição e mapas do projeto, sem o conteúdo dos pontos. */
export function getProject(get: Get, projectId: string): Promise<RawProject> {
  return get<RawProject>(`/v1/project/${encodeURIComponent(projectId)}`).catch((error: unknown) => {
    if (isExpired(error)) throw new SessionExpiredError()
    throw new Error(`Não foi possível ler o projeto ${projectId} (${describe(error)}).`)
  })
}

export async function listProjects(get: Get): Promise<ProjectSummary[]> {
  const all: ProjectSummary[] = []
  const seen = new Set<string>()
  for (let page = 0; ; page++) {
    const labs = await get<{ lab: { name?: string; owner_name: string }; projects: { id: string; title: string }[] }[]>(
      '/v1/project',
      { page, size: PAGE_SIZE },
    )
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

interface RawComment {
  id: string
  text: string
  parent_id?: string
  active?: boolean
  agreements?: unknown[]
}

/** Lista plana com `parent_id` → árvore, com as mais apoiadas primeiro. */
export function toTree(comments: RawComment[]): Contribution[] {
  const active = comments.filter((c) => c.active !== false)
  const ids = new Set(active.map((c) => c.id))
  const children = Map.groupBy(active, (c) => (c.parent_id && ids.has(c.parent_id) ? c.parent_id : ''))
  const build = (parent: string): Contribution[] =>
    (children.get(parent) ?? [])
      .map((c) => ({ text: plainText(c.text), agreements: c.agreements?.length ?? 0, replies: build(c.id) }))
      .filter((c) => c.text || c.replies.length)
      .sort((a, b) => b.agreements - a.agreements)
  return build('')
}

async function allPages<T>(get: Get, path: string): Promise<T[]> {
  const items: T[] = []
  for (let page = 0; ; page++) {
    const data = await get<{ content?: T[]; last?: boolean }>(path, { page, size: PAGE_SIZE })
    items.push(...(data.content ?? []))
    if (data.last !== false || !data.content?.length) return items
  }
}

type Reader = (get: Get, id: string) => Promise<Omit<Point, 'type'>>

const readers: Record<string, { label: string; read: Reader }> = {
  DIVERGENCE: {
    label: 'Ponto de divergência',
    async read(get, id) {
      const base = `/v1/divergence-point/${id}`
      const [point, { questions }, groups] = await Promise.all([
        get<{ title?: string; introduction?: string; tool: { title: string; description?: string } }>(base),
        get<{ questions: { id: string; question: string; active?: boolean }[] }>(`${base}/question`),
        get<{ id: string; comments: RawComment[] }[]>(`${base}/comment/report`),
      ])
      const comments = new Map(groups.map((g) => [g.id, g.comments]))
      return {
        title: point.title || point.tool.title,
        description: plainText(point.introduction || point.tool.description),
        topics: questions
          .filter((q) => q.active !== false)
          .map((q) => ({
            question: plainText(q.question),
            results: [],
            contributions: toTree(comments.get(q.id) ?? []),
          })),
      }
    },
  },
  CONVERGENCE: {
    label: 'Ponto de convergência',
    async read(get, id) {
      const point = await get<{
        name?: string
        status: string
        questions: { text: string; options: { text: string; belief?: number }[] }[]
      }>(`/v1/convergence-point/${id}`)
      return {
        title: point.name || 'Convergência',
        description: point.status === 'OPEN' ? 'Votação ainda aberta.' : '',
        topics: point.questions.map((q) => ({
          question: plainText(q.text),
          results: q.options
            .toSorted((a, b) => (b.belief ?? 0) - (a.belief ?? 0))
            .map((o) => plainText(o.text) + (o.belief === undefined ? '' : ` (crença: ${o.belief})`)),
          contributions: [],
        })),
      }
    },
  },
  ESSAY: {
    label: 'Ponto de ensaio',
    async read(get, id) {
      const [point, answers] = await Promise.all([
        get<{ name: string; theme: string; support_texts?: string[] }>(`/v1/essay-point/${id}`),
        get<
          {
            title?: string
            text: string
            agreements?: unknown[]
            responses?: { text: string; agreements?: unknown[] }[]
          }[]
        >(`/v1/essay-point/${id}/responses`),
      ])
      return {
        title: point.name,
        description: (point.support_texts ?? []).map(plainText).filter(Boolean).join('\n\n'),
        topics: [
          {
            question: plainText(point.theme),
            results: [],
            contributions: answers.map((a) => ({
              text: [a.title, a.text].map(plainText).filter(Boolean).join(': '),
              agreements: a.agreements?.length ?? 0,
              replies: (a.responses ?? []).map((r) => ({
                text: plainText(r.text),
                agreements: r.agreements?.length ?? 0,
                replies: [],
              })),
            })),
          },
        ],
      }
    },
  },
  CONVERSATION: {
    label: 'Ponto de conversação',
    async read(get, id) {
      const [point, comments] = await Promise.all([
        get<{ description: string }>(`/v1/checkpoint/${id}`),
        allPages<RawComment>(get, `/v1/checkpoint/${id}/comment`),
      ])
      return {
        title: 'Conversação',
        description: '',
        topics: [{ question: plainText(point.description), results: [], contributions: toTree(comments) }],
      }
    },
  },
  NOTICE: {
    label: 'Informe',
    async read(get, id) {
      const point = await get<{ title?: string; description: string }>(`/v1/notice-point/${id}`)
      return { title: point.title || 'Informe', description: plainText(point.description), topics: [] }
    },
  },
  MONITOR: {
    label: 'Ponto de monitoramento',
    async read(get, id) {
      const point = await get<{ name: string; description: string; conclusion_date?: string; goal?: number }>(
        `/v1/monitor-point/${id}`,
      )
      return {
        title: point.name,
        description: [
          plainText(point.description),
          point.goal !== undefined && `Meta: ${point.goal}`,
          point.conclusion_date && `Prazo: ${point.conclusion_date.slice(0, 10)}`,
        ]
          .filter(Boolean)
          .join('\n'),
        topics: [],
      }
    },
  },
  STATUS: {
    label: 'Ponto de status',
    async read(get, id) {
      const base = `/v1/status-point/${id}`
      const [point, { responses }] = await Promise.all([
        get<{
          name: string
          description?: string
          questions: { id: string; order: number; text: string; options?: { id: string; label: string }[] }[]
        }>(base),
        get<{
          responses: {
            answered_questions: { answer: { question_id: string; selected_option_ids?: string[]; text?: string } }[]
          }[]
        }>(`${base}/answer/responses`),
      ])
      const answers = responses.flatMap((r) => r.answered_questions.map((q) => q.answer))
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
              contributions: own
                .map((a) => ({ text: plainText(a.text), agreements: 0, replies: [] }))
                .filter((a) => a.text),
            }
          }),
      }
    },
  },
}

/** Lê o projeto e os mapas (todos, ou só os de `mapIds`). Um ponto ilegível vira aviso; o resto continua. */
export async function readProject(get: Get, projectId: string, mapIds: string[] = []): Promise<ProjectContent> {
  const project = await getProject(get, projectId)

  const missing = mapIds.filter((id) => !project.maps.some((m) => m.id === id))
  if (missing.length) throw new Error(`Mapa não encontrado no projeto: ${missing.join(', ')}`)

  const warnings: string[] = []
  const maps: ProjectContent['maps'] = []
  for (const { id, title } of project.maps.filter((m) => !mapIds.length || mapIds.includes(m.id))) {
    const map = await get<{
      points: { id: string; point_type: string; visible: boolean; position: { row: number; col: number } }[]
    }>(`/v1/map/${id}`).catch((error: unknown) => {
      if (isExpired(error)) throw new SessionExpiredError()
      warnings.push(`Mapa "${title}": ${describe(error)}`)
    })
    if (!map) continue

    const visible = map.points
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
            return { type: reader.label, ...(await reader.read(get, p.id)) }
          } catch (error) {
            if (isExpired(error)) throw new SessionExpiredError()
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
