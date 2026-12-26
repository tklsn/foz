# Como contribuir

_Issues and pull requests are welcome in English or Portuguese._

Issues e PRs em português ou inglês são bem-vindos. Para uma mudança grande, abra uma issue antes. Falha de segurança não vai em issue: veja [SECURITY.md](SECURITY.md).

## Preparar o ambiente

Siga [Instalar](README.md#instalar) no README. Para mexer no app, você também precisa do [Rust](https://rustup.rs) e das dependências listadas em [App](README.md#app).

O motor, em TypeScript, fica em `src/`. O app, em Rust, fica em `app/` e roda o motor por trás. O README tem [o mapa dos arquivos](README.md#desenvolver).

## Antes de abrir um PR

```bash
pnpm test && pnpm typecheck && pnpm lint && pnpm fmt:check
cd app && cargo test && cargo clippy --all-targets && cargo fmt --check
```

O CI roda o mesmo em cada PR. Os testes não usam a rede, o Strateegia nem um provedor de IA real. Correção de bug vem com um teste que falha sem ela.

Não use textos de projetos reais do Strateegia em testes, issues ou capturas de tela.

Mudou a marca ou um texto da tela? Veja [brand/README.md](brand/README.md).

## Commits

Usamos [Conventional Commits](https://www.conventionalcommits.org/pt-br/), porque a versão e o changelog saem deles: `feat:` para funcionalidade, `fix:` para correção, `docs:`, `refactor:`, `test:` e `chore:` para o resto, e `!` depois do tipo quando a mudança é incompatível.

Não mude a versão nem o `CHANGELOG.md`: isso acontece no release.

## Publicar uma versão

Só para quem administra o repositório. O merge de um PR não publica nada. Para publicar o que já está na `main`:

```bash
pnpm release
```

O comando calcula a versão pelos commits, atualiza o `CHANGELOG.md`, o `package.json` e o app, e envia o commit e a tag. A tag dispara o workflow *Instaladores*, que publica a release com os instaladores.

## Licença

Ao contribuir, você concorda que sua contribuição seja distribuída sob a licença [MIT](LICENSE) do projeto.
