//! Toda tela abre em toda situação, e as ações que o aceite não cobre. Erro de modelo só aparece ao desenhar.
#[path = "aceite/ambiente.rs"]
#[allow(dead_code)]
mod ambiente;
#[allow(dead_code)]
mod apoio;
use ambiente::{App, Falso, so_erros};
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
