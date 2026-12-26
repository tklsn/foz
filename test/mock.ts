import { exampleFromSchema, MockProvider, type MockCall } from '@tklsn/generation-core'

interface MockOptions {
  epics?: string[]
  /** Roda antes de cada resposta; o erro dela vira o erro do provedor. */
  before?: (call: MockCall) => unknown
  /** Troca a resposta de uma tool, pelo nome. */
  answers?: Record<string, object>
}

/** Provedor simulado que respeita as regras do Foz: o roadmap cita os épicos que existem. */
export const mock = ({ epics = ['A'], before, answers = {} }: MockOptions = {}) =>
  new MockProvider(async (call) => {
    await before?.(call)
    const { name, parameters } = call.tool!
    const example = exampleFromSchema(parameters) as Record<string, unknown>
    if (name === 'create_epics')
      example.epics = epics.map((epic) => ({ name: epic, description: `épico ${epic}`, features: ['f'] }))
    if (name === 'roadmap') example.phases = [{ name: 'Fase 1', goal: 'começar', epics, depends_on: [] }]
    if (name === 'decisoes')
      example.decisions = [
        { question: 'Onde?', options: ['Web', 'Celular'], choice: 'celular', justification: 'perto' },
      ]
    return JSON.stringify(answers[name] ?? example)
  })
