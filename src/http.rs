//! Cliente HTTP/1.1 mínimo, bloqueante. Existe porque o eSocial (IIS) pede o certificado por renegociação
//! do TLS 1.2, que o OpenSSL faz e o rustls não.
use crate::certificado::Certificado;
use openssl::ssl::{SslConnector, SslMethod, SslVersion};
use openssl::x509::X509;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const MAX_RESPOSTA: usize = 20 << 20;

pub struct Resposta {
    pub status: u16,
    pub corpo: Vec<u8>,
}

impl Resposta {
    pub fn texto(&self) -> String {
        String::from_utf8_lossy(&self.corpo).into_owned()
    }
}

#[derive(Debug)]
pub enum Falha {
    /// Nada chegou ao servidor: pode repetir.
    NaoEnviado(String),
    /// O pedido saiu, mas a resposta não veio: o servidor pode ter recebido.
    SemResposta(String),
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Falha::NaoEnviado(m) | Falha::SemResposta(m) => f.write_str(m),
        }
    }
}

pub struct Url {
    pub tls: bool,
    pub host: String,
    pub porta: u16,
    pub caminho: String,
}

pub fn url(s: &str) -> Option<Url> {
    let (tls, r) = match s.split_once("://")? {
        ("https", r) => (true, r),
        ("http", r) => (false, r),
        _ => return None,
    };
    let (autoridade, caminho) = r.find('/').map_or((r, "/"), |i| r.split_at(i));
    let (host, porta) = match autoridade.rsplit_once(':') {
        Some((h, p)) if !p.ends_with(']') => (h, p.parse().ok()?),
        _ => (autoridade, if tls { 443 } else { 80 }),
    };
    let ok = !host.is_empty() && !s.contains(|c: char| c.is_whitespace() || c.is_control() || c == '@');
    ok.then(|| Url { tls, host: host.into(), porta, caminho: caminho.into() })
}

pub struct Pedido<'a> {
    pub metodo: &'a str,
    pub url: &'a str,
    pub cabecalhos: &'a [(&'a str, &'a str)],
    pub corpo: &'a [u8],
    pub cert: Option<&'a Certificado>,
    pub prazo: Duration,
}

trait Canal: Read + Write {}
impl<T: Read + Write> Canal for T {}

pub fn pedir(p: &Pedido) -> Result<Resposta, Falha> {
    use Falha::{NaoEnviado, SemResposta};
    let u = url(p.url).ok_or_else(|| NaoEnviado("endereço inválido".into()))?;
    let fim = Instant::now() + p.prazo;
    let tcp = conectar(&u, p.prazo.min(Duration::from_secs(20))).map_err(NaoEnviado)?;
    let _ = tcp.set_read_timeout(Some(p.prazo));
    let _ = tcp.set_write_timeout(Some(p.prazo));
    let mut canal: Box<dyn Canal> = if u.tls {
        let c = conector(p.cert).map_err(|e| NaoEnviado(format!("falha ao preparar o TLS: {e}")))?;
        let host = u.host.trim_matches(['[', ']']);
        Box::new(c.connect(host, tcp).map_err(|e| NaoEnviado(format!("falha no TLS com {}: {e}", u.host)))?)
    } else {
        Box::new(tcp)
    };
    let padrao = if u.tls { 443 } else { 80 };
    let host = if u.porta == padrao { u.host.clone() } else { format!("{}:{}", u.host, u.porta) };
    let mut req = format!("{} {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n", p.metodo, u.caminho);
    for (k, v) in p.cabecalhos {
        if v.contains(['\r', '\n']) {
            return Err(NaoEnviado(format!("cabeçalho {k} inválido")));
        }
        req += &format!("{k}: {v}\r\n");
    }
    req += &format!("Content-Length: {}\r\n\r\n", p.corpo.len());
    let enviar = |c: &mut Box<dyn Canal>| c.write_all(req.as_bytes()).and_then(|()| c.write_all(p.corpo)).and_then(|()| c.flush());
    enviar(&mut canal).map_err(|e| SemResposta(format!("a conexão caiu durante o envio: {e}")))?;
    ler(&mut canal, fim).map_err(SemResposta)
}

fn conectar(u: &Url, prazo: Duration) -> Result<TcpStream, String> {
    let host = u.host.trim_matches(['[', ']']);
    let alvos = (host, u.porta).to_socket_addrs().map_err(|_| format!("não encontrei o endereço {host}; confira a internet"))?;
    let mut ultimo = format!("não encontrei o endereço {host}");
    for a in alvos {
        match TcpStream::connect_timeout(&a, prazo) {
            Ok(t) => return Ok(t),
            Err(e) => ultimo = format!("não consegui conectar em {host}: {e}"),
        }
    }
    Err(ultimo)
}

