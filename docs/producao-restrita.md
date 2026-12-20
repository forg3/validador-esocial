# Testes na Produção Restrita do eSocial

**31 dos 40 tipos de evento do empregador foram aceitos pelo governo, com código 201 e recibo.** Os outros 9 pertencem a outro tipo de declarante: 8 a órgão público e 1 a pessoa física.

A Produção Restrita é o ambiente de testes do eSocial no gov.br. Nada enviado a ela tem efeito legal.

- **Data:** 20/12/2026, em duas rodadas, no Linux.
- **Como:** cada evento passou pelo programa (gravar, assinar com e-CNPJ A1 real, transmitir, buscar o recibo), com trabalhadores fictícios.
- **Código:** rodada 1 no commit `90d6ed4`, rodada 2 no `0b22ae2`. Entre as duas mudaram só os dados do teste, não o programa.
- **Privacidade:** o próprio teste trocou CNPJ, CPF, matrículas, processos e recibos por `#`.

## O que isto prova, e o que não prova

O relato é de quem desenvolve o programa, não um atestado do governo. Os recibos ficam fora por identificarem a empresa. Para conferir, rode o mesmo teste com o seu e-CNPJ. Ele cria e altera cadastros da sua empresa no ambiente de testes (empregador, matriz, trabalhadores e folha do mês), nunca na produção:

```
ESOCIAL_PFX=arquivo.pfx ESOCIAL_PFX_SENHA=... cargo test --locked --test restrita todos_os_eventos -- --ignored --nocapture
```

Aceito quer dizer que o evento foi aceito com os dados deste roteiro, não com toda combinação possível de campos.

## Aceitos

| Evento | O que foi enviado | Rodada |
| --- | --- | --- |
| S-1000 | Empregador | 1 e 2 |
| S-1005 | Estabelecimento | 1 e 2 |
| S-1010 | Rubrica de salário | 1 e 2 |
| S-1020 | Lotação, empresa em geral | 1 e 2 |
| S-1070 | Processo judicial | 2 |
| S-1200 | Remuneração | 1 e 2 |
| S-1210 | Pagamento | 1 e 2 |
| S-1270 | Avulsos não portuários | 1 |
| S-1280 | Informações complementares | 2 |
| S-1298 | Reabertura da folha | 1 e 2 |
| S-1299 | Fechamento da folha | 1 e 2 |
| S-2190 | Registro preliminar | 1 e 2 |
| S-2200 | Admissão | 1 e 2 |
| S-2205 | Alteração cadastral | 1 e 2 |
| S-2206 | Alteração de salário | 1 e 2 |
| S-2210 | CAT de acidente típico | 1 e 2 |
| S-2220 | ASO admissional | 1 e 2 |
| S-2221 | Exame toxicológico | 1 e 2 |
| S-2230 | Afastamento por doença | 1 e 2 |
| S-2231 | Cessão de trabalhador | 1 e 2 |
| S-2240 | Condições ambientais, sem agente nocivo | 1 e 2 |
| S-2298 | Reintegração judicial | 1 e 2 |
| S-2299 | Desligamento sem justa causa | 1 e 2 |
| S-2300 | Início de diretor sem vínculo | 2 |
| S-2306 | Alteração do diretor | 2 |
| S-2399 | Término do diretor | 2 |
| S-2500 | Processo trabalhista | 2 |
| S-2501 | Tributos do processo | 2 |
| S-2555 | Consolidação dos tributos do processo | 2 |
| S-3000 | Exclusão do afastamento | 1 e 2 |
| S-3500 | Exclusão de evento do processo | 2 |

## Não aceitos

| Evento | Motivo |
| --- | --- |
| S-1202 | Remuneração de servidor com regime próprio. O governo recusou o trabalhador, que é do regime geral |
| S-2400 | Só órgão público: o governo respondeu que a natureza jurídica não permite |
| S-1207, S-2405, S-2410, S-2416, S-2418, S-2420 | Só órgão público: dependem do beneficiário do S-2400 |
| S-1260 | Só pessoa física. O programa barra antes de enviar |

