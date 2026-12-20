//! O que o programa precisa fazer, visto por quem usa. Roda o executável de verdade.
#[path = "../apoio.rs"]
mod apoio;
mod ambiente;
use ambiente::{App, Falso, entre, governo, so_erros};
use apoio::{CNPJ, SENHA, cat_completa, exemplo, pfx};
use chrono::{Local, NaiveDate};
use validador_esocial::{assinatura, catalogo, documento, xml};

const A1: &[(&str, &str)] = &[("senha_a1", SENHA)];

fn hoje() -> NaiveDate {
    Local::now().date_naive()
}

fn cert_empresa() -> Vec<u8> {
    pfx(&format!("EMPRESA DE TESTE:{CNPJ}"), 30)
}

/// Assina, transmite e consulta pela fila.
fn entregar(a: &App, id: &str) {
    for passo in ["assinar", "transmitir", "recibo"] {
        let r = a.post(&format!("/fila/{id}/{passo}"), A1);
        assert!(r.status == 200 && !r.corpo.contains("flash-err"), "{passo}: {}", so_erros(&r.corpo));
    }
}

#[test]
fn cat_do_canteiro_volta_com_recibo() {
    let l = validador_esocial::leiaute::obter("evtCAT", hoje()).unwrap();
    let evento = l.montar("ID1112223330000002026122010000000001", &exemplo("evtCAT", hoje()));
    let pend = serde_json::json!({"eventos":[{"id":"77","tipo":"S-2210","ambiente":"restrita","xml":evento}]}).to_string();
    let canteiro = Falso::novo(move |linha, _| (200, if linha.starts_with("GET") { pend.clone() } else { "{}".into() }));
    let g = governo();
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", &g.url)]);
    a.configurar(CNPJ, &cert_empresa(), SENHA);
    a.post("/canteiro/config", &[("url", canteiro.url.as_str()), ("token", "lxag_1.segredo")]);
    a.post::<&str, &str>("/canteiro/buscar", &[]);
    entregar(&a, "cp-77");
    let recibo = "1.1.0000000000000000001";
    assert!(a.tela("/canteiro").contains(recibo), "o recibo não apareceu na tela do Canteiro");
    a.post::<&str, &str>("/canteiro/cp-77/resultado", &[]);
    let p = canteiro.pedidos.lock().unwrap();
    let (linha, corpo) = p.last().unwrap();
    assert!(linha.starts_with("POST /esocial/api/77/resultado") && corpo.contains(recibo), "{linha} {corpo}");
    assert!(!a.tela("/canteiro").contains("cp-77"), "o XML com dado de saúde tinha de sair daqui");
}

#[test]
fn xml_importado_recebe_recibo() {
    let g = governo();
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", &g.url)]);
    a.configurar(CNPJ, &cert_empresa(), SENHA);
    let l = validador_esocial::leiaute::obter("evtMonit", hoje()).unwrap();
    let x = l.montar("ID1112223330000002026122010000000009", &exemplo("evtMonit", hoje()));
    let r = a.enviar_arquivo("/eventos/importar", "arquivo_xml", "aso.xml", x.as_bytes(), &[]);
    assert!(r.status == 200 && !r.corpo.contains("flash-err"), "{}", so_erros(&r.corpo));
    let id = a.ids().remove(0);
    entregar(&a, &id);
    assert!(a.linha(&id).contains("1.1.0000000000000000001"));
}

#[test]
fn governo_fora_do_ar_nao_rejeita_o_evento() {
    for (status, corpo) in [(503, "<html>indisponivel</html>"), (200, "<html><p>proxy</html>"), (500, "")] {
        let fora = Falso::novo(move |_, _| (status, corpo.into()));
        let a = App::novo(&[("ESOCIAL_WS_ENVIO", &fora.url)]);
        a.configurar(CNPJ, &cert_empresa(), SENHA);
        let id = a.gravar("S-2220", &exemplo("evtMonit", hoje()));
        a.post(&format!("/fila/{id}/assinar"), A1);
        let antes = a.xml(&id);
        let r = a.post(&format!("/fila/{id}/transmitir"), A1);
        assert!(r.corpo.contains("flash-err"), "a falha precisa ser avisada");
        let l = a.linha(&id);
        assert!(!l.contains("Rejeitado") && l.contains("/transmitir"), "HTTP {status}: tem de dar para reenviar: {l}");
        assert_eq!(a.xml(&id), antes, "o reenvio usa o mesmo Id e a mesma assinatura");
    }
}

