//! Produção Restrita, o ambiente de testes do governo. Fala com a internet, por isso só roda quando pedido:
//!
//!   cargo test --test restrita -- --ignored --nocapture
//!
//! Sem certificado real confere só o TLS e a recusa. Com ESOCIAL_PFX e ESOCIAL_PFX_SENHA passa os 40 eventos
//! pelo programa (gravar, assinar, transmitir, buscar o recibo) com trabalhadores fictícios. O mesmo roteiro roda
//! sem internet contra um governo de mentira. Nunca usa o ambiente de produção.
#[path = "aceite/ambiente.rs"]
#[allow(dead_code)]
mod ambiente;
mod apoio;
use ambiente::{App, entre};
use apoio::var;
use chrono::{Days, Local, NaiveDate};
use std::collections::BTreeSet;
use std::time::Duration;
use validador_esocial::leiaute::Campos;
use validador_esocial::{catalogo, certificado, documento, governo};

#[test]
#[ignore = "fala com o servidor do governo"]
fn tls_com_certificado_desconhecido_e_recusado() {
    let c = certificado::abrir(&apoio::pfx("EMPRESA DE TESTE:11222333000181", 30), apoio::SENHA).unwrap();
    let t = std::time::Instant::now();
    let e = governo::consultar(2, "1.2.202612.0000000000000000001", &c).expect_err("certificado autoassinado não entra");
    println!("resposta em {:?}: {e}", t.elapsed());
    // Chegar ao HTTP 403 prova que a renegociação do TLS foi até o fim.
    assert!(e.to_string().contains("403"), "{e}");
}

fn cpf_ficticio() -> String {
    let n = Local::now().timestamp_micros().unsigned_abs() % 1_000_000_000;
    std::thread::sleep(Duration::from_millis(2));
    (0..100).map(|dv| format!("{n:09}{dv:02}")).find(|c| documento::cpf_valido(c)).expect("todo prefixo tem DV")
}

/// Número no padrão do CNJ com o dígito verificador certo. `orgao` = segmento, tribunal e vara.
fn processo(orgao: &str) -> String {
    let n = Local::now().timestamp().unsigned_abs() % 10_000_000;
    let resto = format!("{n:07}2026{orgao}");
    let dv = 98 - format!("{resto}00").parse::<u128>().unwrap() % 97;
    format!("{n:07}{dv:02}2026{orgao}")
}

/// Troca todo número comprido (CNPJ, CPF, recibo, matrícula, processo) por `#`: o relatório é público.
fn sem_numeros(t: &str) -> String {
    let mut s = String::new();
    let mut num = String::new();
    for c in t.chars().chain(['\n']) {
        if c.is_ascii_digit() || (!num.is_empty() && matches!(c, '.' | '-' | '/')) {
            num.push(c);
            continue;
        }
        let data = NaiveDate::parse_from_str(num.trim_end_matches('.'), "%Y-%m-%d").is_ok();
        let longo = num.chars().filter(char::is_ascii_digit).count() >= 8 && !data;
        s += if longo { "#" } else { &num };
        num.clear();
        s.push(c);
    }
    s.trim_end().replace(['\n', '|'], " ")
}

fn sem_entidades(t: &str) -> String {
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#x2f;", "/"), ("&amp;", "&")]
        .iter()
        .fold(t.to_string(), |t, (a, b)| t.replace(a, b))
}

struct Passo {
    codigo: &'static str,
    oque: String,
    situacao: &'static str,
    resposta: String,
}

struct Roteiro {
    app: App,
    senha: String,
    espera: Duration,
    relatorio: std::path::PathBuf,
    passos: Vec<Passo>,
}

type Par<'a> = (&'a str, &'a str);

