// Monta em app/dist/engine o que o app instalado leva junto: o CLI num arquivo só e o Node que está rodando
// este script. Por isso, rode com o Node oficial (nodejs.org) do mesmo sistema e arquitetura do instalador.
import { build } from 'esbuild'
import { execFileSync } from 'node:child_process'
import { chmodSync, copyFileSync, mkdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const out = join(root, 'app/dist/engine')
const node = join(out, process.platform === 'win32' ? 'node.exe' : 'node')
const script = join(out, 'foz.mjs')

rmSync(out, { recursive: true, force: true })
mkdirSync(out, { recursive: true })

await build({
  absWorkingDir: root,
  entryPoints: ['src/cli.ts'],
  outfile: script,
  bundle: true,
  platform: 'node',
  format: 'esm',
  target: 'node22',
  // Dependências CommonJS chamam `require` para os módulos do Node.
  banner: {
    js: "import { createRequire as __fozRequire } from 'node:module'; const require = __fozRequire(import.meta.url);",
  },
  logLevel: 'warning',
})
copyFileSync(process.execPath, node)
chmodSync(node, 0o755)

// O Node do Homebrew, por exemplo, depende de bibliotecas de fora e não funcionaria em outra máquina.
execFileSync(node, [script, '--help'], { cwd: out, env: {}, stdio: ['ignore', 'ignore', 'inherit'] })
console.log(`Motor pronto em ${out} (Node ${process.version}, ${process.platform}-${process.arch})`)
