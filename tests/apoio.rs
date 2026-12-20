//! Ajuda dos testes: certificado A1 fictício, gerado na hora.
#![allow(dead_code)]
use openssl::asn1::Asn1Time;
use openssl::bn::BigNum;
use openssl::hash::MessageDigest;
use openssl::nid::Nid;
use openssl::pkcs12::Pkcs12;
use openssl::pkey::PKey;
use openssl::rsa::Rsa;
use openssl::x509::{X509, X509NameBuilder};

pub const SENHA: &str = "senha de teste";
pub const CNPJ: &str = "11222333000181";

/// `.pfx` autoassinado. `dias` negativo = vencido há tantos dias.
pub fn pfx(nome: &str, dias: i64) -> Vec<u8> {
    let chave = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
    let mut n = X509NameBuilder::new().unwrap();
    n.append_entry_by_nid(Nid::COMMONNAME, nome).unwrap();
    let n = n.build();
    let mut b = X509::builder().unwrap();
    b.set_version(2).unwrap();
    b.set_serial_number(&BigNum::from_u32(7).unwrap().to_asn1_integer().unwrap()).unwrap();
    b.set_subject_name(&n).unwrap();
    b.set_issuer_name(&n).unwrap();
    b.set_pubkey(&chave).unwrap();
    let agora = chrono::Utc::now().timestamp();
    b.set_not_before(&Asn1Time::from_unix(agora - 86400 * 400).unwrap()).unwrap();
    b.set_not_after(&Asn1Time::from_unix(agora + 86400 * dias).unwrap()).unwrap();
    b.sign(&chave, MessageDigest::sha256()).unwrap();
    let cert = b.build();
    Pkcs12::builder().name("teste").pkey(&chave).cert(&cert).build2(SENHA).unwrap().to_der().unwrap()
}

/// Valor da variável ou `None`, sem diferença entre ausente e vazia.
pub fn var(n: &str) -> Option<String> {
    std::env::var(n).ok().filter(|v| !v.is_empty())
}

/// Evento mínimo que passa no XSD, montado a partir do próprio leiaute: só os campos obrigatórios.
pub fn exemplo(tag: &str, dia: chrono::NaiveDate) -> validador_esocial::leiaute::Campos {
    use validador_esocial::leiaute::{self, Campos, No, Tipo};
    fn valor(n: &No, dia: chrono::NaiveDate) -> String {
        let Tipo::Campo(c) = &n.tipo else { unreachable!() };
        if let Some((v, _)) = c.opcoes.first() {
            return v.clone();
        }
        let s = match n.nome.as_str() {
            x if x.starts_with("cpf") => "11144477735",
            x if x.starts_with("cnpj") => CNPJ,
            "nrInsc" => CNPJ,
            "cep" => "80010000",
            "codMunic" => "4106902",
            "uf" | "ufCRM" | "ufOC" => "PR",
            "iniValid" | "perApur" | "perRef" => "2026-01",
            "nrRecEvt" | "nrRecibo" => "1.1.0000000000000000001",
            "tpEvento" => "S-2220",
            "natRubr" => "1000",
            "fpas" => "515",
            "codTercs" => "0115",
            "grauInstr" => "07",
            "paisNascto" | "paisNac" | "paisResid" => "105",
            "CBOCargo" | "codCBO" => "715210",
            "codCateg" => "101",
            "codMotAfast" => "01",
            "mtvDeslig" | "mtvDesligTSV" => "02",
            "codSusp" => "1",
            "tpBeneficio" => "0101",
            "nrProcTrab" => "00000010020265090001",
            "codAgNoc" => "09.01.001",
            "procRealizado" => "0295",
            "codCID" => "S610",
            "codParteAting" => "753030000",
            "codAgntCausador" => "302010200",
            "codSitGeradora" => "200004300",
            "dscLesao" => "702035000",
            "tpAcid" => "1",
            "cnaePrep" => "7112000",
            "tpLotacao" => "01",
            "nrProc" => "00000010020265090001",
            "codSeqExame" => "AB123456789",
            "mtvTermino" => "02",
            "compIni" | "compFim" => "2026-01",
            "nrInscEstabRural" => CNPJ,
            x if x.starts_with("hr") => "0800",
            x if x.starts_with("per") => "2026-01",
            _ => "",
        };
        if !s.is_empty() {
            return s.into();
        }
        match c.base.as_str() {
            "xs:date" => dia.to_string(),
            "xs:gYear" => "2026".into(),
            "xs:gYearMonth" => "2026-01".into(),
            "xs:decimal" | "xs:integer" | "xs:byte" | "xs:short" | "xs:int" | "xs:positiveInteger" => "1".into(),
            _ => "12345".into(),
        }
    }
    fn ir(nos: &[No], base: &str, dia: chrono::NaiveDate, c: &mut Campos) {
        let mut feitas = vec![];
        for n in nos {
            // De cada grupo de alternativas entra a primeira.
            let alternativa = n.escolha.is_some_and(|e| !feitas.contains(&e));
            feitas.extend(n.escolha.filter(|_| alternativa));
            if n.min == 0 && !alternativa {
                continue;
            }
            let nome = if n.atributo { format!("@{}", n.nome) } else { n.nome.clone() };
            let mut cam = if base.is_empty() { nome } else { format!("{base}/{nome}") };
            if n.max > 1 {
                cam += "[1]";
            }
            match &n.tipo {
                Tipo::Campo(_) => {
                    c.insert(cam, valor(n, dia));
                }
                Tipo::Grupo(g) => {
                    c.insert(cam.clone(), String::new());
                    ir(g, &cam, dia, c);
                }
            }
        }
    }
    let l = leiaute::obter(tag, dia).unwrap();
    let mut c = Campos::new();
    ir(&l.nos, "", dia, &mut c);
    for (k, v) in [("ideEvento/tpAmb", "2"), ("ideEvento/procEmi", "1"), ("ideEvento/verProc", "teste")] {
        c.insert(k.into(), v.into());
    }
    let (tp, nr) = if tag == "evtComProd" { ("2", "11144477735") } else { ("1", &CNPJ[..8]) };
    c.insert("ideEmpregador/tpInsc".into(), tp.into());
    c.insert("ideEmpregador/nrInsc".into(), nr.into());
    if tag == "evtCAT" {
        c.extend(cat_completa(dia));
        leiaute::normalizar(l, &mut c);
    }
    c
}