#[test]
fn evento_aceito_nao_sai_de_novo_nem_some() {
    let g = governo();
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", &g.url)]);
    a.configurar(CNPJ, &cert_empresa(), SENHA);
    let id = a.gravar("S-2220", &exemplo("evtMonit", hoje()));
    entregar(&a, &id);
    let n = g.pedidos.lock().unwrap().len();
    for passo in ["validar", "assinar", "transmitir"] {
        a.post(&format!("/fila/{id}/{passo}"), A1);
    }
    a.post("/fila/lote/transmitir", A1);
    assert_eq!(g.pedidos.lock().unwrap().len(), n, "o evento aceito foi reenviado");
    assert!(a.linha(&id).contains("1.1.0000000000000000001"), "o recibo se perdeu");
}

#[test]
fn lote_real_com_procuracao() {
    let g = governo();
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", &g.url)]);
    let procurador = "12ABC34501DE35";
    a.configurar(CNPJ, &pfx(&format!("CONTABILIDADE DE TESTE:{procurador}"), 30), SENHA);
    let ids = [a.gravar("S-2220", &exemplo("evtMonit", hoje())), a.gravar("S-1010", &exemplo("evtTabRubrica", hoje()))];
    a.post("/fila/lote/assinar", A1);
    let r = a.post("/fila/lote/transmitir", A1);
    assert!(!r.corpo.contains("flash-err"), "{}", so_erros(&r.corpo));
    let p = g.pedidos.lock().unwrap().clone();
    assert_eq!(p.len(), 2, "tabela e não periódico vão em lotes separados");
    for (_, lote) in &p {
        let empregador = entre(lote, "<ideEmpregador>", "</ideEmpregador>");
        let transmissor = entre(lote, "<ideTransmissor>", "</ideTransmissor>");
        assert!(empregador.contains("<nrInsc>11222333</nrInsc>"), "{empregador}");
        assert!(transmissor.contains(procurador), "{transmissor}");
    }
    a.post("/fila/lote/recibo", A1);
    for id in &ids {
        let l = a.linha(id);
        assert!(l.contains("Aceito") && l.contains("1.1.00000000000000000"), "{l}");
    }
}

#[test]
fn cat_incompleta_e_recusada_sem_inventar_nada() {
    let a = App::novo(&[]);
    a.post("/configuracao", &[("razao_social", "E"), ("cnpj", CNPJ), ("ambiente", "2")]);
    let r = a.post("/eventos/S-2210", &[("ideVinculo/cpfTrab", "111.444.777-35"), ("cat/tpAcid", "1")]);
    assert!(r.corpo.contains("flash-err") && a.ids().is_empty(), "CAT incompleta entrou na fila");
    assert!(r.corpo.contains("dtAcid"), "precisa dizer o que falta: {}", so_erros(&r.corpo));
    assert!(r.corpo.contains("11144477735") || r.corpo.contains("111.444.777-35"), "o que foi digitado se perdeu");
    let mut c = cat_completa(hoje());
    c.insert("cat/indCatObito".into(), "S".into());
    let r = a.post("/eventos/S-2210", &c.iter().collect::<Vec<_>>());
    assert!(r.corpo.contains("dtObito") && a.ids().is_empty(), "óbito sem data passou");
    c.insert("cat/indCatObito".into(), "N".into());
    let id = a.gravar("S-2210", &c);
    let x = a.xml(&id);
    assert!(!x.contains("dtObito") && x.contains("<hrAcid>1030</hrAcid>") && x.contains("<cep>80010000</cep>"), "{x}");
    for e in ["S-2210", "S-2220", "S-2240"] {
        let t = a.tela(&format!("/eventos/{e}")).to_lowercase();
        for inventado in ["dr. ", "dra. ", "carlos", "s610", "value=\"12345\""] {
            assert!(!t.contains(inventado), "{e} abre com dado inventado: {inventado}");
        }
    }
}

#[test]
fn aso_guarda_coordenador_e_todos_os_exames() {
    let a = App::novo(&[]);
    a.post("/configuracao", &[("razao_social", "E"), ("cnpj", CNPJ), ("ambiente", "2")]);
    let mut c = exemplo("evtMonit", hoje());
    for (k, v) in [
        ("exMedOcup/aso/exame[2]/dtExm", hoje().to_string()),
        ("exMedOcup/aso/exame[2]/procRealizado", "0281".into()),
        ("exMedOcup/aso/exame[2]/ordExame", "1".into()),
        ("exMedOcup/respMonit/nmResp", "Coordenadora do PCMSO".into()),
        ("exMedOcup/respMonit/nrCRM", "777".into()),
        ("exMedOcup/respMonit/ufCRM", "PR".into()),
    ] {
        c.insert(k.into(), v);
    }
    let id = a.gravar("S-2220", &c);
    let x = a.xml(&id);
    assert_eq!(x.matches("<exame>").count(), 2, "{x}");
    assert!(x.contains("<nmResp>Coordenadora do PCMSO</nmResp>"), "{x}");
    let t = a.tela(&format!("/fila/{id}/editar"));
    assert!(t.contains("Coordenadora do PCMSO") && t.contains("exame[2]/procRealizado"), "a edição perdeu dados");
}