Estes 9 passam no XSD oficial, mas a aceitação deles pelo governo não foi comprovada.

## Respostas da rodada 2

As inclusões do S-1000 e do S-1005 e o S-1270 foram recusados por já existirem desde a rodada 1.

| Evento | Envio | Resultado | Resposta |
| --- | --- | --- | --- |
| S-1000 | inclusão: empregador | recusado pelo governo | Conteudo do evento inválido. (código 401): 537 Já existe no sistema registro com mesmo código de identificação (chave) em período de vigência conflitante com o período informado no registro atual. Ação Sugerida: O evento somente pode ser recepcionado se não existir outro evento para a tabela com o mesmo código de identificação (chave) em período de vigência conflitante com o período informado no evento atual. Certifique-se que o código de identificação e os períodos informados estejam corretos. |
| S-1000 | alteração: empregador | aceito | Sucesso. (código 201) |
| S-1005 | inclusão: matriz | recusado pelo governo | Conteudo do evento inválido. (código 401): 537 Já existe no sistema registro com mesmo código de identificação (chave) em período de vigência conflitante com o período informado no registro atual. Ação Sugerida: O evento somente pode ser recepcionado se não existir outro evento para a tabela com o mesmo código de identificação (chave) em período de vigência conflitante com o período informado no evento atual. Certifique-se que o código de identificação e os períodos informados estejam corretos. |
| S-1005 | alteração: matriz | aceito | Sucesso. (código 201) |
| S-1010 | rubrica de salário | aceito | Sucesso. (código 201) |
| S-1020 | lotação, empresa em geral | aceito | Sucesso. (código 201) |
| S-1070 | processo judicial | aceito | Sucesso. (código 201) |
| S-2200 | admissão | aceito | Sucesso. (código 201) |
| S-2220 | ASO admissional | aceito | Sucesso. (código 201) |
| S-2220 | retificação do ASO | aceito | Sucesso. (código 201) |
| S-2240 | condições ambientais, sem agente nocivo | aceito | Sucesso. (código 201) |
| S-2210 | CAT de acidente típico | aceito | Sucesso. (código 201) |
| S-2205 | alteração cadastral | aceito | Sucesso. (código 201) |
| S-2206 | alteração de salário | aceito | Sucesso. (código 201) |
| S-2230 | afastamento por doença | aceito | Sucesso. (código 201) |
| S-3000 | exclusão do afastamento | aceito | Sucesso. (código 201) |
| S-2200 | admissão de motorista | aceito | Sucesso. (código 201) |
| S-2221 | exame toxicológico | aceito | Sucesso. (código 201) |
| S-2299 | desligamento sem justa causa | aceito | Sucesso. (código 201) |
| S-2298 | reintegração judicial | aceito | Sucesso. (código 201) |
| S-2190 | registro preliminar | aceito | Sucesso. (código 201) |
| S-3000 | exclusão do registro preliminar | aceito | Sucesso. (código 201) |
| S-2300 | início de diretor sem vínculo | aceito | Sucesso. (código 201) |
| S-2306 | alteração do diretor | aceito | Sucesso. (código 201) |
| S-2399 | término do diretor | aceito | Sucesso. (código 201) |
| S-2500 | processo trabalhista | aceito | Sucesso. (código 201) |
| S-2501 | tributos do processo | aceito | Sucesso. (código 201) |
| S-2555 | consolidação dos tributos do processo | aceito | Sucesso. (código 201) |
| S-3500 | exclusão de evento do processo | aceito | Sucesso. (código 201) |
| S-1200 | remuneração | aceito | Sucesso. (código 201) |
| S-1210 | pagamento | aceito | Sucesso. (código 201) |
| S-1270 | avulsos não portuários | recusado pelo governo | Conteudo do evento inválido. (código 401): 106 Foi localizado no sistema um evento em duplicidade com o evento a ser enviado, mesmo Tipo de Inscrição, Número de Inscrição, Período de Apuração. |
| S-1280 | informações complementares | aceito | Sucesso. (código 201) |
| S-1299 | fechamento da folha | aceito | Sucesso. (código 201) |
| S-1298 | reabertura da folha | aceito | Sucesso. (código 201) |
| S-3000 | exclusão do S-1270 | não enviado | o evento de que ele depende não foi aceito |
| S-3000 | exclusão do S-1280 | aceito | Sucesso. (código 201) |
| S-2231 | cessão de trabalhador | aceito | Sucesso. (código 201) |
| S-1202 | remuneração de servidor, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 764 Este evento de remuneração não pode ser utilizado para esta categoria de trabalhador. Ação Sugerida: O evento S-1200 só pode ser aceito para trabalhadores amparados pelo Regime Geral de Previdência Social – RGPS ou por Regime de Previdência Social no Exterior, exceto nos casos em que o Tipo de Regime Trabalhista for CLT e todas as rubricas de Contribuição Previdenciária e IRRF forem informativas e com incidência [00] e [09] respectivamente. Para trabalhadores amparados pelo Regime Próprio de Previdência Social ou Regime dos Militares - RPPS, deve ser usado o evento S-1202. [/eSocial/evtRmnRPPS/dmDev/codCateg] |
| S-1207 | benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1514 O benefício deve estar ativo no período de apuração. Ação sugerida: o benefício deve estar ativo no período de apuração, ou seja, [perApur] deve ser igual ou posterior ao mês/ano da data de início do benefício indicada em S-2410 e, se não existir reativação (S-2418) com data posterior à cessação, igual ou inferior ao mês/ano da data de cessação (indicada em S-2420). [/eSocial/evtBenPrRP/dmDev/nrBeneficio]; 1556 Para eventos de Remuneração de Servidor vinculado ao Regime Próprio de Previdência Social, a rubrica deve ter Código de Incidência para Contribuições do Regime Próprio de Previdência Social - RPPS/Regime Militar. [/eSocial/evtBenPrRP/dmDev/infoPerApur/ideEstab/itensRemun/codRubr] |
| S-2400 | beneficiário, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1613 O evento só é permitido para contribuintes que possuam Natureza Jurídica igual a 1XX-X, 201-1, 203-8 ou 307-7 [/eSocial/evtCdBenefIn/ideEmpregador/nrInsc] |
| S-2405 | alteração de beneficiário, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1515 A data deverá ser maior que a data de início do beneficiário informada no evento S-2400. |
| S-2410 | início de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1540 Não foi encontrado Cadastro de Beneficiário no RET para o CPF. Ação Sugerida: Verifique se existe o Cadastro do Beneficiário, e se a informação em 'cadIni' e 'dtIniBeneficio' estão corretas. Se cadIni=[S], o cadastro do beneficiário deve ter data de início igual à data de obrigatoriedade dos eventos não periódicos para o ente público no eSocial. Se [indSitBenef] = [1], o cadastro do beneficiário deve ter data de início igual ou anterior a [dtIniBeneficio] ou a [dtPublic], caso este campo tenha sido informado. Se [indSitBenef] = [2, 3], o cadastro do beneficiário deve ter data de início igual ou anterior a [dtTransf] ou [dtAltCPF], respectivamente. [/eSocial/evtCdBenIn/beneficiario/cpfBenef]; 911 Data/Período # inválido. Ação Sugerida: a data/período informado deve ser anterior ao início de obrigatoriedade do empregador ao eSocial. Data de Obrigatoriedade: #; Grupo de Obrigatoriedade: Grupo 2.; 1991 O campo/grupo Informações relativas à homologação do benefício pelo Tribunal de Contas  deve ser informado para benefício com data a partir de # |
| S-2416 | alteração de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1442 O benefício deve estar ativo na data do evento. No evento S-2416, a data de alteração deve ser posterior à data de início do benefício e igual ou anterior à data de cessação. No evento S-2420, a data de cessação deve ser igual ou posterior à data de início do benefício. No caso de sucessão ou mudança de CPF, deve ser igual ou posterior à data da transferência ou à data de alteração do CPF, respectivamente. [/eSocial/evtCdBenAlt/ideBeneficio/nrBeneficio] |
| S-2418 | reativação de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1542 Data inválida. Ação Sugerida: Deve ser posterior à data de cessação do benefício. [/eSocial/evtReativBen/infoReativ/dtEfetReativ]; 1543 Data inválida. Ação Sugerida: Deve ser uma data igual ou anterior à data da efetiva reativação do benefício e posterior à data de sua cessação. [/eSocial/evtReativBen/infoReativ/dtEfeito] |
| S-2420 | término de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1442 O benefício deve estar ativo na data do evento. No evento S-2416, a data de alteração deve ser posterior à data de início do benefício e igual ou anterior à data de cessação. No evento S-2420, a data de cessação deve ser igual ou posterior à data de início do benefício. No caso de sucessão ou mudança de CPF, deve ser igual ou posterior à data da transferência ou à data de alteração do CPF, respectivamente. [/eSocial/evtCdBenTerm/ideBeneficio/nrBeneficio] |
| S-1260 | produção rural, só pessoa física | recusado pelo programa | Falta corrigir 2 ponto(s). Nada foi gravado. tpInsc: o valor "1" não é aceito nrInsc: o valor "#" não é aceito Informações de identificação do evento ideEvento * Informe [1] para arquivo origin |

