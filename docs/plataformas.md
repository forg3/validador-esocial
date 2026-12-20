# O mesmo resultado em cada sistema

Medido em 20/12/2026, em máquinas reais do GitHub. O roteiro se repete a cada envio ao repositório, em `.github/workflows/construir.yml`, e a publicação só sai se tudo passar.

## Resultado

462 verificações em 5 sistemas, 0 diferenças: XML dos 40 eventos, conferência no XSD, resumo e assinatura, recusa de XML errado, gravação pela tela, envio a um governo simulado, planilhas (UTF-8, Windows-1252, UTF-16), mensagens de erro e queda do programa.

| O que foi testado | Onde |
| :-- | :-- |
| Testes do programa e roteiro comparativo | Linux x86_64 e ARM, Windows Server 2025, macOS 15 Intel e Apple Silicon |
| Instalar o pacote e abrir | Debian 12 e 13, Ubuntu 20.04, 22.04 e 24.04, Fedora, AlmaLinux 8, openSUSE 15.6, Arch |
| Instalar o MSI, abrir como usuário comum e desinstalar | Windows Server 2022 e 2025, Windows 11 ARM (com a emulação x64 do próprio Windows) |
| Atualizar do MSI 1.4 para o 2.0 com os dados | Windows Server 2025 |
| Abrir o pacote | macOS 15 e 26, e Homebrew |
| Telas em 1280 e 390 px, sem erro no console | Chrome, Edge, Firefox e WebKit (motor do Safari) |

## Medidas da versão 2

As máquinas são diferentes; os números servem para ver se algum sistema ficou fora da linha, não para comparar processadores.

| Medida | Linux x86_64 | Linux ARM | macOS Intel | macOS ARM | Windows |
| :-- | --: | --: | --: | --: | --: |
| Conferir no XSD (ms) | 0,03 | 0,03 | 0,05 | 0,02 | 0,03 |
| Assinar (ms) | 0,35 | 0,78 | 0,53 | 0,63 | 0,26 |
| Gravar um evento (ms) | 2,5 | 2,3 | 4,5 | 2,2 | 3,0 |
| Fila (ms) | 0,9 | 0,9 | 2,0 | 0,8 | 1,1 |
| Painel (ms) | 0,4 | 0,5 | 0,9 | 0,4 | 0,6 |
| Iniciar o executável (ms) | 1,5 | 1,7 | 8,5 | 8,2 | 7,7 |
| Abrir, entrar e fechar (ms) | 31 | 29 | 147 | 122 | 516 |
| Executável (MB) | 15,4 | 14,5 | 13,7 | 12,9 | 15,0 |

## A versão 1.4 (Go) nos mesmos sistemas

| | Linux | macOS | Windows |
| :-- | :-- | :-- | :-- |
| Testes dela | 105 de 105 | 105 de 105 | 102 de 105 (3 de permissão de arquivo) |
| XML com campo inventado, sem `xmllint` no computador | aceito | aceito | aceito |
| Programa instalado pelo MSI, usuário comum | | | não abre |
| Programa instalado pelo MSI, administrador | | | abre e grava os dados na pasta do programa |

Na versão 2 a conferência pelo XSD está dentro do programa, e os dados ficam na pasta do usuário.

## Governo

Em 20/12/2026, com e-CNPJ A1 real e trabalhadores fictícios, a Produção Restrita aceitou 31 dos 40 tipos de evento, com código 201 e recibo. Detalhe e respostas: [producao-restrita.md](producao-restrita.md). Teste: `tests/restrita.rs`, no Linux.

## Não testado

Windows 10 e Windows 11 em processador Intel ou AMD, macOS 11 a 14, o aplicativo Safari e a aceitação, pelo governo, dos 9 eventos próprios de órgão público e de pessoa física.