#[test]
fn todos_os_eventos_abrem_gravam_e_passam_no_xsd() {
    let a = App::novo(&[]);
    let mut faltou = vec![];
    for e in &catalogo::EVENTOS {
        // S-1260 é só de empregador pessoa física.
        let dono = if e.codigo == "S-1260" { "11144477735" } else { CNPJ };
        a.post("/configuracao", &[("razao_social", "E"), ("cnpj", dono), ("ambiente", "2")]);
        let t = a.tela(&format!("/eventos/{}", e.codigo));
        assert!(t.contains(e.codigo) && t.contains("<form"), "{}", e.codigo);
        // A tela e o arquivo são conferidos à parte; aqui interessa o XML que sai para o governo.
        let l = validador_esocial::leiaute::obter(e.tag, hoje()).unwrap();
        let x = l.montar("ID1112223330000002026122010000000001", &exemplo(e.tag, hoje()));
        let antes = a.ids();
        a.enviar_arquivo("/eventos/importar", "arquivo_xml", "e.xml", x.as_bytes(), &[]);
        let Some(id) = a.ids().into_iter().find(|i| !antes.contains(i)) else {
            faltou.push(e.codigo);
            continue;
        };
        xml::validar_xsd(&a.xml(&id), e.tag, hoje()).unwrap_or_else(|m| panic!("{}: {m:?}", e.codigo));
        a.pedir("DELETE", &format!("/fila/{id}"), "text/plain", b"");
    }
    assert!(faltou.is_empty(), "não entraram na fila: {faltou:?}");
}

#[test]
fn cnpj_alfanumerico() {
    let novo = "12ABC34501DE35";
    let g = governo();
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", &g.url)]);
    a.configurar("12.ABC.345/01DE-35", &pfx(&format!("EMPRESA NOVA:{novo}"), 30), SENHA);
    assert!(a.tela("/").contains("12.ABC.345/01DE-35"));
    let id = a.gravar("S-2220", &exemplo("evtMonit", hoje()));
    let x = a.xml(&id);
    assert!(x.contains("Id=\"ID112ABC345000000") && x.contains("<nrInsc>12ABC345</nrInsc>"), "{x}");
    entregar(&a, &id);
    assert!(a.linha(&id).contains("Aceito"));
}

#[test]
fn regras_das_notas_tecnicas_7_e_8() {
    let a = App::novo(&[]);
    a.post("/configuracao", &[("razao_social", "E"), ("cnpj", CNPJ), ("ambiente", "2")]);
    let i = "infoEmpregador/inclusao";
    let mut c = exemplo("evtInfoEmpregador", hoje());
    c.retain(|k, _| !k.starts_with("infoEmpregador"));
    for (k, v) in [
        ("idePeriodo/iniValid", "2026-03"),
        ("infoCadastro/classTrib", "99"),
        ("infoCadastro/indDesFolha", "0"),
        ("infoCadastro/indOptRegEletron", "1"),
    ] {
        c.insert(format!("{i}/{k}"), v.into());
    }
    let r = a.post("/eventos/S-1000", &c.iter().collect::<Vec<_>>());
    assert!(r.corpo.contains("indOptRegEletron") && a.ids().is_empty(), "campo vedado desde 02/2026 passou");
    c.remove(&format!("{i}/infoCadastro/indOptRegEletron"));
    a.gravar("S-1000", &c);

    let mut c = exemplo("evtAdmissao", "2026-12-17".parse().unwrap());
    c.insert("vinculo/infoRegimeTrab/infoCeletista/dtAdm".into(), "2026-12-17".into());
    for (k, v) in [("qtdHrsSem", "44,00"), ("tpJornada", "13"), ("tmpParc", "0"), ("horNoturno", "N"), ("dscJorn", "44 h")] {
        c.insert(format!("vinculo/infoContrato/horContratual/{k}"), v.into());
    }
    let id = a.gravar("S-2200", &c);
    assert!(a.xml(&id).contains("<tpJornada>13</tpJornada>"));
    c.insert("vinculo/infoContrato/horContratual/tpJornada".into(), "4".into());
    let r = a.post("/eventos/S-2200", &c.iter().collect::<Vec<_>>());
    assert!(r.corpo.contains("tpJornada"), "jornada extinta em 16/12/2026 passou");
}

