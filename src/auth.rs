//! Senha local, sessão, limite de tentativas e token contra formulário de outro site.
use openssl::sha::Sha256;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const COOKIE: &str = "esocial_sessao";
pub const HORAS: u64 = 12;

#[derive(Serialize, Deserialize)]
struct Registro {
    salt: String,
    hash: String,
}

pub struct Auth {
    salt: Vec<u8>,
    hash: Vec<u8>,
    pub csrf: String,
    /// Senha sorteada na primeira execução, para mostrar no terminal.
    pub senha_inicial: Option<String>,
    sessoes: Mutex<HashMap<String, Instant>>,
    tentativas: Mutex<HashMap<(&'static str, IpAddr), Vec<Instant>>>,
    hosts: Vec<String>,
    qualquer_host: bool,
}

fn aleatorio(n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    openssl::rand::rand_bytes(&mut b).expect("sem fonte de aleatoriedade");
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn de_hex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.is_ascii() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Mesma conta da versão em Go, para a senha antiga continuar valendo.
fn derivar(salt: &[u8], senha: &str) -> Vec<u8> {
    let passo = |d: &[u8]| {
        let mut h = Sha256::new();
        h.update(salt);
        h.update(d);
        h.finish()
    };
    (0..100_000).fold(passo(senha.as_bytes()), |d, _| passo(&d)).to_vec()
}

pub fn iguais(a: &[u8], b: &[u8]) -> bool {
    !a.is_empty() && a.len() == b.len() && openssl::memcmp::eq(a, b)
}

impl Auth {
    pub fn novo(dir: &Path, senha: Option<&str>, host: &str) -> Result<Auth, String> {
        let arq = dir.join("auth.json");
        let salvo = std::fs::read(&arq).ok().and_then(|b| {
            let r: Registro = serde_json::from_slice(&b).ok()?;
            Some((de_hex(&r.salt)?, de_hex(&r.hash)?))
        });
        let (mut inicial, mut gravar) = (None, true);
        let (salt, hash) = match (senha, salvo) {
            (None, Some(s)) => {
                gravar = false;
                s
            }
            (s, _) => {
                let senha = s.map_or_else(|| hex(&aleatorio(12)), String::from);
                if s.is_none() {
                    inicial = Some(senha.clone());
                }
                let salt = aleatorio(16);
                let h = derivar(&salt, &senha);
                (salt, h)
            }
        };
        if gravar {
            let r = Registro { salt: hex(&salt), hash: hex(&hash) };
            crate::gravar_privado(&arq, &serde_json::to_vec(&r).map_err(|e| e.to_string())?)?;
        }
        let mut hosts: Vec<String> = ["localhost", "127.0.0.1", "::1"].map(String::from).into();
        hosts.push(host.to_lowercase());
        Ok(Auth {
            salt,
            hash,
            csrf: hex(&aleatorio(32)),
            senha_inicial: inicial,
            sessoes: Mutex::default(),
            tentativas: Mutex::default(),
            qualquer_host: matches!(host, "0.0.0.0" | "::"),
            hosts,
        })
    }

    pub fn senha_certa(&self, senha: &str) -> bool {
        iguais(&derivar(&self.salt, senha), &self.hash)
    }

    pub fn abrir_sessao(&self) -> String {
        let t = hex(&aleatorio(32));
        let mut s = self.sessoes.lock().unwrap_or_else(|e| e.into_inner());
        s.retain(|_, fim| *fim > Instant::now());
        s.insert(t.clone(), Instant::now() + Duration::from_secs(HORAS * 3600));
        t
    }

    pub fn sessao_valida(&self, t: &str) -> bool {
        let s = self.sessoes.lock().unwrap_or_else(|e| e.into_inner());
        s.get(t).is_some_and(|fim| *fim > Instant::now())
    }

    pub fn fechar_sessao(&self, t: &str) {
        self.sessoes.lock().unwrap_or_else(|e| e.into_inner()).remove(t);
    }

    /// Até `max` por minuto para cada endereço.
    pub fn permitir(&self, oque: &'static str, ip: IpAddr, max: usize) -> bool {
        let mut t = self.tentativas.lock().unwrap_or_else(|e| e.into_inner());
        let v = t.entry((oque, ip)).or_default();
        v.retain(|i| i.elapsed() < Duration::from_secs(60));
        let ok = v.len() < max;
        if ok {
            v.push(Instant::now());
        }
        ok
    }

    /// Acertou: a tentativa não conta.
    pub fn perdoar(&self, oque: &'static str, ip: IpAddr) {
        let mut t = self.tentativas.lock().unwrap_or_else(|e| e.into_inner());
        t.entry((oque, ip)).or_default().pop();
    }

    /// Barra outro site que aponte o nome dele para 127.0.0.1.
    pub fn host_permitido(&self, host: &str) -> bool {
        let h = host.to_lowercase();
        let h = match h.rsplit_once(':') {
            Some((a, p)) if p.bytes().all(|b| b.is_ascii_digit()) => a,
            _ => &h,
        };
        let h = h.trim_matches(['[', ']']);
        self.qualquer_host || self.hosts.iter().any(|x| x == h)
    }
}

/// O pedido que grava veio do próprio site? `None` é cabeçalho ausente.
pub fn origem_permitida(host: &str, site: Option<&str>, origem: Option<&str>, referer: Option<&str>) -> bool {
    let mesmo = |u: &str| {
        let u = u.split_once("://").map_or(u, |x| x.1);
        u.split(['/', '?', '#']).next().unwrap_or_default().eq_ignore_ascii_case(host)
    };
    if site.is_some_and(|s| s != "same-origin" && s != "none") {
        return false;
    }
    match origem {
        // Com Referrer-Policy: no-referrer o navegador manda "null" até no próprio site.
        Some("null") if site.is_none() => return false,
        Some(o) if o != "null" && !mesmo(o) => return false,
        _ => {}
    }
    referer.is_none_or(mesmo)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn origem() {
        let h = "localhost:8000";
        assert!(origem_permitida(h, Some("same-origin"), Some("null"), None));
        assert!(origem_permitida(h, None, Some("http://localhost:8000"), Some("http://localhost:8000/fila")));
        assert!(!origem_permitida(h, None, Some("null"), None));
        assert!(!origem_permitida(h, Some("cross-site"), None, None));
        assert!(!origem_permitida(h, None, Some("http://localhost:9000"), None));
        assert!(!origem_permitida(h, None, None, Some("http://mau.example/localhost:8000")));
    }

    #[test]
    fn senha_hosts_e_limite() {
        let d = std::env::temp_dir().join(crate::banco::novo_id("auth"));
        std::fs::create_dir_all(&d).unwrap();
        let a = Auth::novo(&d, None, "127.0.0.1").unwrap();
        let s = a.senha_inicial.clone().unwrap();
        let b = Auth::novo(&d, None, "127.0.0.1").unwrap();
        assert!(b.senha_inicial.is_none() && b.senha_certa(&s) && !b.senha_certa("outra"));
        assert!(b.host_permitido("localhost:8000") && b.host_permitido("[::1]:8000") && !b.host_permitido("mau.example"));
        let ip = "127.0.0.1".parse().unwrap();
        assert_eq!((0..10).filter(|_| b.permitir("x", ip, 8)).count(), 8);
        let t = b.abrir_sessao();
        assert!(b.sessao_valida(&t) && !b.sessao_valida(""));
        b.fechar_sessao(&t);
        assert!(!b.sessao_valida(&t));
        std::fs::remove_dir_all(d).unwrap();
    }
}