fn campos(pares: &[Par]) -> Campos {
    pares.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

impl Roteiro {
    fn anotar(&mut self, codigo: &'static str, oque: &str, situacao: &'static str, resposta: &str) {
        let p = Passo { codigo, oque: oque.into(), situacao, resposta: sem_numeros(resposta) };
        println!("{:2} {codigo} {oque}: {situacao} | {}", self.passos.len() + 1, p.resposta);
        self.passos.push(p);
        // A cada passo, para uma queda no meio não perder o que já foi respondido.
        std::fs::write(&self.relatorio, self.tabela()).unwrap();
    }

    fn tabela(&self) -> String {
        let mut t = String::from("| Evento | Envio | Resultado | Resposta |\n| --- | --- | --- | --- |\n");
        for p in &self.passos {
            t += &format!("| {} | {} | {} | {} |\n", p.codigo, p.oque, p.situacao, p.resposta);
        }
        t
    }

    fn detalhe(&self, id: &str, a: &str, b: &str) -> String {
        let t = self.app.tela(&format!("/fila/{id}/detalhes"));
        sem_entidades(entre(&t, a, b).trim())
    }

    /// Passa o evento pelo programa, do jeito que a pessoa faz na tela. Devolve o recibo, se o governo aceitou.
    fn enviar(&mut self, codigo: &'static str, oque: &str, c: &Campos) -> Option<String> {
        let antes = self.app.ids();
        let r = self.app.post(&format!("/eventos/{codigo}"), &c.iter().collect::<Vec<_>>());
        let Some(id) = self.app.ids().into_iter().find(|i| !antes.contains(i)) else {
            let erros = ambiente::so_erros(&r.corpo);
            let texto = erros.split('<').filter_map(|p| p.split_once('>')).map(|(_, t)| t.trim()).filter(|t| !t.is_empty());
            let texto = texto.collect::<Vec<_>>().join(" ");
            self.anotar(codigo, oque, "recusado pelo programa", &sem_entidades(&texto).chars().take(200).collect::<String>());
            return None;
        };
        assert!(self.app.xml(&id).contains("<tpAmb>2</tpAmb>"), "{codigo}: só o ambiente de testes");
        let senha = [("senha_a1", self.senha.clone())];
        for acao in ["assinar", "transmitir"] {
            self.app.post(&format!("/fila/{id}/{acao}"), &senha);
        }
        let protocolo = self.detalhe(&id, "<dt>Protocolo</dt><dd class=\"mono\">", "<");
        if protocolo != "--" {
            for _ in 0..20 {
                std::thread::sleep(self.espera);
                self.app.post(&format!("/fila/{id}/recibo"), &senha);
                if !self.app.linha(&id).to_lowercase().contains("aguardando") {
                    break;
                }
            }
        }
        let recibo = self.detalhe(&id, "<dt>Recibo</dt><dd class=\"mono\">", "<");
        let resposta = self.detalhe(&id, "<div class=\"log-box\">", "</div>");
        let situacao = match (recibo.as_str(), protocolo.as_str()) {
            ("--", "--") => "não entregue",
            ("--", _) if self.app.linha(&id).to_lowercase().contains("aguardando") => "sem resposta",
            ("--", _) => "recusado pelo governo",
            _ => "aceito",
        };
        self.anotar(codigo, oque, situacao, &resposta);
        Some(recibo).filter(|r| r != "--")
    }

    fn incluir_ou_alterar(&mut self, codigo: &'static str, oque: &str, c: &Campos) {
        if self.enviar(codigo, &format!("inclusão: {oque}"), c).is_none() {
            let c = c.iter().map(|(k, v)| (k.replace("/inclusao/", "/alteracao/"), v.clone())).collect();
            self.enviar(codigo, &format!("alteração: {oque}"), &c);
        }
    }

    /// Exclusão e retificação só existem com o recibo do evento original.
    fn com_recibo(&mut self, codigo: &'static str, oque: &str, recibo: Option<String>, f: impl Fn(&str) -> Campos) {
        match recibo {
            Some(r) => {
                self.enviar(codigo, oque, &f(&r));
            }
            None => self.anotar(codigo, oque, "não enviado", "o evento de que ele depende não foi aceito"),
        }
    }
}

struct Pessoa {
    cpf: String,
    matricula: String,
}

fn pessoa(letra: &str) -> Pessoa {
    Pessoa { cpf: cpf_ficticio(), matricula: format!("{letra}{}", Local::now().timestamp()) }
}

fn com_prefixo(c: &mut Campos, base: &str, pares: &[Par]) {
    c.extend(pares.iter().map(|(k, v)| (format!("{base}/{k}"), v.to_string())));
}

const ENDERECO: &[Par] = &[
    ("tpLograd", "R"),
    ("dscLograd", "Rua de Teste"),
    ("nrLograd", "100"),
    ("bairro", "Centro"),
    ("cep", "80010000"),
    ("codMunic", "4106902"),
    ("uf", "PR"),
];
/// CNPJ que a Produção Restrita já aceitou como sindicato.
const OUTRO_CNPJ: &str = "37115367003500";

fn cadastro(p: &Pessoa) -> Campos {
    let mut c = campos(&[("ideEvento/indRetif", "1")]);
    let t = "trabalhador";
    com_prefixo(
        &mut c,
        t,
        &[("cpfTrab", &p.cpf), ("nmTrab", "Trabalhador de Teste"), ("sexo", "M"), ("racaCor", "3"), ("grauInstr", "07")],
    );
    com_prefixo(&mut c, &format!("{t}/nascimento"), &[("dtNascto", "1990-05-10"), ("paisNascto", "105"), ("paisNac", "105")]);
    com_prefixo(&mut c, &format!("{t}/endereco/brasil"), ENDERECO);
    c
}

/// Contrato como aparece na admissão e na alteração contratual.
fn contrato(doc: &str, cargo: &str, cbo: &str, salario: &str) -> Vec<(String, String)> {
    [
        ("nmCargo", cargo),
        ("CBOCargo", cbo),
        ("codCateg", "101"),
        ("remuneracao/vrSalFx", salario),
        ("remuneracao/undSalFixo", "5"),
        ("duracao/tpContr", "1"),
        ("localTrabalho/localTrabGeral/tpInsc", "1"),
        ("localTrabalho/localTrabGeral/nrInsc", doc),
        ("horContratual/qtdHrsSem", "44"),
        ("horContratual/tpJornada", "13"),
        ("horContratual/tmpParc", "0"),
        ("horContratual/horNoturno", "N"),
        ("horContratual/dscJorn", "Segunda a sexta, das 8h às 17h48, com 1h de intervalo"),
    ]
    .map(|(k, v)| (format!("infoContrato/{k}"), v.to_string()))
    .into()
}

fn admissao(p: &Pessoa, doc: &str, cargo: &str, cbo: &str, dia: &str) -> Campos {
    let mut c = cadastro(p);
    com_prefixo(&mut c, "vinculo", &[("matricula", &p.matricula), ("tpRegTrab", "1"), ("tpRegPrev", "1"), ("cadIni", "N")]);
    let clt = [
        ("dtAdm", dia),
        ("tpAdmissao", "1"),
        ("indAdmissao", "1"),
        ("tpRegJor", "1"),
        ("natAtividade", "1"),
        ("cnpjSindCategProf", OUTRO_CNPJ),
    ];
    com_prefixo(&mut c, "vinculo/infoRegimeTrab/infoCeletista", &clt);
    c.extend(contrato(doc, cargo, cbo, "2800.00").into_iter().map(|(k, v)| (format!("vinculo/{k}"), v)));
    c
}

fn do_vinculo(p: &Pessoa, resto: &[Par]) -> Campos {
    let mut c = campos(&[("ideEvento/indRetif", "1"), ("ideVinculo/cpfTrab", &p.cpf), ("ideVinculo/matricula", &p.matricula)]);
    c.extend(campos(resto));
    c
}

/// Os 40 eventos, na ordem em que um depende do outro.
fn percorrer(r: &mut Roteiro, doc: &str) {
    let hoje = Local::now().date_naive();
    let (amanha, ontem) = ((hoje + Days::new(1)).to_string(), hoje - Days::new(1));
    let mes = ontem.format("%Y-%m").to_string();
    let (dia, ontem, hoje) = (ontem, ontem.to_string(), hoje.to_string());
    let unico = Local::now().timestamp().to_string();
    let (rubrica, lotacao, nr_proc) = (format!("R{unico}"), format!("L{unico}"), processo("5090001"));
    let (t1, t2, t3, tsv) = (pessoa("A"), pessoa("B"), pessoa("C"), pessoa("D"));

    // Tabelas. Da segunda vez em diante o empregador e a matriz já existem, e o caminho é a alteração.
    // A desoneração da folha é o que permite o S-1280.
    let mut c = Campos::new();
    com_prefixo(&mut c, "infoEmpregador/inclusao", &[("idePeriodo/iniValid", &mes)]);
    let cad = [("classTrib", "99"), ("indCoop", "0"), ("indConstr", "0"), ("indDesFolha", "1")];
    com_prefixo(&mut c, "infoEmpregador/inclusao/infoCadastro", &cad);
    r.incluir_ou_alterar("S-1000", "empregador", &c);
    let mut c = Campos::new();
    let est = [("ideEstab/tpInsc", "1"), ("ideEstab/nrInsc", doc), ("ideEstab/iniValid", &mes), ("dadosEstab/cnaePrep", "7119704")];
    com_prefixo(&mut c, "infoEstab/inclusao", &est);
    r.incluir_ou_alterar("S-1005", "matriz", &c);
    let mut c = Campos::new();
    com_prefixo(&mut c, "infoRubrica/inclusao/ideRubrica", &[("codRubr", &rubrica), ("ideTabRubr", "TESTE"), ("iniValid", &mes)]);
    let dados = [
        ("dscRubr", "Salario de teste"),
        ("natRubr", "1000"),
        ("tpRubr", "1"),
        ("codIncCP", "11"),
        ("codIncIRRF", "11"),
        ("codIncFGTS", "11"),
    ];
    com_prefixo(&mut c, "infoRubrica/inclusao/dadosRubrica", &dados);
    r.enviar("S-1010", "rubrica de salário", &c);
    // O código de terceiros depende da classificação tributária que o governo tem da empresa.
    let mut simples = false;
    for (terceiros, oque) in [("0115", "lotação, empresa em geral"), ("0000", "lotação, Simples Nacional")] {
        let mut c = Campos::new();
        let lot = [
            ("ideLotacao/codLotacao", lotacao.as_str()),
            ("ideLotacao/iniValid", &mes),
            ("dadosLotacao/tpLotacao", "01"),
            ("dadosLotacao/fpasLotacao/fpas", "515"),
            ("dadosLotacao/fpasLotacao/codTercs", terceiros),
        ];
        com_prefixo(&mut c, "infoLotacao/inclusao", &lot);
        simples = terceiros == "0000";
        if r.enviar("S-1020", oque, &c).is_some() {
            break;
        }
    }
    // Suspensão de tributo só vale com processo da Justiça Federal.
    let tributario = processo("4047000");
    let mut c = Campos::new();
    let proc = [
        ("ideProcesso/tpProc", "2"),
        ("ideProcesso/nrProc", tributario.as_str()),
        ("ideProcesso/iniValid", &mes),
        ("dadosProc/indAutoria", "1"),
        ("dadosProc/indMatProc", "1"),
        ("dadosProc/dadosProcJud/ufVara", "PR"),
        ("dadosProc/dadosProcJud/codMunic", "4106902"),
        ("dadosProc/dadosProcJud/idVara", "1"),
        ("dadosProc/infoSusp[1]/codSusp", "1"),
        ("dadosProc/infoSusp[1]/indSusp", "04"),
        ("dadosProc/infoSusp[1]/dtDecisao", &ontem),
        ("dadosProc/infoSusp[1]/indDeposito", "N"),
    ];
    com_prefixo(&mut c, "infoProcesso/inclusao", &proc);
    r.enviar("S-1070", "processo judicial", &c);

    // Trabalhador 1: admissão, saúde e segurança, alterações e afastamento.
    r.enviar("S-2200", "admissão", &admissao(&t1, doc, "Pedreiro", "715210", &ontem));
    let aso = |resto: &[Par]| {
        let mut c = do_vinculo(
            &t1,
            &[
                ("exMedOcup/tpExameOcup", "0"),
                ("exMedOcup/aso/dtAso", &ontem),
                ("exMedOcup/aso/resAso", "1"),
                ("exMedOcup/aso/exame[1]/dtExm", &ontem),
                ("exMedOcup/aso/exame[1]/procRealizado", "0295"),
                ("exMedOcup/aso/medico/nmMed", "Medico de Teste"),
                ("exMedOcup/aso/medico/nrCRM", "12345"),
                ("exMedOcup/aso/medico/ufCRM", "PR"),
            ],
        );
        c.extend(campos(resto));
        c
    };
    let recibo = r.enviar("S-2220", "ASO admissional", &aso(&[]));
    r.com_recibo("S-2220", "retificação do ASO", recibo, |n| aso(&[("ideEvento/indRetif", "2"), ("ideEvento/nrRecibo", n)]));
    let c = do_vinculo(
        &t1,
        &[
            ("infoExpRisco/dtIniCondicao", &ontem),
            ("infoExpRisco/infoAmb[1]/localAmb", "1"),
            ("infoExpRisco/infoAmb[1]/dscSetor", "Obra"),
            ("infoExpRisco/infoAmb[1]/tpInsc", "1"),
            ("infoExpRisco/infoAmb[1]/nrInsc", doc),
            ("infoExpRisco/infoAtiv/dscAtivDes", "Assentar tijolos e preparar argamassa"),
            ("infoExpRisco/agNoc[1]/codAgNoc", "09.01.001"),
            ("infoExpRisco/respReg[1]/cpfResp", &t2.cpf),
        ],
    );
    r.enviar("S-2240", "condições ambientais, sem agente nocivo", &c);
    let mut c = apoio::cat_completa(dia);
    c.extend(do_vinculo(&t1, &[("cat/localAcidente/ideLocalAcid/nrInsc", doc)]));
    r.enviar("S-2210", "CAT de acidente típico", &c);
    let mut c = campos(&[("ideEvento/indRetif", "1"), ("ideTrabalhador/cpfTrab", &t1.cpf), ("alteracao/dtAlteracao", &hoje)]);
    let d = "alteracao/dadosTrabalhador";
    com_prefixo(
        &mut c,
        d,
        &[("nmTrab", "Trabalhador de Teste"), ("sexo", "M"), ("racaCor", "3"), ("estCiv", "2"), ("grauInstr", "07"), ("paisNac", "105")],
    );
    com_prefixo(&mut c, &format!("{d}/endereco/brasil"), ENDERECO);
    r.enviar("S-2205", "alteração cadastral", &c);
    let mut c = do_vinculo(
        &t1,
        &[
            ("altContratual/dtAlteracao", &hoje),
            ("altContratual/vinculo/tpRegPrev", "1"),
            ("altContratual/vinculo/infoRegimeTrab/infoCeletista/tpRegJor", "1"),
            ("altContratual/vinculo/infoRegimeTrab/infoCeletista/natAtividade", "1"),
            ("altContratual/vinculo/infoRegimeTrab/infoCeletista/cnpjSindCategProf", OUTRO_CNPJ),
        ],
    );
    c.extend(contrato(doc, "Pedreiro", "715210", "3000.00").into_iter().map(|(k, v)| (format!("altContratual/vinculo/{k}"), v)));
    r.enviar("S-2206", "alteração de salário", &c);
    let i = "infoAfastamento/iniAfastamento";
    let c = do_vinculo(&t1, &[(&format!("{i}/dtIniAfast"), &hoje), (&format!("{i}/codMotAfast"), "03")]);
    let recibo = r.enviar("S-2230", "afastamento por doença", &c);
    r.com_recibo("S-3000", "exclusão do afastamento", recibo, |n| {
        campos(&[("infoExclusao/tpEvento", "S-2230"), ("infoExclusao/nrRecEvt", n), ("infoExclusao/ideTrabalhador/cpfTrab", &t1.cpf)])
    });

    // Trabalhador 2, motorista: exame toxicológico, desligamento e reintegração.
    r.enviar("S-2200", "admissão de motorista", &admissao(&t2, doc, "Motorista de caminhao", "782510", &ontem));
    let c = do_vinculo(
        &t2,
        &[
            ("toxicologico/dtExame", &ontem),
            ("toxicologico/cnpjLab", OUTRO_CNPJ),
            ("toxicologico/codSeqExame", "AB123456789"),
            ("toxicologico/nmMed", "Medico de Teste"),
            ("toxicologico/nrCRM", "12345"),
            ("toxicologico/ufCRM", "PR"),
        ],
    );
    r.enviar("S-2221", "exame toxicológico", &c);
    let verbas = "infoDeslig/verbasResc/dmDev[1]";
    let lot = format!("{verbas}/infoPerApur/ideEstabLot[1]");
    let mut c = do_vinculo(
        &t2,
        &[
            ("infoDeslig/mtvDeslig", "02"),
            ("infoDeslig/dtDeslig", &hoje),
            ("infoDeslig/indPagtoAPI", "N"),
            ("infoDeslig/pensAlim", "0"),
            (&format!("{verbas}/ideDmDev"), "RESC"),
        ],
    );
    // No primeiro dia do mês a rescisão cai no mês seguinte ao da rubrica, que continua valendo.
    let itens = |c: &mut Campos, base: &str, item: &str| {
        com_prefixo(c, base, &[("tpInsc", "1"), ("nrInsc", doc), ("codLotacao", &lotacao)]);
        let verba = [("codRubr", rubrica.as_str()), ("ideTabRubr", "TESTE"), ("vrRubr", "186.67"), ("indApurIR", "0")];
        com_prefixo(c, &format!("{base}/{item}"), &verba);
    };
    itens(&mut c, &lot, "detVerbas[1]");
    c.insert(format!("{lot}/infoAgNocivo/grauExp"), "1".into());
    r.enviar("S-2299", "desligamento sem justa causa", &c);
    let c = do_vinculo(
        &t2,
        &[
            ("infoReintegr/tpReint", "1"),
            ("infoReintegr/nrProcJud", &nr_proc),
            ("infoReintegr/dtEfetRetorno", &amanha),
            ("infoReintegr/dtEfeito", &amanha),
        ],
    );
    r.enviar("S-2298", "reintegração judicial", &c);

    // Trabalhador 3: registro preliminar, depois excluído.
    let p = "infoRegPrelim";
    let mut c = campos(&[("ideEvento/indRetif", "1")]);
    let pre = [
        ("cpfTrab", t3.cpf.as_str()),
        ("dtNascto", "1990-05-10"),
        ("dtAdm", &hoje),
        ("matricula", &t3.matricula),
        ("codCateg", "101"),
        ("natAtividade", "1"),
        ("infoRegCTPS/CBOCargo", "715210"),
        ("infoRegCTPS/vrSalFx", "2800.00"),
        ("infoRegCTPS/undSalFixo", "5"),
        ("infoRegCTPS/tpContr", "1"),
    ];
    com_prefixo(&mut c, p, &pre);
    let recibo = r.enviar("S-2190", "registro preliminar", &c);
    r.com_recibo("S-3000", "exclusão do registro preliminar", recibo, |n| {
        campos(&[("infoExclusao/tpEvento", "S-2190"), ("infoExclusao/nrRecEvt", n), ("infoExclusao/ideTrabalhador/cpfTrab", &t3.cpf)])
    });

    // Diretor sem vínculo de emprego.
    let cargo = |base: &str, valor: &str| {
        let mut c = Campos::new();
        let b = format!("{base}/infoComplementares");
        let v = [
            ("cargoFuncao/nmCargo", "Diretor"),
            ("cargoFuncao/CBOCargo", "121010"),
            ("remuneracao/vrSalFx", valor),
            ("remuneracao/undSalFixo", "5"),
        ];
        com_prefixo(&mut c, &b, &v);
        com_prefixo(&mut c, &b, &[("localTrabGeral/tpInsc", "1"), ("localTrabGeral/nrInsc", doc)]);
        c
    };
    let mut c = cadastro(&tsv);
    com_prefixo(&mut c, "infoTSVInicio", &[("cadIni", "N"), ("matricula", &tsv.matricula), ("codCateg", "722"), ("dtInicio", &ontem)]);
    c.extend(cargo("infoTSVInicio", "5000.00"));
    r.enviar("S-2300", "início de diretor sem vínculo", &c);
    let ide = |resto: &[Par]| {
        let t =
            [("ideEvento/indRetif", "1"), ("ideTrabSemVinculo/cpfTrab", tsv.cpf.as_str()), ("ideTrabSemVinculo/matricula", &tsv.matricula)];
        let mut c = campos(&t);
        c.extend(campos(resto));
        c
    };
    let mut c = ide(&[("infoTSVAlteracao/dtAlteracao", &hoje)]);
    c.extend(cargo("infoTSVAlteracao", "5500.00"));
    r.enviar("S-2306", "alteração do diretor", &c);
    r.enviar("S-2399", "término do diretor", &ide(&[("infoTSVTermino/dtTerm", &hoje)]));

    // Processo trabalhista.
    let mut c = campos(&[
        ("ideEvento/indRetif", "1"),
        ("infoProcesso/origem", "1"),
        ("infoProcesso/nrProcTrab", &nr_proc),
        ("infoProcesso/dadosCompl/infoProcJud/dtSent", &ontem),
        ("infoProcesso/dadosCompl/infoProcJud/ufVara", "PR"),
        ("infoProcesso/dadosCompl/infoProcJud/codMunic", "4106902"),
        ("infoProcesso/dadosCompl/infoProcJud/idVara", "1"),
        ("ideTrab/cpfTrab", &t1.cpf),
    ]);
    let contr = [
        ("tpContr", "1"),
        ("indContr", "S"),
        ("indReint", "N"),
        ("indCateg", "N"),
        ("indNatAtiv", "N"),
        ("indMotDeslig", "N"),
        ("matricula", &t1.matricula),
        ("ideEstab/tpInsc", "1"),
        ("ideEstab/nrInsc", doc),
        ("ideEstab/infoVlr/compIni", &mes),
        ("ideEstab/infoVlr/compFim", &mes),
        ("ideEstab/infoVlr/indReperc", "1"),
        ("ideEstab/infoVlr/idePeriodo[1]/perRef", &mes),
        ("ideEstab/infoVlr/idePeriodo[1]/baseCalculo/vrBcCpMensal", "100.00"),
        ("ideEstab/infoVlr/idePeriodo[1]/baseCalculo/infoAgNocivo/grauExp", "1"),
        ("ideEstab/infoVlr/idePeriodo[1]/infoFGTS/vrBcFGTSProcTrab", "100.00"),
    ];
    com_prefixo(&mut c, "ideTrab/infoContr[1]", &contr);
    r.enviar("S-2500", "processo trabalhista", &c);
    let ide_proc = campos(&[("ideProc/nrProcTrab", &nr_proc), ("ideProc/perApurPgto", &mes)]);
    let mut c = ide_proc.clone();
    // Sem o número de sequência o governo não aceita a consolidação (S-2555).
    c.extend(campos(&[("ideEvento/indRetif", "1"), ("ideProc/ideSeqProc", "1")]));
    let trib = [
        ("@cpfTrab", t1.cpf.as_str()),
        ("calcTrib[1]/@perRef", &mes),
        ("calcTrib[1]/@vrBcCpMensal", "100.00"),
        ("calcTrib[1]/@vrBcCp13", "0.00"),
        ("calcTrib[1]/infoCRContrib[1]/@tpCR", "113851"),
        ("calcTrib[1]/infoCRContrib[1]/@vrCR", "20.00"),
    ];
    com_prefixo(&mut c, "ideTrab[1]", &trib);
    let pago = r.enviar("S-2501", "tributos do processo", &c);
    let consolidado = r.enviar("S-2555", "consolidação dos tributos do processo", &ide_proc);
    let (tipo, recibo) = if consolidado.is_some() { ("S-2555", consolidado) } else { ("S-2501", pago) };
    r.com_recibo("S-3500", "exclusão de evento do processo", recibo, |n| {
        let mut c = campos(&[
            ("infoExclusao/tpEvento", tipo),
            ("infoExclusao/nrRecEvt", n),
            ("infoExclusao/ideProcTrab/nrProcTrab", &nr_proc),
            ("infoExclusao/ideProcTrab/perApurPgto", &mes),
        ]);
        if tipo == "S-2501" {
            c.insert("infoExclusao/ideProcTrab/ideSeqProc".into(), "1".into());
        }
        c
    });

    // Folha do mês: remuneração, pagamento, fechamento e reabertura.
    let periodo = [("ideEvento/indRetif", "1"), ("ideEvento/indApuracao", "1"), ("ideEvento/perApur", mes.as_str())];
    let mut folha = campos(&periodo);
    folha.extend(campos(&[("ideTrabalhador/cpfTrab", &t1.cpf), ("dmDev[1]/ideDmDev", "FOLHA"), ("dmDev[1]/codCateg", "101")]));
    let lot = "dmDev[1]/infoPerApur/ideEstabLot[1]";
    itens(&mut folha, lot, "remunPerApur[1]/itensRemun[1]");
    com_prefixo(&mut folha, &format!("{lot}/remunPerApur[1]"), &[("matricula", &t1.matricula), ("infoAgNocivo/grauExp", "1")]);
    let mut remunerado = r.enviar("S-1200", "remuneração", &folha).is_some();
    if !remunerado && simples {
        folha.insert(format!("{lot}/remunPerApur[1]/indSimples"), "1".into());
        remunerado = r.enviar("S-1200", "remuneração, Simples com atividade concomitante", &folha).is_some();
    }
    let mut c = campos(&[("ideEvento/indRetif", "1"), ("ideEvento/perApur", &mes), ("ideBenef/cpfBenef", &t1.cpf)]);
    let pg = [("dtPgto", ontem.as_str()), ("tpPgto", "1"), ("perRef", &mes), ("ideDmDev", "FOLHA"), ("vrLiq", "186.67")];
    com_prefixo(&mut c, "ideBenef/infoPgto[1]", &pg);
    let pago = r.enviar("S-1210", "pagamento", &c).is_some();
    let mut c = campos(&[("ideEvento/indRetif", "1"), ("ideEvento/perApur", &mes)]);
    com_prefixo(
        &mut c,
        "remunAvNP[1]",
        &[("tpInsc", "1"), ("nrInsc", doc), ("codLotacao", &lotacao), ("vrBcCp00", "100.00"), ("vrBcFgts", "100.00"), ("vrDescCP", "7.50")],
    );
    com_prefixo(&mut c, "remunAvNP[1]", &[("vrBcCp15", "0.00"), ("vrBcCp20", "0.00"), ("vrBcCp25", "0.00"), ("vrBcCp13", "0.00")]);
    let avulsos = r.enviar("S-1270", "avulsos não portuários", &c);
    let mut c = campos(&periodo);
    com_prefixo(&mut c, "infoSubstPatr", &[("indSubstPatr", "1"), ("percRedContrib", "0.00")]);
    let complementar = r.enviar("S-1280", "informações complementares", &c);
    let sn = |b: bool| if b { "S" } else { "N" };
    let mut c = campos(&periodo[1..]);
    let fech = [
        ("evtRemun", sn(remunerado)),
        ("evtPgtos", sn(pago)),
        ("evtComProd", "N"),
        // O mês só aceita um S-1270: se este foi recusado, o de uma rodada anterior continua lá.
        ("evtContratAvNP", "S"),
        ("evtInfoComplPer", sn(complementar.is_some())),
    ];
    com_prefixo(&mut c, "infoFech", &fech);
    r.enviar("S-1299", "fechamento da folha", &c);
    r.enviar("S-1298", "reabertura da folha", &campos(&periodo[1..]));
    // Só cabe um por mês; a exclusão deixa o roteiro repetível.
    let x = "infoExclusao";
    r.com_recibo("S-3000", "exclusão do S-1270", avulsos, |n| {
        campos(&[(&format!("{x}/tpEvento"), "S-1270"), (&format!("{x}/nrRecEvt"), n), (&format!("{x}/ideFolhaPagto/perApur"), &mes)])
    });
    r.com_recibo("S-3000", "exclusão do S-1280", complementar, |n| {
        let mut c = campos(&[(&format!("{x}/tpEvento"), "S-1280"), (&format!("{x}/nrRecEvt"), n)]);
        com_prefixo(&mut c, &format!("{x}/ideFolhaPagto"), &[("indApuracao", "1"), ("perApur", &mes)]);
        c
    });

    // Próprios de outro tipo de declarante: o mínimo do leiaute, para o governo processar e responder.
    let alheios = [
        ("S-2231", "cessão de trabalhador"),
        ("S-1202", "remuneração de servidor, só órgão público"),
        ("S-1207", "benefício, só órgão público"),
        ("S-2400", "beneficiário, só órgão público"),
        ("S-2405", "alteração de beneficiário, só órgão público"),
        ("S-2410", "início de benefício, só órgão público"),
        ("S-2416", "alteração de benefício, só órgão público"),
        ("S-2418", "reativação de benefício, só órgão público"),
        ("S-2420", "término de benefício, só órgão público"),
        ("S-1260", "produção rural, só pessoa física"),
    ];
    for (codigo, oque) in alheios {
        let mut c = apoio::exemplo(catalogo::por_codigo(codigo).unwrap().tag, dia);
        for (k, v) in c.iter_mut() {
            match k.rsplit('/').next().unwrap() {
                "cpfTrab" | "cpfBenef" => *v = t1.cpf.clone(),
                "matricula" => *v = t1.matricula.clone(),
                "cnpjCess" => *v = OUTRO_CNPJ.into(),
                "perApur" => *v = mes.clone(),
                "codRubr" => *v = rubrica.clone(),
                "ideTabRubr" => *v = "TESTE".into(),
                "nrInsc" if !k.starts_with("ideEmpregador") => *v = doc.into(),
                _ => {}
            }
        }
        let verba = [("codRubr", rubrica.as_str()), ("ideTabRubr", "TESTE"), ("vrRubr", "100.00"), ("indApurIR", "0")];
        let est = "dmDev[1]/infoPerApur/ideEstab[1]";
        match codigo {
            "S-1202" => {
                com_prefixo(&mut c, est, &[("tpInsc", "1"), ("nrInsc", doc), ("remunPerApur[1]/matricula", &t1.matricula)]);
                com_prefixo(&mut c, &format!("{est}/remunPerApur[1]/itensRemun[1]"), &verba);
            }
            "S-1207" => {
                com_prefixo(&mut c, est, &[("tpInsc", "1"), ("nrInsc", doc)]);
                com_prefixo(&mut c, &format!("{est}/itensRemun[1]"), &verba);
            }
            "S-2400" => com_prefixo(&mut c, "beneficiario", &[("sexo", "M"), ("incFisMen", "N")]),
            "S-2416" => com_prefixo(&mut c, "infoBenAlteracao/dadosBeneficio", &[("indSuspensao", "N")]),
            _ => {}
        }
        r.enviar(codigo, oque, &c);
    }
}

fn roteiro(env: &[(&str, &str)], pfx: &[u8], senha: &str, espera: Duration, relatorio: &str) -> Roteiro {
    let c = certificado::abrir(pfx, senha).expect("certificado ou senha");
    let app = App::novo(env);
    app.configurar(&c.documento, pfx, senha);
    let relatorio = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(relatorio);
    let mut r = Roteiro { app, senha: senha.into(), espera, relatorio, passos: vec![] };
    percorrer(&mut r, &c.documento);
    r
}

#[test]
fn roteiro_passa_pelos_40_eventos_sem_internet() {
    let g = ambiente::governo();
    let env = [("ESOCIAL_WS_ENVIO", g.url.as_str()), ("ESOCIAL_WS_CONSULTA", &g.url)];
    let pfx = apoio::pfx("EMPRESA DE TESTE:11222333000181", 30);
    let r = roteiro(&env, &pfx, apoio::SENHA, Duration::ZERO, "roteiro-local.md");
    let feitos: BTreeSet<_> = r.passos.iter().map(|p| p.codigo).collect();
    let todos: BTreeSet<_> = catalogo::EVENTOS.iter().map(|e| e.codigo).collect();
    assert_eq!(feitos, todos);
    for p in &r.passos {
        let esperado = if p.codigo == "S-1260" { "recusado pelo programa" } else { "aceito" };
        assert_eq!(p.situacao, esperado, "{} {}: {}", p.codigo, p.oque, p.resposta);
    }
    assert!(!r.tabela().contains("11222333"), "o relatório é público");
}

#[test]
fn roteiro_continua_quando_o_governo_recusa() {
    let ultimo = std::sync::Mutex::new(String::new());
    let g = ambiente::Falso::novo(move |_, corpo| {
        let mut id = ultimo.lock().unwrap();
        let status = "<status><cdResposta>201</cdResposta><descResposta>Lote</descResposta></status>";
        if !corpo.contains("consultaLoteEventos") {
            *id = entre(corpo, "<evento Id=\"", "\"").into();
            let p = "<dadosRecepcaoLote><protocoloEnvio>1.2.202612.0000000000000000001</protocoloEnvio></dadosRecepcaoLote>";
            return (200, format!("<e><retornoEnvioLoteEventos>{status}{p}</retornoEnvioLoteEventos></e>"));
        }
        let o = "<ocorrencias><ocorrencia><codigo>1</codigo><descricao>CPF 11144477735 &apos;inválido&apos;</descricao></ocorrencia></ocorrencias>";
        let p = format!("<processamento><cdResposta>401</cdResposta><descResposta>Erro</descResposta>{o}</processamento>");
        (200, format!("<e><r>{status}<retornoEventos><evento Id=\"{}\">{p}</evento></retornoEventos></r></e>", *id))
    });
    let env = [("ESOCIAL_WS_ENVIO", g.url.as_str()), ("ESOCIAL_WS_CONSULTA", &g.url)];
    let pfx = apoio::pfx("EMPRESA DE TESTE:11222333000181", 30);
    let r = roteiro(&env, &pfx, apoio::SENHA, Duration::ZERO, "roteiro-recusado.md");
    for p in &r.passos {
        match p.situacao {
            "não enviado" => assert!(matches!(p.codigo, "S-2220" | "S-3000" | "S-3500"), "{}", p.codigo),
            "recusado pelo programa" => assert_eq!(p.codigo, "S-1260"),
            s => assert_eq!((s, p.resposta.as_str()), ("recusado pelo governo", "Erro (código 401): 1 CPF # 'inválido'"), "{}", p.codigo),
        }
    }
    assert!(r.passos.iter().any(|p| p.oque.contains("Simples com atividade")));
}

#[test]
fn relatorio_esconde_numeros() {
    let t = "CNPJ 11.222.333/0001-81, CPF 11144477735, recibo 1.1.0000000000000000001, em 2026-12-20 (código 401) [a/b]";
    assert_eq!(sem_numeros(t), "CNPJ #, CPF #, recibo #, em 2026-12-20 (código 401) [a/b]");
}

#[test]
#[ignore = "precisa de e-CNPJ real: ESOCIAL_PFX e ESOCIAL_PFX_SENHA"]
fn todos_os_eventos_no_governo() {
    let (Some(arq), Some(senha)) = (var("ESOCIAL_PFX"), var("ESOCIAL_PFX_SENHA")) else {
        println!("pulado: defina ESOCIAL_PFX e ESOCIAL_PFX_SENHA");
        return;
    };
    let r = roteiro(&[], &std::fs::read(arq).unwrap(), &senha, Duration::from_secs(10), "producao-restrita.md");
    let aceitos: BTreeSet<_> = r.passos.iter().filter(|p| p.situacao == "aceito").map(|p| p.codigo).collect();
    println!("\n{} de 40 tipos de evento aceitos. Relatório: {}", aceitos.len(), r.relatorio.display());
    let perdidos: Vec<_> = r.passos.iter().filter(|p| matches!(p.situacao, "não entregue" | "sem resposta")).map(|p| p.codigo).collect();
    assert!(perdidos.is_empty(), "sem resposta do governo: {perdidos:?}");
}
