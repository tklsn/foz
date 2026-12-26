import { createState, exportProject, ExportV1Schema, importProject, type PipelineState } from '@tklsn/generation-core'
import { execFile, spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { BACKUP_FILE, STATE_FILE, writeBriefing } from '../src/deliverables.ts'
import { generate, redo, savedSteps, type Step } from '../src/generate.ts'
import { createWorkflow, filters } from '../src/workflow.ts'
import { mock } from './mock.ts'

let dir: string
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'foz-'))
})
afterEach(() => rmSync(dir, { recursive: true, force: true }))

const input = (provider = mock({ epics: ['A', 'B'] })) => ({
  dir,
  title: 'Horta',
  briefing: 'material',
  language: 'pt-BR',
  provider,
  providerName: 'openai',
  model: 'teste',
  retryDelayMs: 0,
})
const read = (file: string) => readFileSync(join(dir, file), 'utf8')
const saved = () => importProject(read(STATE_FILE), { preserveIds: true })
const tools = (provider: ReturnType<typeof mock>) => provider.calls.map((call) => call.tool!.name)
const idsOf = (steps: Step[], status: Step['status']) => steps.filter((s) => s.status === status).map((s) => s.id)

describe('passos do Foz', () => {
  it('gera na ordem e leva as personas aos épicos e às histórias', async () => {
    const provider = mock({ epics: ['A', 'B'] })
    await generate(input(provider))
    expect(savedSteps(dir).map((s) => s.id)).toEqual([
      'contexto',
      'personas',
      'requisitos',
      'plano',
      'escopo',
      'arquitetura',
      'epicos',
      'cenarios:1',
      'historias:1',
      'cenarios:2',
      'historias:2',
      'roadmap',
      'decisoes',
    ])
    const seesPersonas = (name: string) => {
      const call = provider.calls.find((c) => c.tool!.name === name)!
      return call.messages[0]!.content.includes('texto de exemplo para pains')
    }
    const names = [...new Set(tools(provider))]
    expect(names.filter(seesPersonas)).toHaveLength(2)
    expect(seesPersonas('create_epics')).toBe(true)
    expect(read('personas.md')).toContain('_Dificuldades_')
    expect(read('roadmap.md')).toContain('#### Fase 1')
  })

  it('informa onde ler cada etapa assim que ela termina', async () => {
    const files = new Map<string, string>()
    await generate({
      ...input(),
      onSteps: (steps) => {
        for (const { id, file, status } of steps) {
          expect(file !== undefined, id).toBe(status === 'done')
          if (file) expect(existsSync(join(dir, file)), file).toBe(true)
          if (file) files.set(id, file)
        }
      },
    })
    expect(Object.fromEntries(files)).toMatchObject({
      contexto: '01-contexto.md',
      epicos: 'README.md',
      'cenarios:2': 'epicos/02-b.md',
      'historias:2': 'epicos/02-b.md',
      decisoes: 'decisoes.md',
    })
  })

  it('leva as decisões ao formato que os outros apps leem', async () => {
    const { state } = await generate(input())
    const [decision] = state.support!.decisions
    expect(decision).toMatchObject({ state: 'DECIDED', justification: 'perto' })
    expect(decision!.options.find((o) => o.id === decision!.chosenOptionId)!.label).toBe('Celular')
    expect(state.support!.risks[0]).toMatchObject({ probability: 1, state: 'SUGGESTED', origin: 'AI' })
    expect(read('decisoes.md')).toContain('- Celular (**escolhida**)')
    expect(saved().support).toEqual(state.support)
  })

  it('confere personas, decisões e roadmap', () => {
    const state = createState({ title: 't', prompt: 'p' })
    state.epics = ['A', 'B'].map((name) => ({
      id: name,
      name,
      description: '',
      features: [],
      userStories: [],
      status: {},
    }))
    const check = (kind: string, value: unknown) =>
      createWorkflow(state).steps.find((step) => step.kind === kind)!.check!(value).map(
        (issue) => `${issue.path.join('.')}: ${issue.message}`,
      )
    const phases = (...epics: string[][]) => ({ phases: epics.map((names) => ({ epics: names })) })
    expect(check('roadmap', phases(['a '], ['B']))).toEqual([])
    expect(check('roadmap', phases(['A'], ['A', 'C']))).toEqual([
      'phases.1: o épico "A" já está em outra fase',
      'phases.1: o épico "C" não existe',
    ])
    expect(check('roadmap', phases(['A']))).toEqual(['phases: faltam os épicos: B'])
    expect(check('personas', { personas: [{ name: 'X' }, { name: 'x' }] })).toHaveLength(1)
    const decision = (choice?: string) => ({ decisions: [{ options: ['Web'], choice }] })
    expect(check('decisoes', decision('App'))).toHaveLength(1)
    expect([...check('decisoes', decision('web')), ...check('decisoes', decision())]).toEqual([])
  })

  it('recusa rascunhos e marcas do briefing', () => {
    const refused = (text: string) => filters.some((filter) => filter(text) !== undefined)
    expect(refused('O sistema como um todo: cadastro e busca')).toBe(false)
    for (const bad of ['TODO: rever', 'Lorem ipsum', '- (mais 3 omitidas)', 'x [2 apoios]'])
      expect(refused(bad)).toBe(true)
    for (const good of ['TODO o time participa', 'mais 3 hortas']) expect(refused(good)).toBe(false)
  })
})

