# Validador eSocial

<p align="center">
  <img src="ativos/static/img/validador-logo-oficial-cropped.png" alt="Validador eSocial" width="320">
</p>

[![Licença MIT](https://img.shields.io/github/license/forg3/validador-esocial)](LICENSE)
[![Release](https://img.shields.io/github/v/release/forg3/validador-esocial?include_prereleases)](https://github.com/forg3/validador-esocial/releases)
[![Testes](https://github.com/forg3/validador-esocial/actions/workflows/construir.yml/badge.svg)](https://github.com/forg3/validador-esocial/actions/workflows/construir.yml)

Programa livre e gratuito que roda no seu computador para **gerar** eventos do eSocial (leiaute S-1.3), **validar** o XML contra os XSD oficiais, **assinar** com e-CNPJ ou e-CPF A1 e **transmitir** ao webservice do governo. Cobre os [40 eventos](docs/eventos.md) que o empregador envia. Os dados e o certificado ficam na sua máquina.

![Tela principal do Validador eSocial](docs/img/tela-principal.png)

*Painel inicial, com dados fictícios.*

## Para quem

- **Técnicos e engenheiros de segurança do trabalho (TST/SESMT):** CAT (S-2210) e condições ambientais (S-2240) sem depender do sistema de folha.
- **Clínicas e médicos do trabalho:** ASO (S-2220).
- **RH, DP e contabilidade:** tabelas, admissão, folha e desligamento, com conferência do XSD e das regras antes do envio.
- **Desenvolvedores:** código em Rust, executável único, sem banco externo; leiautes e tabelas oficiais embutidos.

## Instalação

Baixe o pacote da [última release](https://github.com/forg3/validador-esocial/releases) e confira o `SHA256SUMS.txt`.

| Sistema | Arquivo | Como instalar |
| :-- | :-- | :-- |
| Windows 10 e 11 (x86_64) | `.msi` ou `.zip` | abrir o `.msi`, ou extrair o `.zip` e abrir `validador-esocial.exe` |
| Debian, Ubuntu, Mint | `.deb` (amd64, arm64) | `sudo apt install ./validador-esocial_*.deb` |
| Fedora, RHEL, openSUSE | `.rpm` (x86_64, aarch64) | `sudo dnf install ./validador-esocial-*.rpm` |
| Arch | `.pkg.tar.zst` | `sudo pacman -U validador-esocial-*.pkg.tar.zst` |
| Outro Linux (glibc 2.28 ou mais nova) | `linux-*.tar.gz` | extrair e rodar `./validador-esocial` |
| macOS 11 ou mais novo (Apple Silicon e Intel) | `macos-*.tar.gz` ou Homebrew | extrair e rodar `./validador-esocial`, ou usar a fórmula `validador-esocial.rb` da release |

Nada mais precisa ser instalado: XSD, tabelas oficiais, banco e criptografia vão dentro do executável. Os executáveis ainda não têm assinatura de editor: o Windows pode mostrar o aviso do SmartScreen, e no macOS a liberação fica em Ajustes do Sistema, Privacidade e Segurança. Também há imagem de container: `ghcr.io/forg3/validador-esocial`.

A partir do código-fonte (Rust 1.90 ou superior, compilador C e Perl):

```bash
git clone https://github.com/forg3/validador-esocial.git
cd validador-esocial
cargo run --release
```

O programa escuta só em `127.0.0.1:8000` e abre o navegador. A senha de acesso aparece na janela do programa na primeira vez (ou defina com `-senha` ou `ESOCIAL_SENHA`). Os dados ficam em `%LOCALAPPDATA%\validador-esocial` no Windows, `~/Library/Application Support/validador-esocial` no macOS e `~/.local/share/validador-esocial` no Linux. Veja as opções com `-ajuda`.

**Vem da versão 1.x?** O banco é o mesmo. Instalada pelo `.msi`, os dados vêm sozinhos na primeira abertura. Nos outros casos, abra o programa na pasta onde está a `dados` antiga, ou passe o caminho: `validador-esocial -dados CAMINHO/dados`. Empresas, colaboradores, fila, certificado e senha continuam valendo. Faça antes uma cópia da pasta.

## Uso em 5 passos

1. Abra `http://localhost:8000` e entre com a senha de acesso.
2. Em **Empresa e Certificado**, grave a empresa e carregue o certificado A1 (`.pfx` ou `.p12`).
3. Em **Eventos**, escolha o evento e preencha, ou importe o XML pronto. Só entra na fila o que passa no XSD oficial e nas regras.
4. Na **Fila de Transmissão**, informe a senha do certificado e assine.
5. Em **Empresa e Certificado**, escolha o ambiente (Produção Restrita ou Produção) e ligue o **envio real**; na fila, transmita e busque o recibo.

O padrão é **simulação**: nada é enviado ao governo e nenhum recibo é gerado. Para outro endereço, use `ESOCIAL_WS_ENVIO` e `ESOCIAL_WS_CONSULTA`.

## Integração com o Canteiro Prime (opcional)

Quem usa o [Canteiro Prime](https://www.laudix.com.br) pode enviar a CAT para este programa, que assina e transmite no computador que tem o certificado e devolve o recibo. O Canteiro nunca recebe o certificado.

1. No Canteiro Prime, em `/esocial/agente`, crie um token e copie na hora.
2. Na ocorrência, gere a CAT e clique em **Enviar ao agente local**.
3. Aqui, abra **Canteiro Prime**, cole o endereço (https) e o token. Ficam em `canteiro.json`, na pasta de dados (permissão `0600`); `CANTEIRO_URL` e `CANTEIRO_TOKEN` têm precedência.
4. **Buscar pendentes**, depois assinar, transmitir, buscar o recibo e **Devolver ao Canteiro**.

Sem a integração, o programa funciona do mesmo jeito. Endereço sem https só é aceito para `localhost`.

## Segurança e privacidade

- O certificado e a senha dele nunca saem do computador; a senha é pedida a cada assinatura e não é gravada.
- Sem telemetria: as únicas conexões de saída são ao webservice do eSocial (modo Real) e ao Canteiro Prime, se você configurar.
- Banco SQLite local com `secure_delete` ligado, arquivos com permissão `0600` em Linux e macOS. O banco não é cifrado: proteja o computador com senha e disco cifrado. Evento vindo do Canteiro Prime sai deste computador depois que o recibo é devolvido, por ser dado de saúde; os demais ficam na fila até você excluir.
- Acesso por senha, sessão `HttpOnly` e `SameSite=Strict`, anti-CSRF, validação de `Host`, limites de upload e limite de tentativas de login.
- Relatórios: [pente fino e pentest](docs/security-audit/pente-fino-2026-09-26.md) e [auditoria de segurança](docs/security-audit/relatorio-auditoria-seguranca.pdf). Para reportar falhas, veja [SECURITY.md](SECURITY.md).

## Limitações conhecidas

- Fase **alpha**. A versão 2 foi reescrita. A versão 1.3 teve S-1000, S-1005, S-2200 e S-2220 aceitos com recibo na Produção Restrita (28/09/2026); na versão 2, 31 dos 40 eventos foram aceitos com recibo na Produção Restrita (20/12/2026); os outros 9 são próprios de órgão público ou de pessoa física e ainda não têm aceite. O que mais foi provado nela: os 40 eventos passam nos XSD oficiais, a assinatura é aceita pelo xmlsec1 e a conexão segura com a Produção Restrita se completa.
- A conferência local cobre o XSD e as regras do leiaute que dão para verificar sem o governo. Regras que dependem do que já foi enviado só o eSocial responde.
- Eventos de SST exigem o trabalhador já cadastrado no eSocial (S-2200).
- Só certificado **A1**. O A3 (token ou cartão), que existia em compilação à parte, saiu.
- Não é sistema de folha: não calcula holerite, encargos nem rescisão.
- Não substitui a responsabilidade técnica do profissional habilitado sobre laudos (LTCAT, PGR, PCMSO) e CAT.
- S-8200 e S-8299 não aparecem: só o Judiciário pode enviá-los.
- Não use comprovantes do modo simulado para cumprir obrigação acessória.

Velocidade e memória: [docs/desempenho.md](docs/desempenho.md). Resultado em cada sistema: [docs/plataformas.md](docs/plataformas.md). Testes no ambiente do governo: [docs/producao-restrita.md](docs/producao-restrita.md).

## Contribuir

Veja [CONTRIBUTING.md](CONTRIBUTING.md). Abra uma issue antes de mudanças grandes. Respondemos em até 48 horas úteis, sem SLA. Histórico de versões em [CHANGELOG.md](CHANGELOG.md).

## Licença

[MIT](LICENSE).

## Como citar

> Laudix Engenharia e Inovação. *Validador eSocial* (versão 2.0.0-alpha.1) [software]. 2026. https://github.com/forg3/validador-esocial

Metadados em [CITATION.cff](CITATION.cff).

## English summary

Validador eSocial is free, MIT-licensed software that runs on your own computer to generate, validate (against the official XSD), sign (ICP-Brasil A1 e-CNPJ/e-CPF certificates) and transmit Brazilian eSocial events: the 40 events an employer can send (layout S-1.3). Data and certificates never leave your machine; there is no telemetry. It targets occupational safety technicians, HR, accountants and developers. The UI is in Portuguese. Install from the [releases](https://github.com/forg3/validador-esocial/releases) (Linux, Windows, macOS) or run `cargo run --release`. Status: alpha. Issues are answered within 48 business hours, with no SLA.

---

Mantido pela **[Laudix — Engenharia e Inovação](https://www.laudix.com.br)**. Página do projeto: [laudix.com.br/validador-esocial](https://www.laudix.com.br/validador-esocial.html).
