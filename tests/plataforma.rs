//! O mesmo roteiro em cada sistema. As linhas gravadas são confrontadas por ferramentas/comparar.py.
//! Uso: PLATAFORMA=linux-amd64 SAIDA=arquivo.tsv cargo test --release --test plataforma -- --ignored
#[path = "aceite/ambiente.rs"]
#[allow(dead_code)]
mod ambiente;
mod apoio;
use ambiente::{App, SENHA_LOCAL, governo};
use apoio::{CNPJ, SENHA, exemplo, pfx};
use openssl::sha::sha256;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use validador_esocial::{assinatura, catalogo, certificado, leiaute, xml};

const ID: &str = "ID1112223330000002026122010000000001";

#[derive(Default)]
struct Roteiro(Vec<String>);

impl Roteiro {
    fn nota(&mut self, chave: &str, valor: impl std::fmt::Display) {
        self.0.push(format!("{chave}\t{}", valor.to_string().split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    fn medida(&mut self, chave: &str, v: f64) {
        self.nota(&format!("medida.{chave}"), format!("{v:.3}"));
    }
}

fn resumo(b: &[u8]) -> String {
    sha256(b)[..8].iter().map(|x| format!("{x:02x}")).collect()
}

/// Texto do aviso que a pessoa lê.
fn aviso(html: &str) -> String {
    let Some(i) = html.find("class=\"flash") else { return "sem aviso".into() };
    let t = &html[i..];
    let t = &t[t.find('>').unwrap() + 1..];
    let mut fora = true;
    let t: String = t[..t.find("</div>").unwrap_or(t.len())]
        .chars()
        .filter(|c| {
            match c {
                '<' => fora = false,
                '>' => {
                    fora = true;
                    return false;
                }
                _ => {}
            }
            fora
        })
        .collect();
    t
}

fn rodar(args: &[&str], pasta: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_validador-esocial"))
        .args(["-sem-navegador", "-dados"])
        .arg(pasta)
        .args(args)
        .env_remove("ESOCIAL_SENHA")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn ms(i: Instant) -> f64 {
    i.elapsed().as_secs_f64() * 1000.0
}

fn mediana(n: usize, mut f: impl FnMut()) -> f64 {
    let mut v: Vec<f64> = (0..n)
        .map(|_| {
            let i = Instant::now();
            f();
            ms(i)
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[n / 2]
}

fn leiautes(r: &mut Roteiro) {
    let dia = "2026-12-20".parse().unwrap();
    let cert = certificado::abrir(&pfx(&format!("E:{CNPJ}"), 30), SENHA).unwrap();
    for ev in catalogo::EVENTOS {
        let l = leiaute::obter(ev.tag, dia).unwrap();
        let x = l.montar(ID, &exemplo(ev.tag, dia));
        r.nota(&format!("xml.{}", ev.codigo), resumo(x.as_bytes()));
        r.nota(&format!("xsd.{}", ev.codigo), format!("{:?}", xml::validar_xsd(&x, ev.tag, dia)));
        // Cada sistema tem o seu certificado de teste: o resumo não depende da chave, o valor da assinatura sim.
        let a = assinatura::assinar(&x, &cert).unwrap();
        r.nota(&format!("digest.{}", ev.codigo), ambiente::entre(&a, "<DigestValue>", "<"));
        r.nota(&format!("assinatura.{}", ev.codigo), format!("{:?}", assinatura::verificar(&a)));
        let furado = x.replacen("<ideEmpregador>", "<ideEmpregador><naoExiste/>", 1);
        r.nota(&format!("recusa.{}", ev.codigo), format!("{:?}", xml::validar_xsd(&furado, ev.tag, dia)));
    }
}

fn telas(r: &mut Roteiro) {
    let hoje = chrono::Local::now().date_naive();
    let g = governo();
    // Espaço, acento e cedilha no caminho, como em C:\Users\José da Conceição.
    let dir = App::pasta_vazia().join("José da Conceição").join("dados");
    std::fs::create_dir_all(&dir).unwrap();
    let a = App::em(dir, Some(SENHA_LOCAL), &[("ESOCIAL_WS_ENVIO", &g.url)]);
    a.configurar(CNPJ, &pfx(&format!("E:{CNPJ}"), 30), SENHA);
    let mut ids = vec![];
    for ev in catalogo::EVENTOS {
        // S-1260 é só de empregador pessoa física: aqui vale a recusa.
        if ev.codigo == "S-1260" {
            let c: Vec<_> = exemplo(ev.tag, hoje).into_iter().collect();
            r.nota("tela.S-1260", a.post("/eventos/S-1260", &c).corpo.contains("Falta corrigir 2 ponto(s)"));
            continue;
        }
        let id = a.gravar(ev.codigo, &exemplo(ev.tag, hoje));
        let x = a.xml(&id);
        r.nota(&format!("tela.{}", ev.codigo), resumo(x.replace(ambiente::entre(&x, " Id=\"", "\""), "").as_bytes()));
        ids.push((ev.codigo, id));
    }
    for (codigo, id) in &ids {
        for passo in ["validar", "assinar", "transmitir", "recibo"] {
            let p = a.post(&format!("/fila/{id}/{passo}"), &[("senha_a1", SENHA)]);
            r.nota(&format!("passo.{codigo}.{passo}"), format!("{} {}", p.status, p.corpo.contains("flash-err")));
        }
        r.nota(&format!("fim.{codigo}"), a.linha(id).contains("Aceito"));
    }
    for t in ["/", "/eventos", "/fila", "/colaboradores", "/configuracao", "/relatorios", "/canteiro", "/nao-existe", "/colaboradores/modelo-csv"] {
        r.nota(&format!("http.{t}"), a.get(t).status);
    }
    let csv = |nome: &str, b: &[u8]| aviso(&a.enviar_arquivo("/colaboradores/importar-csv", "arquivo_csv", nome, b, &[]).corpo);
    r.nota("csv.crlf", csv("a.csv", "nome;cpf\r\nJoão;11144477735\r\n".as_bytes()));
    r.nota("csv.windows1252", csv("b.csv", b"nome;cpf\r\nConcei\xe7\xe3o;52998224725\r\n"));
    let u: Vec<u8> = "\u{feff}nome\tcpf\r\nZé\t191\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    r.nota("csv.utf16", csv("c.csv", &u));
    r.nota("csv.acentos", a.tela("/colaboradores").contains("Conceição") || a.tela("/colaboradores").contains("CONCEIÇÃO"));
    r.nota("csv.lixo", csv("d.csv", &[0, 159, 146, 150, 10]));
    let cert = |b: &[u8], s: &str| aviso(&a.enviar_arquivo("/configuracao/certificado", "arquivo_pfx", "a.pfx", b, &[("senha_a1", s)]).corpo);
    r.nota("erro.certificado-lixo", cert(b"nada", "x"));
    r.nota("erro.certificado-senha", cert(&pfx(&format!("E:{CNPJ}"), 30), "errada"));
    r.nota("erro.certificado-vencido", cert(&pfx(&format!("E:{CNPJ}"), -5), SENHA).split("20").next().unwrap());
    let x = a.enviar_arquivo("/eventos/importar", "arquivo_xml", "l.xml", b"<a><b></a>", &[]);
    r.nota("erro.xml-quebrado", aviso(&x.corpo));
}

fn defeitos(r: &mut Roteiro) {
    let hoje = chrono::Local::now().date_naive();
    let fechado = format!("http://127.0.0.1:{}", std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port());
    let dir = App::pasta_vazia();
    let a = App::em(dir.clone(), Some(SENHA_LOCAL), &[("ESOCIAL_WS_ENVIO", &fechado)]);
    a.configurar(CNPJ, &pfx(&format!("E:{CNPJ}"), 30), SENHA);
    let id = a.gravar("S-2220", &exemplo("evtMonit", hoje));
    a.post(&format!("/fila/{id}/assinar"), &[("senha_a1", SENHA)]);
    let p = a.post(&format!("/fila/{id}/transmitir"), &[("senha_a1", SENHA)]);
    r.nota("erro.governo-fora", aviso(&p.corpo).split("conectar").next().unwrap());
    r.nota("erro.governo-fora.continua-assinado", a.linha(&id).contains("/transmitir"));

    // Queda do programa no meio do uso: a cópia da pasta é o que sobra no disco.
    let copia = App::pasta_vazia();
    for f in std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().is_file()) {
        std::fs::copy(f.path(), copia.join(f.file_name())).unwrap();
    }
    let b = App::em(copia, Some(SENHA_LOCAL), &[]);
    r.nota("queda.evento-continua", b.ids().contains(&id));
    drop((a, b));

    let vazia = App::pasta_vazia();
    let erro = |o: Output| format!("{:?} {}", o.status.code(), String::from_utf8_lossy(&o.stderr));
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = l.local_addr().unwrap().port().to_string();
    r.nota("erro.porta-em-uso", erro(rodar(&["-porta", &porta], &vazia)).replace(&porta, "N"));
    r.nota("erro.opcao", erro(rodar(&["-xyz"], &vazia)));
    r.nota("erro.porta-invalida", erro(rodar(&["-porta", "99999"], &vazia)));
    let arquivo = vazia.join("arquivo");
    std::fs::write(&arquivo, "x").unwrap();
    r.nota("erro.pasta-e-arquivo", erro(rodar(&["-porta", "0"], &arquivo)).split("pasta").next().unwrap());
    let ruim = App::pasta_vazia();
    std::fs::write(ruim.join("esocial.db"), "isto não é um banco de dados, é texto".repeat(50)).unwrap();
    r.nota("erro.banco-estragado", erro(rodar(&["-porta", "0"], &ruim)).split("banco").next().unwrap());
    r.nota("versao", String::from_utf8_lossy(&rodar(&["-versao"], &vazia).stdout));
    for p in [vazia, ruim] {
        std::fs::remove_dir_all(p).unwrap();
    }
}

fn medidas(r: &mut Roteiro) {
    let hoje = chrono::Local::now().date_naive();
    let exe = env!("CARGO_BIN_EXE_validador-esocial");
    r.medida("executavel_mb", std::fs::metadata(exe).unwrap().len() as f64 / 1e6);
    let vazia = App::pasta_vazia();
    r.medida("iniciar_processo_ms", mediana(15, || drop(rodar(&["-versao"], &vazia))));
    std::fs::remove_dir_all(vazia).unwrap();
    r.medida("abrir_e_entrar_ms", mediana(7, || drop(App::novo(&[]))));
    let l = leiaute::obter("evtMonit", hoje).unwrap();
    let x = l.montar(ID, &exemplo("evtMonit", hoje));
    let p = pfx(&format!("E:{CNPJ}"), 30);
    let c = certificado::abrir(&p, SENHA).unwrap();
    xml::validar_xsd(&x, "evtMonit", hoje).unwrap();
    r.medida("xsd_ms", mediana(1001, || xml::validar_xsd(&x, "evtMonit", hoje).unwrap()));
    r.medida("assinar_ms", mediana(301, || drop(assinatura::assinar(&x, &c).unwrap())));
    r.medida("abrir_certificado_ms", mediana(51, || drop(certificado::abrir(&p, SENHA).unwrap())));
    let a = App::novo(&[]);
    a.configurar(CNPJ, &p, SENHA);
    let campos = exemplo("evtMonit", hoje);
    r.medida("gravar_evento_ms", mediana(51, || drop(a.gravar("S-2220", &campos))));
    r.medida("fila_ms", mediana(101, || drop(a.tela("/fila"))));
    r.medida("painel_ms", mediana(101, || drop(a.tela("/"))));
}

#[test]
#[ignore = "roteiro comparativo entre sistemas"]
fn roteiro() {
    let mut r = Roteiro::default();
    let i = Instant::now();
    leiautes(&mut r);
    telas(&mut r);
    defeitos(&mut r);
    std::thread::sleep(Duration::from_millis(500));
    medidas(&mut r);
    r.medida("roteiro_inteiro_s", i.elapsed().as_secs_f64());
    let saida = apoio::var("SAIDA").unwrap_or_else(|| "plataforma.tsv".into());
    std::fs::write(saida, r.0.join("\n") + "\n").unwrap();
}
