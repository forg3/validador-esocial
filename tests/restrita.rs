//! Produção Restrita, o ambiente de testes do governo. Fala com a internet, por isso só roda quando pedido:
//!
//!   cargo test --test restrita -- --ignored --nocapture
//!
//! Sem certificado real confere só o TLS e a recusa. Com ESOCIAL_PFX e ESOCIAL_PFX_SENHA envia eventos de
//! verdade (S-1005, S-2200, S-2220) de um trabalhador fictício. Nunca usa o ambiente de produção.
mod apoio;
use apoio::var;
use chrono::Local;
use std::time::Duration;
use validador_esocial::governo::{self, ParaEnviar};
use validador_esocial::{assinatura, catalogo, certificado, documento, leiaute, regras, xml};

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
    (0..100).map(|dv| format!("{n:09}{dv:02}")).find(|c| documento::cpf_valido(c)).expect("todo prefixo tem DV")
}

fn enviar(c: &certificado::Certificado, codigo: &str, campos: &[(&str, &str)]) -> Option<String> {
    let hoje = Local::now().date_naive();
    let ev = catalogo::por_codigo(codigo).unwrap();
    let l = leiaute::obter(ev.tag, hoje).unwrap();
    let (tp, nr) = documento::empregador(&c.documento).expect("certificado com CNPJ ou CPF");
    let mut m: leiaute::Campos = campos.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    for (k, v) in [("tpAmb", "2"), ("procEmi", "1"), ("verProc", "teste")] {
        m.insert(format!("ideEvento/{k}"), v.into());
    }
    m.insert("ideEmpregador/tpInsc".into(), tp.to_string());
    m.insert("ideEmpregador/nrInsc".into(), nr.clone());
    let id = documento::novo_id(&c.documento).unwrap();
    let x = l.montar(&id, &m);
    xml::validar_xsd(&x, ev.tag, hoje).unwrap_or_else(|e| panic!("{codigo}: {e:?}"));
    assert_eq!(regras::conferir(l, &m, hoje), Vec::<String>::new(), "{codigo}");
    let a = assinatura::assinar(&x, c).unwrap();
    let lote = governo::lote(ev.grupo_lote(), (&tp.to_string(), &nr), &c.documento, &[ParaEnviar { id: &id, xml: &a }]);
    let e = governo::enviar(2, &lote, c).unwrap_or_else(|e| panic!("{codigo}: {e}"));
    println!("{codigo}: envio {} | protocolo {}", e.lote.texto(), e.protocolo);
    if e.protocolo.is_empty() {
        return None;
    }
    for _ in 0..12 {
        std::thread::sleep(Duration::from_secs(15));
        let r = governo::consultar(2, &e.protocolo, c).unwrap_or_else(|e| panic!("{codigo}: {e}"));
        if r.lote.codigo == 101 {
            continue;
        }
        let ev = r.eventos.iter().find(|x| x.id == id)?;
        println!("{codigo}: {} | recibo {}", ev.retorno.texto(), ev.recibo);
        return Some(ev.recibo.clone()).filter(|r| !r.is_empty());
    }
    println!("{codigo}: ainda em processamento");
    None
}