describe('continuar', () => {
  it('lê um arquivo v1 completo e gera só os passos novos', async () => {
    const { state } = await generate(input())
    const { exportedAt, project, generation, status, artifacts, epics } = exportProject(state)
    const { extras: _extras, ...oldProject } = project as typeof project & { extras?: unknown }
    const { usage: _usage, ...oldGeneration } = generation
    const v1 = {
      schemaVersion: 1,
      exportedAt,
      project: oldProject,
      generation: oldGeneration,
      status,
      artifacts: artifacts.map((a) => ({ ...a, content: JSON.stringify(a.content) })),
      epics: epics.map((e) => ({ ...e, bdd: JSON.stringify(e.bdd) })),
    }
    writeFileSync(join(dir, STATE_FILE), JSON.stringify(ExportV1Schema.parse(JSON.parse(JSON.stringify(v1)))))

    const provider = mock({ epics: ['A', 'B'] })
    const next = await generate(input(provider))
    expect(tools(provider)).toEqual(['personas', 'roadmap', 'decisoes'])
    expect(next.failed).toEqual([])
    expect(next.state.epics.map((e) => e.id)).toEqual(state.epics.map((e) => e.id))
  })

  it('cancela com vários épicos em andamento, grava o que ficou pronto e continua depois', async () => {
    const controller = new AbortController()
    let epicCalls = 0
    const provider = mock({
      epics: ['A', 'B', 'C'],
      before: (call) => {
        if (!call.messages[0]!.content.includes('cenários BDD do épico')) return
        if (++epicCalls === 3) controller.abort()
        return new Promise((resolve, reject) => {
          if (epicCalls === 1) setTimeout(resolve)
          controller.signal.addEventListener('abort', () => reject(controller.signal.reason))
          if (controller.signal.aborted) reject(controller.signal.reason)
        })
      },
    })
    const first = await generate({ ...input(provider), concurrency: 3, signal: controller.signal })
    expect(first.cancelled).toBe(true)
    expect(existsSync(join(dir, '05-arquitetura.md'))).toBe(true)
    const steps = savedSteps(dir)
    expect(idsOf(steps, 'running')).toEqual([])
    expect(idsOf(steps, 'failed')).toEqual([])
    expect(idsOf(steps, 'done')).toContain('epicos')

    const again = mock({ epics: ['A', 'B', 'C'] })
    const second = await generate({ ...input(again), concurrency: 3 })
    expect(second).toMatchObject({ failed: [], cancelled: false })
    expect(tools(again)).not.toContain('create_epics')
    expect(second.state.epics.map((e) => e.id)).toEqual(first.state.epics.map((e) => e.id))
  })
})