/// CAT típica completa: passa no XSD e nas regras.
pub fn cat_completa(dia: chrono::NaiveDate) -> validador_esocial::leiaute::Campos {
    let d = dia.to_string();
    [
        ("ideEvento/indRetif", "1"),
        ("ideVinculo/cpfTrab", "11144477735"),
        ("ideVinculo/matricula", "M1"),
        ("cat/dtAcid", &d),
        ("cat/tpAcid", "1"),
        ("cat/hrAcid", "10:30"),
        ("cat/hrsTrabAntesAcid", "02:30"),
        ("cat/tpCat", "1"),
        ("cat/indCatObito", "N"),
        ("cat/indComunPolicia", "N"),
        ("cat/codSitGeradora", "200004300"),
        ("cat/iniciatCAT", "1"),
        ("cat/ultDiaTrab", &d),
        ("cat/houveAfast", "N"),
        ("cat/localAcidente/tpLocal", "1"),
        ("cat/localAcidente/dscLograd", "Rua da Obra"),
        ("cat/localAcidente/nrLograd", "10"),
        ("cat/localAcidente/cep", "80010-000"),
        ("cat/localAcidente/codMunic", "4106902"),
        ("cat/localAcidente/uf", "PR"),
        ("cat/localAcidente/ideLocalAcid/tpInsc", "1"),
        ("cat/localAcidente/ideLocalAcid/nrInsc", "11.222.333/0001-81"),
        ("cat/parteAtingida/codParteAting", "753030000"),
        ("cat/parteAtingida/lateralidade", "1"),
        ("cat/agenteCausador/codAgntCausador", "302010200"),
        ("cat/atestado/dtAtendimento", &d),
        ("cat/atestado/hrAtendimento", "11:00"),
        ("cat/atestado/indInternacao", "N"),
        ("cat/atestado/durTrat", "0"),
        ("cat/atestado/indAfast", "N"),
        ("cat/atestado/dscLesao", "702035000"),
        ("cat/atestado/codCID", "S610"),
        ("cat/atestado/emitente/nmEmit", "Medica de Teste"),
        ("cat/atestado/emitente/ideOC", "1"),
        ("cat/atestado/emitente/nrOC", "12345"),
        ("cat/atestado/emitente/ufOC", "PR"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}
