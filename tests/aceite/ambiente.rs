//! Roda o programa de verdade, conversa com ele como um navegador e finge ser o governo e o Canteiro Prime.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SENHA_LOCAL: &str = "senha do teste";

pub struct Resp {
    pub status: u16,
    pub cab: String,
    pub corpo: String,
}

pub struct App {
    filho: Child,
    porta: u16,
    cookie: String,
    csrf: String,
    pub dir: PathBuf,
}

fn pasta() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("aceite-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

impl App {
    pub fn novo(env: &[(&str, &str)]) -> App {
        App::em(pasta(), Some(SENHA_LOCAL), env)
    }

    pub fn pasta_vazia() -> PathBuf {
        pasta()
    }

    /// `senha` vazia usa a que já está gravada em auth.json.
    pub fn em(dir: PathBuf, senha: Option<&str>, env: &[(&str, &str)]) -> App {
        let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut c = Command::new(env!("CARGO_BIN_EXE_validador-esocial"));
        c.args(["-sem-navegador", "-porta", &porta.to_string(), "-dados"]).arg(&dir);
        for v in ["ESOCIAL_SENHA", "ESOCIAL_WS_ENVIO", "ESOCIAL_WS_CONSULTA", "CANTEIRO_URL", "CANTEIRO_TOKEN"] {
            c.env_remove(v);
        }
        if let Some(s) = senha {
            c.env("ESOCIAL_SENHA", s);
        }
        let filho = c.envs(env.iter().copied()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let mut a = App { filho, porta, cookie: String::new(), csrf: String::new(), dir };
        let fim = Instant::now() + Duration::from_secs(20);
        while TcpStream::connect(("127.0.0.1", porta)).is_err() {
            assert!(Instant::now() < fim, "o programa não abriu a porta");
            std::thread::sleep(Duration::from_millis(20));
        }
        a.entrar(senha.unwrap_or("senha antiga"));
        a
    }

    fn entrar(&mut self, senha: &str) {
        let r = self.get("/login");
        self.csrf = entre(&r.corpo, "name=\"csrf_token\" value=\"", "\"").to_string();
        let r = self.post("/login", &[("senha", senha)]);
        assert_eq!(r.status, 303, "login recusado: {}", r.corpo);
        self.cookie = entre(&r.cab, "esocial_sessao=", ";").to_string();
    }

    pub fn pedir(&self, metodo: &str, caminho: &str, tipo: &str, corpo: &[u8]) -> Resp {
        let mut s = TcpStream::connect(("127.0.0.1", self.porta)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let cab = format!(
            "{metodo} {caminho} HTTP/1.1\r\nHost: localhost:{}\r\nCookie: esocial_sessao={}\r\nX-CSRF-Token: {}\r\n\
             Content-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.porta,
            self.cookie,
            self.csrf,
            corpo.len()
        );
        s.write_all(cab.as_bytes()).unwrap();
        s.write_all(corpo).unwrap();
        let mut v = vec![];
        s.read_to_end(&mut v).unwrap();
        let t = String::from_utf8_lossy(&v).into_owned();
        let (cab, corpo) = t.split_once("\r\n\r\n").expect("resposta HTTP");
        let status = cab.split(' ').nth(1).unwrap().parse().unwrap();
        Resp { status, cab: cab.into(), corpo: corpo.into() }
    }

    pub fn get(&self, caminho: &str) -> Resp {
        self.pedir("GET", caminho, "text/plain", b"")
    }

    /// Abre a tela e exige que ela exista.
    pub fn tela(&self, caminho: &str) -> String {
        let r = self.get(caminho);
        assert_eq!(r.status, 200, "{caminho}: {}", r.corpo);
        r.corpo
    }

    pub fn post<K: AsRef<str>, V: AsRef<str>>(&self, caminho: &str, campos: &[(K, V)]) -> Resp {
        let c: Vec<String> = campos.iter().map(|(k, v)| format!("{}={}", url(k.as_ref()), url(v.as_ref()))).collect();
        self.pedir("POST", caminho, "application/x-www-form-urlencoded", c.join("&").as_bytes())
    }

    pub fn enviar_arquivo(&self, caminho: &str, campo: &str, nome: &str, dados: &[u8], outros: &[(&str, &str)]) -> Resp {
        let mut b = vec![];
        for (k, v) in outros {
            b.extend(format!("--XX\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
        }
        b.extend(format!("--XX\r\nContent-Disposition: form-data; name=\"{campo}\"; filename=\"{nome}\"\r\n\r\n").bytes());
        b.extend(dados);
        b.extend(b"\r\n--XX--\r\n");
        self.pedir("POST", caminho, "multipart/form-data; boundary=XX", &b)
    }

    /// Empresa, certificado A1 e envio real ligados.
    pub fn configurar(&self, cnpj: &str, pfx: &[u8], senha: &str) {
        let r = self.post("/configuracao", &[("razao_social", "EMPRESA DE TESTE"), ("cnpj", cnpj), ("ambiente", "2")]);
        assert_eq!(r.status, 200, "{}", r.corpo);
        let r = self.enviar_arquivo("/configuracao/certificado", "arquivo_pfx", "a.pfx", pfx, &[("senha_a1", senha)]);
        assert!(r.status == 200 && !r.corpo.contains("flash-err"), "{}", r.corpo);
        let r = self.post("/configuracao/modo-transmissao", &[("modo_transmissao", "real")]);
        assert_eq!(r.status, 200, "{}", r.corpo);
    }

    /// Grava o evento pela tela e devolve o Id dele na fila.
    pub fn gravar(&self, codigo: &str, campos: &validador_esocial::leiaute::Campos) -> String {
        let antes = self.ids();
        let c: Vec<(&String, &String)> = campos.iter().collect();
        let r = self.post(&format!("/eventos/{codigo}"), &c);
        let novo = self.ids().into_iter().find(|i| !antes.contains(i));
        novo.unwrap_or_else(|| panic!("{codigo} não foi gravado ({}): {}", r.status, so_erros(&r.corpo)))
    }

    /// Ids dos eventos na primeira página da fila.
    pub fn ids(&self) -> Vec<String> {
        let t = self.tela("/fila");
        t.split("id=\"linha-evento-").skip(1).map(|p| p.split('"').next().unwrap().to_string()).collect()
    }

    /// Linha do evento na fila, do jeito que a pessoa lê.
    pub fn linha(&self, id: &str) -> String {
        let t = self.tela("/fila");
        let i = t.find(&format!("id=\"linha-evento-{id}\"")).unwrap_or_else(|| panic!("{id} não está na fila"));
        t[i..].split("</tr>").next().unwrap().to_string()
    }

    pub fn xml(&self, id: &str) -> String {
        self.tela(&format!("/fila/{id}/xml"))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn so_erros(html: &str) -> String {
    html.split("flash-err").nth(1).unwrap_or("sem mensagem de erro").chars().take(1500).collect()
}

pub fn entre<'a>(t: &'a str, a: &str, b: &str) -> &'a str {
    let i = t.find(a).unwrap_or_else(|| panic!("faltou {a:?}")) + a.len();
    &t[i..i + t[i..].find(b).unwrap()]
}

fn url(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

type Resposta = dyn Fn(&str, &str) -> (u16, String) + Send + Sync;

/// Servidor HTTP de mentira. A função recebe (linha do pedido, corpo) e devolve (status, corpo).
pub struct Falso {
    pub url: String,
    pub pedidos: Arc<Mutex<Vec<(String, String)>>>,
}

impl Falso {
    pub fn novo(f: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static) -> Falso {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let pedidos = Arc::new(Mutex::new(vec![]));
        let (p, f): (_, Arc<Resposta>) = (pedidos.clone(), Arc::new(f));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                atender(s, &p, &f);
            }
        });
        Falso { url, pedidos }
    }
}

fn atender(mut s: TcpStream, pedidos: &Mutex<Vec<(String, String)>>, f: &Arc<Resposta>) {
    let mut v = vec![];
    let mut t = [0; 8192];
    let (linha, corpo) = loop {
        let n = s.read(&mut t).unwrap_or(0);
        if n == 0 {
            return;
        }
        v.extend_from_slice(&t[..n]);
        let Some(i) = v.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let cab = String::from_utf8_lossy(&v[..i]).into_owned();
        let tam = cab
            .lines()
            .find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|n| n.trim().parse::<usize>().ok()))
            .unwrap_or(0);
        if v.len() >= i + 4 + tam {
            break (cab.lines().next().unwrap().to_string(), String::from_utf8_lossy(&v[i + 4..]).into_owned());
        }
    };
    pedidos.lock().unwrap().push((linha.clone(), corpo.clone()));
    let (st, r) = f(&linha, &corpo);
    let _ = write!(s, "HTTP/1.1 {st} X\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{r}", r.len());
}

/// Governo que aceita tudo: cada evento ganha o recibo `1.1.<ordem>`.
pub fn governo() -> Falso {
    let lotes: Mutex<HashMap<String, Vec<String>>> = Mutex::default();
    let total = std::sync::atomic::AtomicU32::new(0);
    Falso::novo(move |_, corpo| {
        let mut lotes = lotes.lock().unwrap();
        if corpo.contains("consultaLoteEventos") {
            let p = entre(corpo, "<protocoloEnvio>", "<");
            let eventos: String = lotes[p]
                .iter()
                .map(|id| {
                    let n = total.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    format!(
                        "<evento Id=\"{id}\"><retornoEvento><eSocial><retornoEvento><processamento><cdResposta>201</cdResposta>\
                         <descResposta>Sucesso &amp; fim</descResposta></processamento><recibo><nrRecibo>1.1.{n:019}</nrRecibo>\
                         </recibo></retornoEvento></eSocial></retornoEvento></evento>"
                    )
                })
                .collect();
            let r = "<retornoProcessamentoLoteEventos><status><cdResposta>201</cdResposta><descResposta>Lote processado</descResposta></status>";
            (200, format!("<e><eSocial>{r}<retornoEventos>{eventos}</retornoEventos></retornoProcessamentoLoteEventos></eSocial></e>"))
        } else {
            let p = format!("1.2.202612.{:019}", lotes.len() + 1);
            let ids = corpo.split("<evento Id=\"").skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect();
            lotes.insert(p.clone(), ids);
            (
                200,
                format!(
                    "<e><eSocial><retornoEnvioLoteEventos><status><cdResposta>201</cdResposta><descResposta>Lote recebido</descResposta>\
                     </status><dadosRecepcaoLote><protocoloEnvio>{p}</protocoloEnvio></dadosRecepcaoLote></retornoEnvioLoteEventos></eSocial></e>"
                ),
            )
        }
    })
}