#[test]
#[ignore = "precisa de e-CNPJ real: ESOCIAL_PFX e ESOCIAL_PFX_SENHA"]
fn admite_trabalhador_ficticio_e_envia_aso() {
    let (Some(arq), Some(senha)) = (var("ESOCIAL_PFX"), var("ESOCIAL_PFX_SENHA")) else {
        println!("pulado: defina ESOCIAL_PFX e ESOCIAL_PFX_SENHA");
        return;
    };
    let c = certificado::abrir(&std::fs::read(arq).unwrap(), &senha).unwrap();
    let ontem = (Local::now().date_naive() - chrono::Days::new(1)).to_string();
    let (cpf, matricula) = (cpf_ficticio(), format!("T{}", Local::now().timestamp()));
    println!("trabalhador fictício {cpf}, matrícula {matricula}");
    if let Some(cnae) = var("ESOCIAL_CNAE") {
        // Uma vez por empregador; repetir dá ocorrência de período conflitante.
        let b = "infoEstab/inclusao";
        let est = [
            (format!("{b}/ideEstab/tpInsc"), "1".to_string()),
            (format!("{b}/ideEstab/nrInsc"), c.documento.clone()),
            (format!("{b}/ideEstab/iniValid"), "2026-01".into()),
            (format!("{b}/dadosEstab/cnaePrep"), cnae),
        ];
        enviar(&c, "S-1005", &est.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
    }
    let (t, v) = ("trabalhador", "vinculo");
    let ct = format!("{v}/infoContrato");
    let campos = [
        ("ideEvento/indRetif".to_string(), "1"),
        (format!("{t}/cpfTrab"), &cpf),
        (format!("{t}/nmTrab"), "Trabalhador de Teste"),
        (format!("{t}/sexo"), "M"),
        (format!("{t}/racaCor"), "3"),
        (format!("{t}/grauInstr"), "07"),
        (format!("{t}/nascimento/dtNascto"), "1990-05-10"),
        (format!("{t}/nascimento/paisNascto"), "105"),
        (format!("{t}/nascimento/paisNac"), "105"),
        (format!("{t}/endereco/brasil/tpLograd"), "R"),
        (format!("{t}/endereco/brasil/dscLograd"), "Rua de Teste"),
        (format!("{t}/endereco/brasil/nrLograd"), "100"),
        (format!("{t}/endereco/brasil/bairro"), "Centro"),
        (format!("{t}/endereco/brasil/cep"), "80010000"),
        (format!("{t}/endereco/brasil/codMunic"), "4106902"),
        (format!("{t}/endereco/brasil/uf"), "PR"),
        (format!("{v}/matricula"), &matricula),
        (format!("{v}/tpRegTrab"), "1"),
        (format!("{v}/tpRegPrev"), "1"),
        (format!("{v}/cadIni"), "N"),
        (format!("{v}/infoRegimeTrab/infoCeletista/dtAdm"), &ontem),
        (format!("{v}/infoRegimeTrab/infoCeletista/tpAdmissao"), "1"),
        (format!("{v}/infoRegimeTrab/infoCeletista/indAdmissao"), "1"),
        (format!("{v}/infoRegimeTrab/infoCeletista/tpRegJor"), "1"),
        (format!("{v}/infoRegimeTrab/infoCeletista/natAtividade"), "1"),
        (format!("{v}/infoRegimeTrab/infoCeletista/cnpjSindCategProf"), "37115367003500"),
        (format!("{ct}/nmCargo"), "Pedreiro"),
        (format!("{ct}/CBOCargo"), "715210"),
        (format!("{ct}/codCateg"), "101"),
        (format!("{ct}/remuneracao/vrSalFx"), "2800.00"),
        (format!("{ct}/remuneracao/undSalFixo"), "5"),
        (format!("{ct}/duracao/tpContr"), "1"),
        (format!("{ct}/localTrabalho/localTrabGeral/tpInsc"), "1"),
        (format!("{ct}/localTrabalho/localTrabGeral/nrInsc"), &c.documento),
        (format!("{ct}/horContratual/qtdHrsSem"), "44"),
        (format!("{ct}/horContratual/tpJornada"), "13"),
        (format!("{ct}/horContratual/tmpParc"), "0"),
        (format!("{ct}/horContratual/horNoturno"), "N"),
        (format!("{ct}/horContratual/dscJorn"), "Segunda a sexta, das 8h às 17h48, com 1h de intervalo"),
    ];
    let campos: Vec<(&str, &str)> = campos.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    enviar(&c, "S-2200", &campos).expect("S-2200 sem recibo");
    let m = "exMedOcup";
    let aso = [
        ("ideEvento/indRetif".to_string(), "1"),
        ("ideVinculo/cpfTrab".into(), &cpf),
        ("ideVinculo/matricula".into(), &matricula),
        (format!("{m}/tpExameOcup"), "0"),
        (format!("{m}/aso/dtAso"), &ontem),
        (format!("{m}/aso/resAso"), "1"),
        (format!("{m}/aso/exame[1]/dtExm"), &ontem),
        (format!("{m}/aso/exame[1]/procRealizado"), "0295"),
        (format!("{m}/aso/medico/nmMed"), "Medico de Teste"),
        (format!("{m}/aso/medico/nrCRM"), "12345"),
        (format!("{m}/aso/medico/ufCRM"), "PR"),
    ];
    let aso: Vec<(&str, &str)> = aso.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    enviar(&c, "S-2220", &aso).expect("S-2220 sem recibo");
}
