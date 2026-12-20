//! Toda tela abre em toda situação, e as ações que o aceite não cobre. Erro de modelo só aparece ao desenhar.
#[path = "aceite/ambiente.rs"]
#[allow(dead_code)]
mod ambiente;
mod apoio;
use ambiente::{App, Falso, governo, so_erros};
use apoio::{CNPJ, SENHA, exemplo, pfx};
use validador_esocial::banco::{Banco, Colaborador, Config, Retorno};
use validador_esocial::canteiro::{Canteiro, PREFIXO};

const ESTADOS: [&str; 7] = ["pronto", "assinado", "simulado", "transmitido", "aceito", "rejeitado", "outro"];

fn cheio() -> App {
    let dir = App::pasta_vazia();
    let b = Banco::abrir(&dir.join("esocial.db")).unwrap();
    for (nome, cnpj) in [("OUTRA <EMPRESA> & CIA", "11444777000161"), ("EMPRESA \"A\"", CNPJ)] {
        b.salvar_config(&Config { razao_social: nome.into(), cnpj: cnpj.into(), ambiente: 2, ..Default::default() }).unwrap();
    }
    let hoje = chrono::Local::now().date_naive();
    let l = validador_esocial::leiaute::obter("evtMonit", hoje).unwrap();
    let mut c = exemplo("evtMonit", hoje);
    c.insert("ideEvento/procEmi".into(), "1".into());
    let x = l.montar(&validador_esocial::documento::novo_id(CNPJ).unwrap(), &c);
    for pre in ["e", PREFIXO] {
        for s in ESTADOS {
            for (proto, msg) in [("", ""), ("1.2.3", &*"<b>recusado</b> ".repeat(40))] {
                let id = format!("{pre}{s}{}", proto.len());
                b.inserir_evento(&id, "S-2220", 2, "11144477735", &x).unwrap();
                b.gravar_protocolo(&[&id], proto, msg).unwrap();
                b.mudar(&id, &["pronto", "assinado", "transmitido"], s, msg).unwrap();
            }
        }
    }
    let gente: Vec<Colaborador> = (0..120)
        .map(|i| Colaborador { nome: format!("PESSOA {i} 'D\"ÁVILA"), cpf: format!("{i:011}"), ..Default::default() })
        .collect();
    b.salvar_colaboradores(&gente).unwrap();
    let r = Retorno { tipo: "evtBasesFGTS".into(), per_apur: "2026-10".into(), valores: [("vrFGTS".into(), -123_456)].into(), ..Default::default() };
    b.salvar_retornos(&[r]).unwrap();
    App::em(dir, Some("senha de teste"), &[])
}

#[test]
fn toda_tela_abre_em_toda_situacao() {
    let a = cheio();
    for t in [
        "/", "/dashboard", "/configuracao", "/perfis", "/eventos", "/eventos?q=cat&grupo=x", "/colaboradores", "/colaboradores?q=ávila&pagina=99",
        "/fila?pagina=-3", "/fila?q=%25&status=todos", "/relatorios", "/relatorios?periodo=2026-10", "/canteiro", "/relatorios/exportar",
        "/colaboradores/modelo-csv", "/api/colaboradores?q=pessoa", "/api/tabela/01?q=101",
    ] {
        a.tela(t);
    }
    assert!(a.tela("/relatorios").contains("-R$ 1.234,56"));
    for s in ESTADOS {
        a.tela(&format!("/fila?status={s}"));
        for pre in ["e", PREFIXO] {
            for n in [0, 5] {
                for fim in ["detalhes", "xml", "editar", "retificar"] {
                    let t = a.tela(&format!("/fila/{pre}{s}{n}/{fim}"));
                    assert!(fim == "xml" || !t.contains("<b>recusado"), "{s}/{fim}: mensagem do governo sem escape");
                }
            }
        }
    }
    assert_eq!(a.get("/fila/nao-existe/xml").status, 404);
    assert_eq!(a.get("/nada").status, 404);
}

#[test]
fn pedidos_de_fora_nao_entram() {
    let a = cheio();
    let form = "application/x-www-form-urlencoded";
    let de_fora = a.pedir("POST", "/fila/lote/simular", &format!("{form}\r\nOrigin: http://mal.example"), b"");
    assert_eq!(de_fora.status, 403);
    // O cabeçalho escrito antes é o que vale: token errado.
    let sem_token = a.pedir("POST", "/fila/lote/simular HTTP/1.1\r\nX-CSRF-Token: errado\r\nX-Resto:", form, b"");
    assert_eq!(sem_token.status, 403);
    assert_eq!(a.post("/logout", &[("a", "b")]).status, 303);
    let r = a.get("/fila");
    assert!(r.status == 303 && r.cab.contains("/login"), "{}", r.cab);
    assert_eq!(a.post("/fila/lote/simular", &[("a", "b")]).status, 401);
}