fn conector(cert: Option<&Certificado>) -> Result<SslConnector, String> {
    let e = |e: openssl::error::ErrorStack| e.to_string();
    let mut b = SslConnector::builder(SslMethod::tls_client()).map_err(e)?;
    b.set_min_proto_version(Some(SslVersion::TLS1_2)).map_err(e)?;
    // O OpenSSL embutido não conhece a pasta de certificados de cada sistema.
    for c in rustls_native_certs::load_native_certs().certs {
        if let Ok(c) = X509::from_der(&c) {
            let _ = b.cert_store_mut().add_cert(c);
        }
    }
    if let Ok(pem) = std::env::var("ESOCIAL_CA_EXTRA") {
        for c in X509::stack_from_pem(&std::fs::read(&pem).map_err(|e| format!("{pem}: {e}"))?).map_err(e)? {
            b.cert_store_mut().add_cert(c).map_err(e)?;
        }
    }
    if let Some(c) = cert {
        b.set_certificate(&c.folha).map_err(e)?;
        b.set_private_key(&c.chave).map_err(e)?;
        for i in &c.cadeia {
            b.add_extra_chain_cert(i.clone()).map_err(e)?;
        }
    }
    Ok(b.build())
}

fn ler(c: &mut Box<dyn Canal>, fim: Instant) -> Result<Resposta, String> {
    let mut buf = vec![];
    let mut t = [0u8; 16384];
    let mut cab = None;
    loop {
        if let Some((i, ref tam)) = cab
            && completo(&buf[i..], tam)
        {
            break;
        }
        if buf.len() > MAX_RESPOSTA {
            return Err("resposta grande demais".into());
        }
        if Instant::now() > fim {
            return Err("o servidor demorou demais para responder".into());
        }
        match c.read(&mut t) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&t[..n]),
            // Servidor que fecha sem o aviso do TLS: vale o que chegou; o tamanho é conferido abaixo.
            Err(_) if cab.is_some() => break,
            Err(e) => return Err(format!("o servidor não respondeu: {e}")),
        }
        if cab.is_none()
            && let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let texto = String::from_utf8_lossy(&buf[..i]).to_lowercase();
            if texto.starts_with("http/1.1 100") {
                buf.drain(..i + 4);
                continue;
            }
            cab = Some((i + 4, tamanho(&texto)));
        }
    }
    let (i, tam) = cab.ok_or("o servidor fechou a conexão sem responder")?;
    let status = String::from_utf8_lossy(&buf[..i]).split(' ').nth(1).and_then(|s| s.parse().ok()).ok_or("resposta ilegível")?;
    let corpo = &buf[i..];
    if !completo(corpo, &tam) && tam != Tamanho::AteFechar {
        return Err("a resposta chegou cortada".into());
    }
    let corpo = match tam {
        Tamanho::Exato(n) => corpo[..n].to_vec(),
        Tamanho::AteFechar => corpo.to_vec(),
        Tamanho::Pedacos => juntar(corpo).ok_or("resposta em pedaços ilegível")?,
    };
    Ok(Resposta { status, corpo })
}

#[derive(PartialEq)]
enum Tamanho {
    Exato(usize),
    Pedacos,
    AteFechar,
}

fn tamanho(cab: &str) -> Tamanho {
    let v = |nome: &str| cab.lines().find_map(|l| l.strip_prefix(nome)).map(str::trim);
    if v("transfer-encoding:").is_some_and(|t| t.contains("chunked")) {
        return Tamanho::Pedacos;
    }
    v("content-length:").and_then(|n| n.parse().ok()).map_or(Tamanho::AteFechar, Tamanho::Exato)
}

fn completo(corpo: &[u8], t: &Tamanho) -> bool {
    match t {
        Tamanho::Exato(n) => corpo.len() >= *n,
        Tamanho::Pedacos => juntar(corpo).is_some(),
        Tamanho::AteFechar => false,
    }
}

fn juntar(mut c: &[u8]) -> Option<Vec<u8>> {
    let mut o = vec![];
    loop {
        let i = c.windows(2).position(|w| w == b"\r\n")?;
        let n = usize::from_str_radix(std::str::from_utf8(&c[..i]).ok()?.split(';').next()?.trim(), 16).ok()?;
        if n == 0 {
            return Some(o);
        }
        o.extend_from_slice(c.get(i + 2..(i + 2).checked_add(n)?)?);
        c = c.get(i + 2 + n + 2..)?;
    }
}
