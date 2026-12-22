#!/usr/bin/env node
import { join } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { parseArgs } from 'node:util'
import { buildBriefing, hasContent } from './briefing.ts'
import { slugify, writeBriefing } from './deliverables.ts'
import { generate, resolveProvider } from './generate.ts'
import { createGet, listProjects, readProject, signIn } from './strateegia.ts'

const HELP = `Uso:
  pnpm start list                      lista os seus projetos no Strateegia
  pnpm start convert <id do projeto>   gera os entregáveis do projeto

Opções do convert:
  --map <id>          usa só este mapa (pode repetir)
  --out <pasta>       pasta de saída (padrão: entregaveis/<projeto>)
  --model <p/modelo>  provedor/modelo (padrão: AI_MODEL)
  --lang <idioma>     idioma dos documentos (padrão: pt-BR)
  --profile compact   para modelos locais pequenos
  --max-chars <n>     tamanho máximo do briefing (padrão: 60000)
  --briefing-only     só lê o Strateegia e grava o briefing, sem IA
  --fresh             descarta o que já foi gerado na pasta e recomeça

As credenciais vêm do ambiente ou do arquivo .env (ver .env.example).`

async function askCode() {
  if (!process.stdin.isTTY)
    throw new Error('A conta usa verificação em duas etapas: rode num terminal ou use STRATEEGIA_TOKEN.')
  const rl = createInterface({ input: process.stdin, output: process.stderr })
  try {
    return (await rl.question('Código de verificação do Strateegia: ')).trim()
  } finally {
    rl.close()
  }
}

async function connect() {
  const { STRATEEGIA_TOKEN: token, STRATEEGIA_EMAIL: email, STRATEEGIA_PASSWORD: password } = process.env
  if (token) return createGet(token)
  if (!email || !password) throw new Error('Defina STRATEEGIA_TOKEN, ou STRATEEGIA_EMAIL e STRATEEGIA_PASSWORD.')
  return createGet(await signIn(email, password, askCode))
}

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      map: { type: 'string', multiple: true },
      out: { type: 'string' },
      model: { type: 'string' },
      lang: { type: 'string', default: 'pt-BR' },
      profile: { type: 'string', default: 'default' },
      'max-chars': { type: 'string', default: '60000' },
      'briefing-only': { type: 'boolean', default: false },
      fresh: { type: 'boolean', default: false },
      help: { type: 'boolean', short: 'h', default: false },
    },
  })
  const [command, projectId, ...extra] = positionals
  if (values.help || !command) return console.log(HELP)

  if (command === 'list') {
    for (const p of await listProjects(await connect())) console.log(`${p.id}  ${p.title}  (${p.lab})`)
    return
  }
  if (command !== 'convert' || !projectId || extra.length) throw new Error(`Comando inválido.\n\n${HELP}`)

  const maxChars = Number(values['max-chars'])
  if (!Number.isInteger(maxChars) || maxChars < 1) throw new Error('--max-chars deve ser um número inteiro positivo.')
  const { profile } = values
  if (profile !== 'default' && profile !== 'compact') throw new Error('--profile deve ser default ou compact.')
  // Antes de ler o projeto: configuração errada falha logo.
  const ai = values['briefing-only']
    ? undefined
    : resolveProvider(values.model ?? process.env.AI_MODEL ?? '', process.env.AI_API_KEY, process.env.AI_BASE_URL)

  console.log('Lendo o projeto no Strateegia…')
  const project = await readProject(await connect(), projectId, values.map)
  for (const warning of project.warnings) console.warn(`! Não lido: ${warning}`)
  if (!hasContent(project)) throw new Error('O projeto não tem conteúdo visível para gerar entregáveis.')

  const briefing = buildBriefing(project, maxChars)
  if (briefing.omitted) {
    console.warn(
      `! ${briefing.omitted} contribuições menos apoiadas ficaram fora do briefing (limite: ${maxChars} caracteres).`,
    )
  }

  const dir = values.out ?? join('entregaveis', slugify(project.title) || projectId)
  if (!ai) {
    writeBriefing(dir, briefing.text)
    return console.log(`Briefing gravado em ${join(dir, '00-briefing.md')}`)
  }

  console.log(`Gerando com ${ai.providerName}/${ai.model}…`)
  const { state, files, failed } = await generate({
    dir,
    title: project.title,
    briefing: briefing.text,
    language: values.lang,
    ...ai,
    profile,
    fresh: values.fresh,
    log: (message) => console.log(message),
  })
  console.log(`\n${files.length} arquivos em ${dir}`)
  if (state.usage) console.log(`Tokens: ${state.usage.inputTokens} de entrada, ${state.usage.outputTokens} de saída`)
  if (failed.length) {
    throw new Error(`Faltou gerar: ${failed.join(', ')}. Rode o mesmo comando para continuar de onde parou.`)
  }
}

main().catch((error: unknown) => {
  // Só a mensagem: o erro do axios inclui a credencial.
  console.error(`Erro: ${error instanceof Error ? error.message : 'desconhecido'}`)
  process.exitCode = 1
})