## Respostas da rodada 1

| Evento | Envio | Resultado | Resposta |
| --- | --- | --- | --- |
| S-1000 | inclusão do empregador | aceito | Sucesso. (código 201) |
| S-1005 | inclusão da matriz | aceito | Sucesso. (código 201) |
| S-1010 | rubrica de salário | aceito | Sucesso. (código 201) |
| S-1020 | lotação, empresa em geral | aceito | Sucesso. (código 201) |
| S-1070 | processo judicial | recusado pelo governo | Conteudo do evento inválido. (código 401): 1040 Número de Processo Inválido. Ação sugerida: Certificar que este tipo de processo pode ser utilizado para suspensão de débitos tributários perante a RFB. [/eSocial/evtTabProcesso/infoProcesso/inclusao/dadosProc/indMatProc] |
| S-2200 | admissão | aceito | Sucesso. (código 201) |
| S-2220 | ASO admissional | aceito | Sucesso. (código 201) |
| S-2220 | retificação do ASO | aceito | Sucesso. (código 201) |
| S-2240 | condições ambientais, sem agente nocivo | aceito | Sucesso. (código 201) |
| S-2210 | CAT de acidente típico | aceito | Sucesso. (código 201) |
| S-2205 | alteração cadastral | aceito | Sucesso. (código 201) |
| S-2206 | alteração de salário | aceito | Sucesso. (código 201) |
| S-2230 | afastamento por doença | aceito | Sucesso. (código 201) |
| S-3000 | exclusão do afastamento | aceito | Sucesso. (código 201) |
| S-2200 | admissão de motorista | aceito | Sucesso. (código 201) |
| S-2221 | exame toxicológico | aceito | Sucesso. (código 201) |
| S-2299 | desligamento sem justa causa | aceito | Sucesso. (código 201) |
| S-2298 | reintegração judicial | aceito | Sucesso. (código 201) |
| S-2190 | registro preliminar | aceito | Sucesso. (código 201) |
| S-3000 | exclusão do registro preliminar | aceito | Sucesso. (código 201) |
| S-2300 | início de diretor sem vínculo | recusado pelo governo | Conteudo do evento inválido. (código 401): 8 Grupo 'Estabelecimento onde o trabalhador exercerá suas atividades' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtTSVInicio/infoTSVInicio/infoComplementares] |
| S-2306 | alteração do diretor | recusado pelo governo | Conteudo do evento inválido. (código 401): 303 Não foi localizado o contrato de trabalho do trabalhador CPF: #, Matrícula: D# e Categoria: Desconhecida. Ação Sugerida: Utilize o evento S-2300 - Trabalhador Sem Vínculo de Emprego/Estatutário – Início, para cadastramento do contrato de trabalho conforme tabela 1 (Categorias de Trabalhadores).; 304 Não existe um Contrato de Trabalho para o CPF: # e Matrícula: D# ou este encontra-se encerrado na data do evento. |
| S-2399 | término do diretor | recusado pelo governo | Conteudo do evento inválido. (código 401): 304 Não existe um Contrato de Trabalho para o CPF: # e Matrícula: D# ou este encontra-se encerrado na data do evento.; 303 Não foi localizado o contrato de trabalho do trabalhador CPF: #, Matrícula: D# e Categoria: Desconhecida. Ação Sugerida: Utilize o evento S-2300 - Trabalhador Sem Vínculo de Emprego/Estatutário – Início, para cadastramento do contrato de trabalho conforme tabela 1 (Categorias de Trabalhadores). |
| S-2500 | processo trabalhista | recusado pelo governo | Conteudo do evento inválido. (código 401): 8 Grupo 'Grau de Exposição a Agentes Nocivos' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtProcTrab/ideTrab/infoContr/ideEstab/infoVlr/idePeriodo/baseCalculo] |
| S-2501 | tributos do processo | recusado pelo governo | Conteudo do evento inválido. (código 401): 1839 Período inválido. Ação Sugerida: O período informado deverá ser igual ou posterior ao mês/ano da data da sentença ou homologação (dtSent) ou da data da conciliação (dtCCP) existente no evento S-2500 para o processo trabalhista indicado no campo Número do processo trabalhista (nrProcTrab). [/eSocial/evtContProc/ideProc/perApurPgto]; 1384 O CPF # não foi encontrado em um evento de Processo Trabalhista com mesmo Número de Processo ou a origem do processo é igual a "Justiça Comum". Ação Sugerida: Será necessário confirmar a existência de um evento de Processo Trabalhista que possua o mesmo CPF do trabalhador e número de processo no eSocial cuja origem seja diferente de Justiça Comum. [/eSocial/evtContProc/ideTrab/@cpfTrab] |
| S-2555 | consolidação dos tributos do processo | recusado pelo governo | Conteudo do evento inválido. (código 401): 1956 Não é possível aceitar o evento de Solicitação de Consolidação das Informações de Tributos Decorrentes de Processo Trabalhista, pois não foi identificado respectivo evento de Informações de Tributos Decorrentes de Processo Trabalhista com mesmo número de processo trabalhista e período de apuração do pagamento e campo de número sequencial preenchido. |
| S-3500 | exclusão de evento do processo | não enviado | o evento de que ele depende não foi aceito |
| S-1200 | remuneração | aceito | Sucesso. (código 201) |
| S-1210 | pagamento | aceito | Sucesso. (código 201) |
| S-1270 | avulsos não portuários | aceito | Sucesso. (código 201) |
| S-1280 | informações complementares | recusado pelo governo | Conteudo do evento inválido. (código 401): 1254 O evento é incompatível com a classificação tributária do empregador. Classificação tributária: 99. Ação Sugerida: O evento S-1280 – Informações Complementares aos Eventos Periódicos – somente pode ser enviado por empregador cuja classificação tributária seja igual a [02,99] e indicativo de desoneração da folha (campo indDesFolha, informado no evento S-1000 – Informações do Empregador/Contribuinte e Órgão Público) igual a [1] ou, cuja classificação tributária seja igual a [03,09] ou se for informada a data da transformação em sociedade de fins lucrativos (campo dtTrans11096 no evento S-1000).; 553 Grupo 'Substituição da Contribuição Patronal' não deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtInfoComplPer] |
| S-1299 | fechamento da folha | aceito | Sucesso. (código 201) |
| S-1298 | reabertura da folha | aceito | Sucesso. (código 201) |
| S-2231 | cessão de trabalhador | aceito | Sucesso. (código 201) |
| S-1202 | remuneração de servidor, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 8 Grupo 'Remuneração no período de apuração' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtRmnRPPS/dmDev]; 8 Grupo 'Remuneração em Períodos Anteriores' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtRmnRPPS/dmDev] |
| S-1207 | benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 8 Grupo 'Informações relativas a períodos anteriores' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtBenPrRP/dmDev] |
| S-2400 | beneficiário, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1613 O evento só é permitido para contribuintes que possuam Natureza Jurídica igual a 1XX-X, 201-1, 203-8 ou 307-7 [/eSocial/evtCdBenefIn/ideEmpregador/nrInsc]; 1 Campo de preenchimento obrigatório: Sexo. [/eSocial/evtCdBenefIn/beneficiario/sexo]; 1 Campo de preenchimento obrigatório: Data de Reconhecimento da Incapacidade. [/eSocial/evtCdBenefIn/beneficiario/dtIncFisMen] |
| S-2405 | alteração de beneficiário, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1515 A data deverá ser maior que a data de início do beneficiário informada no evento S-2400. |
| S-2410 | início de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1540 Não foi encontrado Cadastro de Beneficiário no RET para o CPF. Ação Sugerida: Verifique se existe o Cadastro do Beneficiário, e se a informação em 'cadIni' e 'dtIniBeneficio' estão corretas. Se cadIni=[S], o cadastro do beneficiário deve ter data de início igual à data de obrigatoriedade dos eventos não periódicos para o ente público no eSocial. Se [indSitBenef] = [1], o cadastro do beneficiário deve ter data de início igual ou anterior a [dtIniBeneficio] ou a [dtPublic], caso este campo tenha sido informado. Se [indSitBenef] = [2, 3], o cadastro do beneficiário deve ter data de início igual ou anterior a [dtTransf] ou [dtAltCPF], respectivamente. [/eSocial/evtCdBenIn/beneficiario/cpfBenef]; 911 Data/Período # inválido. Ação Sugerida: a data/período informado deve ser anterior ao início de obrigatoriedade do empregador ao eSocial. Data de Obrigatoriedade: #; Grupo de Obrigatoriedade: Grupo 2.; 1991 O campo/grupo Informações relativas à homologação do benefício pelo Tribunal de Contas  deve ser informado para benefício com data a partir de # |
| S-2416 | alteração de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1442 O benefício deve estar ativo na data do evento. No evento S-2416, a data de alteração deve ser posterior à data de início do benefício e igual ou anterior à data de cessação. No evento S-2420, a data de cessação deve ser igual ou posterior à data de início do benefício. No caso de sucessão ou mudança de CPF, deve ser igual ou posterior à data da transferência ou à data de alteração do CPF, respectivamente. [/eSocial/evtCdBenAlt/ideBeneficio/nrBeneficio]; 8 Grupo 'Informações referentes à suspensão do benefício' deve ser preenchido. Verifique as condições de preenchimento no leiaute. [/eSocial/evtCdBenAlt/infoBenAlteracao/dadosBeneficio] |
| S-2418 | reativação de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1542 Data inválida. Ação Sugerida: Deve ser posterior à data de cessação do benefício. [/eSocial/evtReativBen/infoReativ/dtEfetReativ]; 1543 Data inválida. Ação Sugerida: Deve ser uma data igual ou anterior à data da efetiva reativação do benefício e posterior à data de sua cessação. [/eSocial/evtReativBen/infoReativ/dtEfeito] |
| S-2420 | término de benefício, só órgão público | recusado pelo governo | Conteudo do evento inválido. (código 401): 1442 O benefício deve estar ativo na data do evento. No evento S-2416, a data de alteração deve ser posterior à data de início do benefício e igual ou anterior à data de cessação. No evento S-2420, a data de cessação deve ser igual ou posterior à data de início do benefício. No caso de sucessão ou mudança de CPF, deve ser igual ou posterior à data da transferência ou à data de alteração do CPF, respectivamente. [/eSocial/evtCdBenTerm/ideBeneficio/nrBeneficio] |
| S-1260 | produção rural, só pessoa física | recusado pelo programa | Falta corrigir 2 ponto(s). Nada foi gravado. tpInsc: o valor "1" não é aceito nrInsc: o valor "#" não é aceito Informações de identificação do evento ideEvento * Informe [1] para arquivo origin |