#[test]
fn csv_ruim_nao_derruba_e_fila_grande_tem_paginas() {
    let a = App::novo(&[]);
    for csv in ["nome\nJoana\n", "", "nome;cpf;matricula\nJoana;123;M1\n"] {
        let r = a.enviar_arquivo("/colaboradores/importar-csv", "arquivo_csv", "c.csv", csv.as_bytes(), &[]);
        assert!(r.status == 200 && r.corpo.contains("flash-err"), "{csv:?}: {}", r.status);
    }
    let latin1 = b"CPF;Nome;Matr\xedcula;Cargo\n111.444.777-35;Jos\xe9 da Silva;M1;Pedreiro\n";
    let r = a.enviar_arquivo("/colaboradores/importar-csv", "arquivo_csv", "c.csv", latin1, &[]);
    assert!(r.corpo.contains("José da Silva") && r.corpo.contains("111.444.777-35"), "{}", so_erros(&r.corpo));

    let db = rusqlite::Connection::open(a.dir.join("esocial.db")).unwrap();
    db.execute_batch(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<5000)
         INSERT INTO evento (id,tipo,status,xml_gerado,criado_em,atualizado_em)
         SELECT printf('evt-%05d',i),'S-2220','pronto',hex(zeroblob(2000)),
                printf('2026-01-01T%02d:%02d:%02d-03:00',i/3600,i/60%60,i%60),'2026-01-01T00:00:00-03:00' FROM n;",
    )
    .unwrap();
    let p1 = a.tela("/fila");
    assert!(p1.len() < 200_000 && p1.contains("5000"), "a fila tem {} bytes", p1.len());
    assert!(p1.contains("evt-05000") && !p1.contains("evt-00001\""));
    let p2 = a.tela("/fila?pagina=2");
    assert!(!p2.contains("linha-evento-evt-05000\"") && p2.contains("linha-evento-"), "a página 2 repete a 1");
    let ultima = a.tela("/fila?pagina=999999");
    assert!(ultima.contains("linha-evento-evt-00001\""), "página além do fim mostra a última");
}

#[test]
fn banco_da_versao_anterior_abre_com_tudo() {
    let d = App::pasta_vazia();
    rusqlite::Connection::open(d.join("esocial.db")).unwrap().execute_batch(include_str!("banco_go.sql")).unwrap();
    std::fs::write(d.join("auth.json"), include_str!("auth_go.json")).unwrap();
    let a = App::em(d, None, &[]); // entra com a senha que já estava gravada
    assert!(a.tela("/").contains("CONSTRUTORA ANTIGA LTDA"));
    assert!(a.tela("/colaboradores").contains("Maria Fictícia"));
    assert!(a.tela("/relatorios").contains("2026-10"));
    assert!(a.linha("ID1112223330000002026110110000000001").contains("1.1.0000000000000000042"));
    // Assinatura de mentira da versão antiga não pode ir ao governo.
    let r = a.post("/fila/evt-legado-1/transmitir", A1);
    assert!(r.corpo.contains("flash-err"), "evento sem assinatura de verdade foi transmitido");
}

#[test]
fn assinatura_confere_e_certificado_vencido_nao_assina() {
    let a = App::novo(&[]);
    a.configurar(CNPJ, &cert_empresa(), SENHA);
    let id = a.gravar("S-2220", &exemplo("evtMonit", hoje()));
    let r = a.post(&format!("/fila/{id}/assinar"), &[("senha_a1", "errada")]);
    assert!(r.corpo.contains("flash-err") && !a.xml(&id).contains("<Signature"), "senha errada gerou assinatura");
    a.post(&format!("/fila/{id}/assinar"), A1);
    assinatura::verificar(&a.xml(&id)).unwrap();

    let a = App::novo(&[]);
    a.post("/configuracao", &[("razao_social", "E"), ("cnpj", CNPJ), ("ambiente", "2")]);
    let vencido = pfx(&format!("EMPRESA:{CNPJ}"), -1);
    let r = a.enviar_arquivo("/configuracao/certificado", "arquivo_pfx", "a.pfx", &vencido, A1);
    assert!(r.corpo.contains("venceu"), "{}", so_erros(&r.corpo));
    let id = a.gravar("S-2220", &exemplo("evtMonit", hoje()));
    a.post(&format!("/fila/{id}/assinar"), A1);
    assert!(!a.xml(&id).contains("<Signature"));
    assert!(documento::id_valido(&id));
}
