// Grava os entregáveis: Markdown para ler e `.deck.json` para abrir no D.E.C.K ou no Sofia.
import {
  artifactToMarkdown,
  exportProject,
  ExportV1Schema,
  importProject,
  type DecisionSupport,
  type DocumentKind,
  type Epic,
  type ExportV1,
  type PipelineState,
} from '@tklsn/generation-core'
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

export const STATE_FILE = 'projeto.deck.json'

export const DOCUMENTS: [DocumentKind, string, string][] = [
  ['expandedPrompt', '01-contexto.md', 'Contexto'],
  ['requirementDocument', '02-requisitos.md', 'Requisitos'],
  ['projectPlan', '03-plano.md', 'Plano do projeto'],
  ['projectScope', '04-escopo.md', 'Escopo'],
  ['projectArchitecture', '05-arquitetura.md', 'Arquitetura'],
]

export const slugify = (text: string) =>
  text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 60)
    .replace(/-$/, '')

/** Formato v1: o D.E.C.K (generation-core 0.1) só lê esse; o Sofia (0.2) lê os dois. */
export function toExportV1(state: PipelineState): ExportV1 {
  const { exportedAt, project, generation, status, artifacts, epics } = exportProject(state)
  const file = {
    schemaVersion: 1,
    exportedAt,
    project,
    generation: { provider: generation.provider, model: generation.model, promptsVersion: generation.promptsVersion },
    status,
    artifacts: artifacts.map((a) => ({ ...a, content: JSON.stringify(a.content) })),
    epics: epics.map((e) => ({ ...e, bdd: e.bdd && JSON.stringify(e.bdd) })),
  }
  return ExportV1Schema.parse(JSON.parse(JSON.stringify(file)))
}

/** Grava em arquivo temporário e renomeia: uma interrupção não corrompe o progresso salvo. */
export function saveState(dir: string, state: PipelineState) {
  mkdirSync(dir, { recursive: true })
  const target = join(dir, STATE_FILE)
  writeFileSync(`${target}.tmp`, JSON.stringify(toExportV1(state), null, 2))
  renameSync(`${target}.tmp`, target)
}

function epicMarkdown(epic: Epic): string {
  const lines = [`# ${epic.name}`, '', epic.description]
  const list = (items: string[]) => items.map((item) => `- ${item}`)
  if (epic.features.length) lines.push('', '## Funcionalidades', '', ...list(epic.features))
  if (epic.userStories.length) lines.push('', '## Histórias de usuário')
  for (const story of epic.userStories) {
    lines.push('', `### ${story.title}`, '', story.description)
    if (story.acceptanceCriteria) lines.push('', '**Critérios de aceite**', '', story.acceptanceCriteria)
    if (story.subtasks?.length) lines.push('', '**Subtarefas**', '', ...story.subtasks.map((s) => `- [ ] ${s}`))
  }
  if (epic.bdd?.features.length) lines.push('', '## Cenários BDD')
  for (const feature of epic.bdd?.features ?? []) {
    lines.push('', `### ${feature.name}`)
    for (const scenario of feature.scenarios) {
      const steps = (word: string, items: string[]) => items.map((item, i) => `- **${i ? 'E' : word}** ${item}`)
      lines.push(
        '',
        `#### ${scenario.title}`,
        '',
        ...steps('Dado', scenario.given),
        ...steps('Quando', scenario.when),
        ...steps('Então', scenario.then),
      )
    }
  }
  return `${lines.join('\n')}\n`
}

const STATE_LABELS = {
  SUGGESTED: 'sugerida pela IA',
  OPEN: 'em aberto',
  VALIDATED: 'validada',
  INVALIDATED: 'invalidada',
}
const LEVELS = ['', 'baixa', 'média', 'alta']

