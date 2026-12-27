// Sobe a versão pelos commits (changelogen), a repete no app em Rust e envia commit e tag juntos.
// A tag dispara o workflow Instaladores, que publica a release.
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'

const run = (command, ...args) => execFileSync(command, args, { stdio: 'inherit', shell: process.platform === 'win32' })
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()

const replaceVersion = (file, pattern, version) => {
  const text = readFileSync(file, 'utf8')
  if (!pattern.test(text)) throw new Error(`Não achei a versão do app em ${file}`)
  writeFileSync(file, text.replace(pattern, `$1${version}$2`))
}

if (git('status', '--porcelain')) {
  console.error('Há mudanças pendentes. Faça commit ou descarte antes do release.')
  process.exit(1)
}

run('git', 'switch', 'main')
run('git', 'pull', '--ff-only', '--tags')
run('changelogen', '--bump', '--hideAuthorEmail')

const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const tag = `v${version}`
replaceVersion('app/Cargo.toml', /^(name = "foz"\r?\nversion = ")[^"]+(")/m, version)
replaceVersion('app/Cargo.lock', /^(name = "foz"\r?\nversion = ")[^"]+(")/m, version)

git('add', 'package.json', 'CHANGELOG.md', 'app/Cargo.toml', 'app/Cargo.lock')
git('commit', '-m', `chore(release): ${tag}`)
git('tag', '-a', tag, '-m', tag)
run('git', 'push', '--atomic', 'origin', 'main', tag)
