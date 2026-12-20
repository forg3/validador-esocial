# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). Versões seguem [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

## [2.0.0-alpha.1]

Programa reescrito em Rust. O banco e a senha da versão 1.x continuam valendo.

### Adicionado
- Tela para os 40 eventos do empregador, montada do XSD oficial, com as tabelas oficiais completas e busca por código ou nome. Antes, seis tinham gerador.
- XSD conferido dentro do programa, em qualquer sistema. O `xmllint` deixou de ser necessário; no Windows, sem ele, não havia conferência.
- Regras das notas técnicas até a 08/2026.
- Fila, colaboradores e totalizadores com páginas e busca; envio em lote de até 50, separado por empregador e grupo (tabelas, não periódicos e periódicos).
- Saída para quando a resposta do governo se perde: digitar o recibo visto no portal ou liberar para novo envio.
- Corrigir evento recusado e retificar evento aceito pela tela. Importar XML de qualquer um dos 40 eventos.
- CNPJ com letras. Empregador pessoa física (CPF).
- Pacotes para Arch, MSI testado, fórmula do Homebrew, Linux a partir da glibc 2.28, container arm64.

### Corrigido
- O recibo se perdia quando o Id local era diferente do Id do XML (eventos do Canteiro Prime e importados).
- Governo fora do ar marcava o evento como rejeitado. Agora ele continua assinado, pronto para reenviar.
- Evento aceito podia ser transmitido de novo.
- O envio em lote só simulava, mesmo em modo real. O empregador do lote vinha do certificado, o que quebrava o envio por procuração.
- CAT era completada com dados inventados; o S-2240 usava o CPF do trabalhador como responsável; o ASO perdia o coordenador do PCMSO. O que falta agora é pedido, nunca inventado.
- CSV com uma coluna derrubava o programa, e CPF repetido contava como gravado.
- Totalizadores de FGTS com nomes trocados e sinal negativo perdido.
- Certificado gravado fora da pasta escolhida em `-dados`, e validade inventada quando não dava para ler.
- Os dados vão para a pasta do usuário. No MSI, o padrão era a pasta do próprio programa, e o usuário comum do Windows não conseguia abrir. Ao atualizar, os dados são copiados de lá.

### Removido
- Certificado A3 (token ou cartão), que só existia em compilação à parte e não tinha teste com token real.
- S-8200 e S-8299 do catálogo: só o Judiciário pode enviá-los.

## [1.4.0-alpha] - 2026-11-08

### Corrigido
- Login falhava com "Origem nao autorizada": com `Referrer-Policy: no-referrer` o navegador envia `Origin: null`. A proteção CSRF agora aceita `Origin: null` só com `Sec-Fetch-Site` `same-origin` ou `none`, e rejeita `cross-site`/`same-site` e Origin de outro host.

### Adicionado
- Integração opcional com o Canteiro Prime (PR #6): tela **Canteiro Prime**, busca de CATs (S-2210) pendentes, assinatura e transmissão locais e devolução do recibo ou da rejeição. Configuração em `dados/canteiro.json` (permissão `0600`) ou `CANTEIRO_URL` e `CANTEIRO_TOKEN`.
- `Config.Validar`: confere endereço (https, ou `localhost`) e token antes de salvar.
- `CHANGELOG.md`, `SECURITY.md`, `CONTRIBUTING.md`, `CITATION.cff` e `docs/img/tela-principal.png`.

### Alterado
- README reescrito para pt-BR com instalação por sistema, uso em 5 passos, limitações e resumo em inglês; a matriz de eventos foi para `docs/eventos.md`.
- A release publicada passa a usar o trecho deste arquivo como texto.

### Segurança
- SQLite abre com `secure_delete` ligado.
- O cliente do Canteiro Prime recusa redirecionamentos, para não reenviar o token a outro endereço.
- Rejeição apenas local não é enviada ao Canteiro; resposta 409 (resultado já recebido) apaga o XML da fila local.

## [1.3-alpha] - 2026-09-28

### Adicionado
- S-2200 e S-1005 no leiaute S-1.3.
- Fluxo S-1000, S-1005, S-2200 e S-2220 aceito com recibo na Produção Restrita, com e-CNPJ A1 real.

### Corrigido
- Leitura de `.pfx` em BER, renegociação TLS pedida pelo servidor do eSocial, Id do evento, `ideEmpregador`, `Reference URI=""` na assinatura, namespace e SOAPAction da consulta e grupo do lote por tipo de evento.

## [1.2-alpha] - 2026-09-26

### Corrigido
- Pente fino e pentest: assinatura A1 real pela interface, ASO importado validado, evento rejeitado não é assinado, tabelas 13, 14, 15, 17 e 27 completas, nome fixo do certificado, `xmllint --nonet`.

## [1.1.1-alpha]

### Adicionado
- Relatórios S-5001/S-5011, múltiplos certificados e procurações, transmissão real opcional, suporte a A3 via PKCS#11 (build `-tags pkcs11`) e pacotes `.deb`, `.rpm` e `.msi`.

## [1.1-alpha]

### Segurança
- Auditoria de segurança com correções: autenticação, anti-CSRF, validação de `Host`, limites de entrada e leiautes S-1.3 aderentes ao XSD.

## [1.0-alpha]

- Primeira versão pública.

[2.0.0-alpha.1]: https://github.com/forg3/validador-esocial/compare/v1.4.0-alpha...v2.0.0-alpha.1
[1.4.0-alpha]: https://github.com/forg3/validador-esocial/compare/v1.3-alpha...v1.4.0-alpha
[1.3-alpha]: https://github.com/forg3/validador-esocial/releases/tag/v1.3-alpha
[1.2-alpha]: https://github.com/forg3/validador-esocial/releases/tag/v1.2-alpha
[1.1.1-alpha]: https://github.com/forg3/validador-esocial/releases/tag/v1.1.1-alpha
[1.1-alpha]: https://github.com/forg3/validador-esocial/releases/tag/v1.1-alpha
[1.0-alpha]: https://github.com/forg3/validador-esocial/releases/tag/v1.0-alpha