describe('redo', () => {
  it('refaz só a etapa do épico pedido', async () => {
    const { state } = await generate(input())
    const provider = mock({ epics: ['A', 'B'] })
    const progress: string[] = []
    const next = await redo({ ...input(provider), step: 'historias:2', onProgress: (id) => progress.push(id) })
    expect(provider.calls).toHaveLength(1)
    expect(new Set(progress)).toEqual(new Set(['historias:2']))
    expect(next.state.epics[0]).toEqual(state.epics[0])
    expect(next.state.epics[1]!.userStories[0]!.id).not.toBe(state.epics[1]!.userStories[0]!.id)
  })

  it('refaz as etapas seguintes a uma de projeto, com vários épicos ao mesmo tempo até o limite', async () => {
    await generate(input())
    let active = 0
    let max = 0
    const provider = mock({
      epics: ['C', 'D', 'E'],
      before: async () => {
        max = Math.max(max, ++active)
        await new Promise((r) => setTimeout(r, 5))
        active--
      },
    })
    const { state, failed } = await redo({ ...input(provider), concurrency: 2, step: 'arquitetura' })
    expect(failed).toEqual([])
    expect(max).toBe(2)
    expect(state.epics.map((e) => e.name)).toEqual(['C', 'D', 'E'])
    expect(tools(provider)).not.toContain('personas')
    expect(existsSync(join(dir, 'epicos/01-a.md'))).toBe(false)
  })

  it('troca as decisões do Foz, mas nunca as que vieram de outro app', async () => {
    const first = await generate(input())
    const next = await redo({ ...input(), step: 'decisoes' })
    expect(next.state.support!.decisions[0]!.id).not.toBe(first.state.support!.decisions[0]!.id)

    const imported: PipelineState = { ...first.state, extras: undefined }
    writeFileSync(join(dir, STATE_FILE), JSON.stringify(exportProject(imported, 'deck')))
    const provider = mock({ epics: ['A', 'B'] })
    const { state } = await redo({ ...input(provider), step: 'cenarios' })
    expect(state.support).toEqual(first.state.support)
    expect(saved().source!.app).toBe('deck')
    expect(tools(provider)).not.toContain('decisoes')
    await expect(redo({ ...input(), step: 'decisoes' })).rejects.toThrow('Etapa desconhecida')
  })

  it('mantém a geração anterior se a etapa pedida não ficar pronta', async () => {
    await generate(input())
    const files = [STATE_FILE, 'README.md', 'roadmap.md', 'epicos/01-a.md']
    const before = files.map(read)
    const broken = mock({
      epics: ['A'],
      before: async () => {
        throw new Error('fora do ar')
      },
    })
    for (const step of ['contexto', 'historias:1', 'cenarios']) {
      let last: Step[] = []
      const result = await redo({ ...input(broken), step, onSteps: (steps) => (last = steps) })
      expect(result.restored, step).toBe(true)
      expect(result.failed.length).toBeGreaterThan(0)
      expect(idsOf(last, 'done')).toHaveLength(13)
      expect(files.map(read)).toEqual(before)
    }
    expect(existsSync(join(dir, BACKUP_FILE))).toBe(false)
    await redo({ ...input(), step: 'roadmap' })
    expect(read(BACKUP_FILE)).toBe(before[0])
  })

  it('não troca nem apaga decisões editadas em outro app', async () => {
    const { state } = await generate(input())
    state.support!.assumptions.push({ id: 'x', text: 'Minha', state: 'VALIDATED', origin: 'USER', links: [] })
    writeFileSync(join(dir, STATE_FILE), JSON.stringify(exportProject(state, 'deck')))
    const next = await redo({ ...input(), step: 'roadmap' })
    expect(next.failed).toEqual([])
    expect(next.state.support).toEqual(state.support)
    expect(read('decisoes.md')).toContain('Minha (validada)')
  })

  it('explica a etapa ou a pasta errada', async () => {
    await expect(redo({ ...input(), step: 'contexto' })).rejects.toThrow('Não há uma geração salva')
    await generate(input())
    const before = read(STATE_FILE)
    for (const step of ['nada', 'historias:9', 'toString']) {
      await expect(redo({ ...input(), step })).rejects.toThrow('historias:2')
    }
    expect(read(STATE_FILE)).toBe(before)
  })
})

describe('cli', () => {
  it('cancela pela entrada e avisa onde ficou o que já existia', async () => {
    await generate(input())
    writeBriefing(dir, 'material')
    // Aceita o pedido e nunca responde.
    const server = createServer(() => {})
    await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
    try {
      const AI_BASE_URL = `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`
      const child = spawn(process.execPath, ['src/cli.ts', '--json', 'redo', dir, 'roadmap'], {
        env: { AI_BASE_URL, AI_MODEL: 'ollama/m' },
        stdio: ['pipe', 'pipe', 'inherit'],
      })
      server.once('request', () => child.stdin.write('cancel\n'))
      let out = ''
      for await (const chunk of child.stdout) out += chunk
      const events = out
        .trim()
        .split('\n')
        .map((line) => JSON.parse(line))
      expect(events.at(-1)).toMatchObject({ type: 'cancelled', dir })
      expect(events.filter((e) => e.type === 'steps').at(-1).dir).toBe(dir)
      expect(idsOf(savedSteps(dir), 'done')).toHaveLength(13)
      expect(existsSync(join(dir, 'roadmap.md'))).toBe(true)
    } finally {
      server.closeAllConnections()
      server.close()
    }
  })

  it('exige a etapa no redo', async () => {
    const error = await promisify(execFile)(process.execPath, ['src/cli.ts', '--json', 'redo', dir]).catch((e) => e)
    expect(JSON.parse(error.stdout).message).toContain('Comando inválido')
  })
})
