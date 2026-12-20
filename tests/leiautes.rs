//! Todos os leiautes: a tela, o XML e a volta, contra o XSD oficial.
use chrono::NaiveDate;
use validador_esocial::{assinatura, catalogo, certificado, documento, leiaute, xml};

fn dia(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

#[test]
fn catalogo_bate_com_os_xsd() {
    let mut n = 0;
    for f in xml::XSD.files() {
        let nome = f.path().file_stem().unwrap().to_str().unwrap();
        let t = f.contents_utf8().unwrap();
        if !nome.starts_with("evt") || nome.contains("-20") {
            continue;
        }
        let i = t.find("<xs:documentation>S-").unwrap() + 18;
        let titulo = &t[i..i + t[i..].find('<').unwrap()];
        if titulo.starts_with("S-5") || titulo.starts_with("S-8") {
            assert!(catalogo::por_tag(nome).is_none(), "{nome} não é enviado pelo empregador");
            continue;
        }
        let e = catalogo::por_tag(nome).unwrap_or_else(|| panic!("falta {nome}"));
        assert_eq!(titulo.trim(), format!("{} - {}", e.codigo, e.nome));
        n += 1;
    }
    assert_eq!(n, catalogo::EVENTOS.len());
}

#[test]
fn todo_esquema_compila_e_abre_tela() {
    for d in ["2026-12-20", "2027-01-18"] {
        for e in &catalogo::EVENTOS {
            let l = leiaute::obter(e.tag, dia(d)).unwrap_or_else(|| panic!("{}", e.tag));
            assert!(!l.tela(&Default::default()).is_empty(), "{}", e.tag);
            let erro = xml::validar_xsd(&l.montar("ID1112223330000002026122010000000001", &Default::default()), e.tag, dia(d));
            let erro = erro.expect_err("evento vazio não pode passar").join("\n");
            assert!(!erro.contains("compilar") && !erro.contains("Element '"), "{}: {erro}", e.tag);
        }
    }
}

#[test]
fn anotacao_judicial_muda_em_janeiro() {
    assert_eq!(xml::nome_xsd("evtAnotJud", dia("2027-01-17")).unwrap(), "evtAnotJud.xsd");
    assert_eq!(xml::nome_xsd("evtAnotJud", dia("2027-01-18")).unwrap(), "evtAnotJud-2027-01-18.xsd");
    assert_eq!(xml::nome_xsd("evtCAT", dia("2027-01-18")).unwrap(), "evtCAT.xsd");
}

mod apoio;

#[test]
fn todo_evento_tem_exemplo_valido_que_vai_e_volta() {
    let d = dia("2026-12-20");
    let mut erros = vec![];
    for e in &catalogo::EVENTOS {
        let l = leiaute::obter(e.tag, d).unwrap();
        let c = apoio::exemplo(e.tag, d);
        let x = l.montar("ID1112223330000002026122010000000001", &c);
        if let Err(m) = xml::validar_xsd(&x, e.tag, d) {
            erros.push(format!("{}: {}", e.codigo, m.join(" | ")));
        }
        for m in validador_esocial::regras::conferir(l, &c, d) {
            erros.push(format!("{}: regra: {m}", e.codigo));
        }
        let volta = l.ler(&x).unwrap();
        assert_eq!(l.montar("ID1112223330000002026122010000000001", &volta), x, "{}", e.codigo);
    }
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}

#[test]
fn cat_completa_passa_nas_regras() {
    use validador_esocial::regras;
    let d = dia("2026-12-20");
    let l = leiaute::obter("evtCAT", d).unwrap();
    let mut c = apoio::cat_completa(d);
    leiaute::normalizar(l, &mut c);
    assert_eq!(c["cat/hrAcid"], "1030");
    c.insert("ideEvento/tpAmb".into(), "2".into());
    c.insert("ideEvento/procEmi".into(), "1".into());
    c.insert("ideEvento/verProc".into(), "t".into());
    c.insert("ideEmpregador/tpInsc".into(), "1".into());
    c.insert("ideEmpregador/nrInsc".into(), "11222333".into());
    assert_eq!(regras::conferir(l, &c, d), Vec::<String>::new());
    xml::validar_xsd(&l.montar("ID1112223330000002026122010000000001", &c), "evtCAT", d).unwrap();
    c.insert("cat/indCatObito".into(), "S".into());
    c.remove("cat/hrAcid");
    let e = regras::conferir(l, &c, d).join("\n");
    assert!(e.contains("dtObito") && e.contains("hrAcid"), "{e}");
}

#[test]
fn campos_usados_no_aceite_existem() {
    let d = dia("2026-12-20");
    for (tag, campos) in [
        ("evtInfoEmpregador", vec!["idePeriodo/iniValid", "infoCadastro/classTrib", "infoCadastro/indDesFolha", "infoCadastro/indOptRegEletron"]),
        ("evtAdmissao", vec!["qtdHrsSem", "tpJornada", "tmpParc", "horNoturno", "dscJorn"]),
        ("evtMonit", vec!["exame[1]/ordExame", "respMonit/nmResp", "respMonit/nrCRM", "respMonit/ufCRM"]),
    ] {
        let base = match tag {
            "evtInfoEmpregador" => "infoEmpregador/inclusao/",
            "evtAdmissao" => "vinculo/infoContrato/horContratual/",
            _ => "exMedOcup/",
        };
        let l = leiaute::obter(tag, d).unwrap();
        for c in campos {
            let c = if c.starts_with("exame") { format!("{base}aso/{c}") } else { format!("{base}{c}") };
            assert!(l.parte(&c, 1).is_some(), "{tag}: {c}");
        }
    }
}

#[test]
fn tabelas_completas() {
    use validador_esocial::tabelas;
    // Primeira linha de cada grupo fica depois da célula que junta as linhas.
    for (t, c) in [("01", "101"), ("01", "701"), ("01", "901"), ("24", "09.01.001"), ("27", "0295"), ("CBO", "715210")] {
        assert!(tabelas::descricao(t, c).is_some(), "{t}/{c}");
    }
    assert_eq!(tabelas::itens("01").unwrap().itens.len(), 47);
    assert!(tabelas::buscar("27", "audiometria tonal", 9).iter().any(|i| i.0 == "0281"));
}

/// Segunda opinião: outra ferramenta confere assinatura, resumo e canonização.
#[test]
#[ignore = "precisa do xmlsec1 instalado"]
fn assinatura_confere_no_xmlsec1() {
    let hoje = chrono::Local::now().date_naive();
    let cert = certificado::abrir(&apoio::pfx(&format!("E:{}", apoio::CNPJ), 30), apoio::SENHA).unwrap();
    let dir = std::env::temp_dir().join(format!("xmlsec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for ev in catalogo::EVENTOS {
        let l = leiaute::obter(ev.tag, hoje).unwrap();
        let x = l.montar(&documento::novo_id(apoio::CNPJ).unwrap(), &apoio::exemplo(ev.tag, hoje));
        let arq = dir.join(format!("{}.xml", ev.codigo));
        std::fs::write(&arq, assinatura::assinar(&x, &cert).unwrap()).unwrap();
        // Sem --id-attr: a referência do eSocial é ao documento inteiro (URI vazia).
        let s = std::process::Command::new("xmlsec1")
            .args(["--verify", "--insecure", "--enabled-key-data", "x509"])
            .arg(&arq)
            .output()
            .unwrap();
        assert!(s.status.success(), "{}: {}", ev.codigo, String::from_utf8_lossy(&s.stderr));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