#[test]
fn transmitido_nao_se_exclui_e_simulacao_nao_sai() {
    let a = cheio();
    assert!(a.pedir("DELETE", "/fila/etransmitido5", "", b"").corpo.contains("flash-err"));
    a.tela("/fila/etransmitido5/xml");
    assert!(!a.pedir("DELETE", "/fila/erejeitado0", "", b"").corpo.contains("flash-err"));
    let r = a.post("/fila/epronto0/simular", &[("a", "b")]);
    assert!(!r.corpo.contains("flash-err"), "{}", so_erros(&r.corpo));
    assert!(a.linha("epronto0").contains("Simulado"));
}

#[test]
fn trocar_de_empresa_nao_leva_o_certificado() {
    let a = cheio();
    a.configurar(CNPJ, &pfx(&format!("E:{CNPJ}"), 30), SENHA);
    let r = a.post("/configuracao", &[("razao_social", "NOVA"), ("cnpj", "529.982.247-25"), ("ambiente", "1")]);
    assert!(r.corpo.contains("Nenhum certificado") && r.corpo.contains("529.982.247-25"));
    assert!(a.post("/configuracao", &[("razao_social", "X"), ("cnpj", "123")]).corpo.contains("flash-err"));
}

#[test]
fn canteiro_fora_do_ar_mantem_o_evento() {
    let dir = App::pasta_vazia();
    let fora = Falso::novo(|_, _| (500, String::new()));
    Canteiro { url: fora.url.clone(), token: "t".into() }.salvar(&dir).unwrap();
    let b = Banco::abrir(&dir.join("esocial.db")).unwrap();
    let id = format!("{PREFIXO}1");
    b.inserir_evento(&id, "S-2210", 2, "", "<x/>").unwrap();
    b.gravar_protocolo(&[&id], "1.2.3", "").unwrap();
    b.mudar(&id, &["transmitido", "pronto"], "aceito", "").unwrap();
    let a = App::em(dir, Some("senha de teste"), &[]);
    assert!(a.post(&format!("/canteiro/{id}/resultado"), &[("a", "b")]).corpo.contains("flash-err"));
    assert!(a.tela("/canteiro").contains(&id));
}

const A1: &[(&str, &str)] = &[("senha_a1", SENHA)];

fn pronta(url: &str) -> (App, String) {
    let a = App::novo(&[("ESOCIAL_WS_ENVIO", url)]);
    a.configurar(CNPJ, &pfx(&format!("E:{CNPJ}"), 30), SENHA);
    let id = a.gravar("S-2220", &exemplo("evtMonit", chrono::Local::now().date_naive()));
    a.post(&format!("/fila/{id}/assinar"), A1);
    (a, id)
}

/// Excluir ou corrigir no meio do envio perderia o recibo.
#[test]
fn durante_o_envio_nada_muda() {
    let (chegou, espera) = std::sync::mpsc::channel();
    let (solta, segura) = std::sync::mpsc::channel::<()>();
    let segura = std::sync::Mutex::new(segura);
    let g = governo();
    let interno = validador_esocial::http::url(&g.url).unwrap().porta;
    // Segura o primeiro pedido até o teste tentar mexer no evento; depois repassa ao governo falso.
    let lento = Falso::novo(move |_, corpo| {
        if !corpo.contains("consultaLoteEventos") {
            chegou.send(()).unwrap();
            let _ = segura.lock().unwrap().recv();
        }
        let r = validador_esocial::http::pedir(&validador_esocial::http::Pedido {
            metodo: "POST",
            url: &format!("http://127.0.0.1:{interno}/"),
            cabecalhos: &[],
            corpo: corpo.as_bytes(),
            cert: None,
            prazo: std::time::Duration::from_secs(10),
        });
        (200, r.unwrap().texto())
    });
    let (a, id) = pronta(&lento.url);
    let antes = a.xml(&id);
    std::thread::scope(|s| {
        let t = s.spawn(|| a.post(&format!("/fila/{id}/transmitir"), A1));
        espera.recv().unwrap();
        assert!(a.pedir("DELETE", &format!("/fila/{id}"), "", b"").corpo.contains("envio em andamento"));
        let mut c = exemplo("evtMonit", chrono::Local::now().date_naive());
        c.insert("_id".into(), id.clone());
        let c: Vec<_> = c.into_iter().collect();
        assert!(a.post("/eventos/S-2220", &c).corpo.contains("envio em andamento"));
        solta.send(()).unwrap();
        assert!(!t.join().unwrap().corpo.contains("flash-err"));
    });
    assert_eq!(a.xml(&id), antes);
    a.post(&format!("/fila/{id}/recibo"), A1);
    assert!(a.linha(&id).contains("1.1.0000000000000000001"));
}

