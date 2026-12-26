# Segurança

_Please report vulnerabilities privately, in English or Portuguese, using the link below._

## Como relatar

Relate pelo [formulário privado do GitHub](https://github.com/tklsn/foz/security/advisories/new). **Não abra issue, PR nem discussão pública** sobre a falha.

Diga a versão, o sistema, o impacto e como reproduzir. Não envie chaves de API, senhas, tokens nem textos de projetos reais.

## Versões com suporte

Só a última versão publicada recebe correções de segurança.

## O que é sensível no Foz

- **Chaves de IA:** o app as guarda no cofre de senhas do sistema. Sem um cofre, elas valem até fechar o app. Os comandos do terminal as leem do `.env` ou do ambiente.
- **Sessão do Strateegia:** fica nos cookies da janela de login, guardada por até 30 dias. *Sair*, no app, ou `pnpm start logout` a encerra.
- **Discussões do projeto:** vão para o provedor de IA escolhido. Os entregáveis ficam em arquivos comuns na pasta de saída.
- **Arquivos importados e respostas da IA:** são dados não confiáveis. Uma falha que os faça executar código ou gravar fora da pasta de saída é vulnerabilidade.

Os instaladores não são assinados com certificado: baixe-os só da [página de releases](https://github.com/tklsn/foz/releases).
