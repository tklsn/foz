// Grava os entregáveis: Markdown para ler e `.deck.json` para abrir no D.E.C.K ou no Sofia.
import {
  artifactToMarkdown,
  exportProject,
  importProject,
  type DecisionSupport,
  type Epic,
  type PipelineState,
} from '@tklsn/generation-core'
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { contentOf, FIELD_LABELS, PROJECT_STEPS } from './workflow.ts'

export const STATE_FILE = 'projeto.deck.json'

export const slugify = (text: string) =>
  text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 60)
    .replace(/-$/, '')

/** A geração como estava antes do último `redo`. */
export const BACKUP_FILE = 'projeto.anterior.deck.json'

/** Grava em arquivo temporário e renomeia: uma interrupção não corrompe o progresso salvo. */
export function saveState(dir: string, state: PipelineState) {
  mkdirSync(dir, { recursive: true })
  const target = join(dir, STATE_FILE)
  writeFileSync(`${target}.tmp`, JSON.stringify(exportProject(state, state.source?.app ?? 'foz'), null, 2))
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
const PROBABILITY = ['', 'baixa', 'média', 'alta']
const IMPACT = ['', 'baixo', 'médio', 'alto']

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
      `- ${r.text} (probabilidade ${PROBABILITY[r.probability]}, impacto ${IMPACT[r.impact]})${r.plan ? `: ${r.plan}` : ''}`,
    )
  return `${lines.join('\n')}\n`
}

export function writeBriefing(dir: string, text: string) {
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, '00-briefing.md'), `${text}\n`)
}

const epicFile = (epic: Epic, index: number) =>
  `epicos/${String(index + 1).padStart(2, '0')}-${slugify(epic.name) || 'epico'}.md`

/** Onde ler o resultado de um passo, relativo a `dir`; a lista de épicos está no índice. `undefined` se não há arquivo. */
export function stepFile(dir: string, state: PipelineState, kind: string, epicIndex?: number): string | undefined {
  const own: Record<string, string> = { epics: 'README.md', decisoes: 'decisoes.md' }
  const file =
    epicIndex === undefined
      ? (PROJECT_STEPS[kind]?.file ?? own[kind])
      : state.epics[epicIndex] && epicFile(state.epics[epicIndex], epicIndex)
  return file && existsSync(join(dir, file)) ? file : undefined
}

/** Grava o que já foi gerado e um índice. Devolve os caminhos relativos a `dir`. */
export function writeDeliverables(dir: string, state: PipelineState): string[] {
  const fromStrateegia = !state.source || state.source.app === 'foz'
  const files: [string, string][] = [
    ['00-briefing.md', fromStrateegia ? 'Briefing (discussões do Strateegia)' : 'Briefing'],
  ]
  mkdirSync(join(dir, 'epicos'), { recursive: true })

  for (const [kind, { file, title }] of Object.entries(PROJECT_STEPS)) {
    if (!file) continue
    const content = contentOf(state, kind)
    if (!content) {
      rmSync(join(dir, file), { force: true })
      continue
    }
    writeFileSync(join(dir, file), `# ${title}\n\n${artifactToMarkdown(content, FIELD_LABELS)}\n`)
    files.push([file, title])
  }

  // Só os arquivos com o nosso padrão de nome: épicos de uma geração anterior.
  for (const file of readdirSync(join(dir, 'epicos'))) {
    if (/^\d{2,}-.*\.md$/.test(file)) rmSync(join(dir, 'epicos', file))
  }
  for (const [i, epic] of state.epics.entries()) {
    const file = epicFile(epic, i)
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