/// O governo não traz o evento na resposta: a pessoa resolve com o que está no portal.
#[test]
fn resposta_perdida_tem_saida() {
    let g = Falso::novo(|_, corpo| {
        let p = if corpo.contains("consultaLoteEventos") { "404" } else { "201" };
        (200, format!("<e><status><cdResposta>{p}</cdResposta><descResposta>x</descResposta></status><protocoloEnvio>1.2.3</protocoloEnvio></e>"))
    });
    let (a, id) = pronta(&g.url);
    a.post(&format!("/fila/{id}/transmitir"), A1);
    assert!(a.post(&format!("/fila/{id}/recibo"), A1).corpo.contains("Detalhes"));
    assert!(a.linha(&id).contains("aguardando recibo"));
    assert!(a.tela(&format!("/fila/{id}/detalhes")).contains("liberar"));
    a.post(&format!("/fila/{id}/liberar"), A1);
    assert!(a.linha(&id).contains("/transmitir"));
    let digitar = |r: &str| a.post(&format!("/fila/{id}/recibo-digitado"), &[("recibo", r)]);
    assert!(digitar("1.1.12").corpo.contains("flash-err"));
    digitar("1.1.0000000000000000077");
    let l = a.linha(&id);
    assert!(l.contains("Aceito") && l.contains("1.1.0000000000000000077"), "{l}");
}

#[test]
fn lote_importado_traz_todos_os_eventos() {
    let (a, id) = pronta("http://127.0.0.1:1");
    let x = a.xml(&id);
    let um = &x[x.find("<eSocial").unwrap()..];
    // Sem <eSocial> próprio e com prefixo declarado lá em cima, como alguns sistemas exportam.
    let nu = &um[um.find("<evtMonit").unwrap()..um.find("<Signature").unwrap_or(um.find("</eSocial").unwrap())];
    let outro = nu.replace("11144477735", "52998224725").replace("<", "<z:").replace("<z:/", "</z:");
    let lote = format!("<lote xmlns:z='urn:x'>{nu}{outro}</lote>");
    let r = a.enviar_arquivo("/eventos/importar", "arquivo_xml", "l.xml", lote.as_bytes(), &[]);
    assert!(!r.corpo.contains("flash-err"), "{}", so_erros(&r.corpo));
    assert_eq!(a.ids().len(), 3);
    assert_eq!(a.ids().iter().filter(|i| a.xml(i).contains("52998224725")).count(), 1);
}

#[test]
fn canteiro_corrigido_troca_o_xml() {
    let dir = App::pasta_vazia();
    let n = std::sync::atomic::AtomicU32::new(0);
    let c = Falso::novo(move |_, _| {
        let v = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        (200, format!(r#"{{"eventos":[{{"id":"7","tipo":"S-2210","ambiente":"restrita","xml":"{}"}}]}}"#, ["<evtCAT/>", "<lixo/>", "<evtCAT></evtCAT>"][v as usize]))
    });
    Canteiro { url: c.url.clone(), token: "t".into() }.salvar(&dir).unwrap();
    let a = App::em(dir, Some("senha de teste"), &[]);
    a.post("/canteiro/buscar", &[("a", "b")]);
    assert!(a.xml("cp-7").contains("<evtCAT/>"), "{}", a.xml("cp-7"));
    a.post("/canteiro/buscar", &[("a", "b")]);
    assert!(a.xml("cp-7").contains("<evtCAT/>"), "XML ilegível não troca o bom");
    let r = a.post("/canteiro/buscar", &[("a", "b")]);
    assert!(r.corpo.contains("assine de novo") && a.xml("cp-7").contains("</evtCAT>"));
}

/// O MSI antigo gravava na pasta do programa; a atualização não pode abrir vazia.
#[test]
fn dados_da_pasta_antiga_vem_inteiros() {
    let dir = App::pasta_vazia();
    let a = App::em(dir.clone(), Some("senha de teste"), &[]);
    a.configurar(CNPJ, &pfx(&format!("E:{CNPJ}"), 30), SENHA);
    let id = a.gravar("S-2220", &exemplo("evtMonit", chrono::Local::now().date_naive()));
    let nova = App::pasta_vazia().join("nova");
    validador_esocial::trazer_dados(&dir, &nova).unwrap();
    drop(a);
    // A pasta antiga já não existe: o certificado tem de vir da cópia, com a mesma senha de acesso.
    let b = App::em(nova, Some("senha de teste"), &[]);
    assert!(!b.post(&format!("/fila/{id}/assinar"), A1).corpo.contains("flash-err"));
}