function decisionsMarkdown({ decisions, assumptions, risks }: DecisionSupport): string {
  const lines = ['# Decisões, premissas e riscos']
  if (decisions.length) lines.push('', '## Decisões')
  for (const d of decisions) {
    lines.push('', `### ${d.question}`, '')
    if (d.state === 'OPEN') lines.push('**Em aberto**', '')
    lines.push(...d.options.map((o) => `- ${o.label}${o.id === d.chosenOptionId ? ' (**escolhida**)' : ''}`))
    if (d.justification) lines.push('', d.justification)
  }
  if (assumptions.length) lines.push('', '## Premissas', '')
  for (const a of assumptions) lines.push(`- ${a.text} (${STATE_LABELS[a.state]}${a.reason ? `: ${a.reason}` : ''})`)
  if (risks.length) lines.push('', '## Riscos', '')
  for (const r of risks)
    lines.push(
      `- ${r.text} (probabilidade ${LEVELS[r.probability]}, impacto ${LEVELS[r.impact]})${r.plan ? `: ${r.plan}` : ''}`,
    )
  return `${lines.join('\n')}\n`
}

export function writeBriefing(dir: string, text: string) {
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, '00-briefing.md'), `${text}\n`)
}

/** Grava o que já foi gerado e um índice. Devolve os caminhos relativos a `dir`. */
export function writeDeliverables(dir: string, state: PipelineState): string[] {
  const files: [string, string][] = [
    ['00-briefing.md', state.source ? 'Briefing' : 'Briefing (discussões do Strateegia)'],
  ]
  mkdirSync(join(dir, 'epicos'), { recursive: true })

  for (const [kind, file, title] of DOCUMENTS) {
    const content = state.documents[kind]
    if (!content) {
      rmSync(join(dir, file), { force: true })
      continue
    }
    writeFileSync(join(dir, file), `# ${title}\n\n${artifactToMarkdown(content)}\n`)
    files.push([file, title])
  }

  // Só os arquivos com o nosso padrão de nome: épicos de uma geração anterior.
  for (const file of readdirSync(join(dir, 'epicos'))) {
    if (/^\d{2,}-.*\.md$/.test(file)) rmSync(join(dir, 'epicos', file))
  }
  for (const [i, epic] of state.epics.entries()) {
    const file = `epicos/${String(i + 1).padStart(2, '0')}-${slugify(epic.name) || 'epico'}.md`
    writeFileSync(join(dir, file), epicMarkdown(epic))
    files.push([file, `Épico: ${epic.name}`])
  }

  const { support } = state
  if (support && (support.decisions.length || support.assumptions.length || support.risks.length)) {
    writeFileSync(join(dir, 'decisoes.md'), decisionsMarkdown(support))
    files.push(['decisoes.md', 'Decisões, premissas e riscos'])
  } else rmSync(join(dir, 'decisoes.md'), { force: true })

  const index = [`# ${state.title}`, '', ...files.map(([file, title]) => `- [${title}](${file})`)]
  writeFileSync(join(dir, 'README.md'), `${index.join('\n')}\n`)
  return ['README.md', ...files.map(([file]) => file), STATE_FILE]
}

/**
 * Grava os entregáveis de um projeto exportado pelo D.E.C.K, pela SofIA ou pelo Castor, sem IA.
 * O arquivo original fica na pasta como veio. Uma pasta que já tem projeto só é trocada com `fresh`.
 */
export function importFile(file: string, dirFor: (title: string) => string, fresh = false) {
  const text = readFileSync(file, 'utf8')
  const state = importProject(text, { preserveIds: true })
  const dir = dirFor(state.title)
  if (!fresh && existsSync(join(dir, STATE_FILE)))
    throw new Error(
      `Já existe um projeto em ${dir}. Renomeie ou mova essa pasta e tente de novo (no terminal: --fresh substitui, --out usa outra pasta).`,
    )
  writeBriefing(dir, state.prompt)
  const files = writeDeliverables(dir, state)
  writeFileSync(join(dir, STATE_FILE), text)
  return { dir, files }
}
