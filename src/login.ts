// Login pela janela do app (app/), que funciona no macOS, no Windows e no Linux.
import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

export interface RunResult {
  code: number | string
  stdout: string
  stderr: string
}
type Run = (command: 'login' | 'logout') => Promise<RunResult>

const BINARY = fileURLToPath(
  new URL(`../app/target/release/strateegia-app${process.platform === 'win32' ? '.exe' : ''}`, import.meta.url),
)

const runApp: Run = async (command) => {
  if (!existsSync(BINARY)) {
    throw new Error(
      'O login abre uma janela do app, que ainda não foi compilado: rode "pnpm app:build". ' +
        'Sem o app, defina STRATEEGIA_TOKEN, ou STRATEEGIA_EMAIL e STRATEEGIA_PASSWORD.',
    )
  }
  return new Promise((resolve) => {
    execFile(BINARY, [command], (error, stdout, stderr) =>
      resolve({ code: error ? (error.code ?? 1) : 0, stdout, stderr }),
    )
  })
}

/** Token da sessão salva ou, se não houver, do login feito na janela. */
export async function signInWithApp(run: Run = runApp): Promise<string> {
  const { code, stdout, stderr } = await run('login')
  const token = stdout.trim()
  if (code === 2 || (code === 0 && !token)) throw new Error('Login cancelado.')
  if (code !== 0) throw new Error(`Não foi possível entrar no Strateegia (${stderr.trim() || `código ${code}`}).`)
  return token
}

/** Apaga a sessão salva pela janela de login. */
export async function signOut(run: Run = runApp): Promise<void> {
  const { code, stderr } = await run('logout')
  if (code !== 0) throw new Error(`Não foi possível apagar a sessão (${stderr.trim() || `código ${code}`}).`)
}
