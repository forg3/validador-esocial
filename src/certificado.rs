//! Certificado A1 (.pfx/.p12): abre, identifica o titular e confere a validade.
use crate::documento::{cnpj_valido, cpf_valido};
use chrono::{DateTime, Local, NaiveDateTime};
use openssl::asn1::{Asn1Time, Asn1TimeRef};
use openssl::nid::Nid;
use openssl::pkcs12::Pkcs12;
use openssl::pkey::{PKey, Private};
use openssl::provider::Provider;
use openssl::x509::{X509, X509NameRef};
use std::sync::OnceLock;

pub struct Certificado {
    pub chave: PKey<Private>,
    pub folha: X509,
    pub cadeia: Vec<X509>,
    pub titular: String,
    /// CNPJ (e-CNPJ) ou CPF (e-CPF).
    pub documento: String,
    pub emissor: String,
    pub inicio: DateTime<Local>,
    pub fim: DateTime<Local>,
}

/// A1 exportado por Windows antigo usa RC2-40/3DES, que o OpenSSL só abre com o provedor "legacy".
fn com_legado() {
    static P: OnceLock<Option<(Provider, Provider)>> = OnceLock::new();
    P.get_or_init(|| Some((Provider::load(None, "default").ok()?, Provider::load(None, "legacy").ok()?)));
}

pub fn abrir(pfx: &[u8], senha: &str) -> Result<Certificado, String> {
    com_legado();
    let p = Pkcs12::from_der(pfx).map_err(|_| "o arquivo não é um certificado .pfx ou .p12")?;
    let p = p.parse2(senha).map_err(|e| {
        if e.errors().iter().any(|x| x.reason().is_some_and(|r| r.contains("mac verify"))) {
            "senha incorreta".to_string()
        } else {
            format!("não foi possível abrir o certificado: {e}")
        }
    })?;
    let (Some(chave), Some(folha)) = (p.pkey, p.cert) else {
        return Err("o arquivo não traz a chave privada e o certificado".into());
    };
    if chave.rsa().is_err() {
        return Err("a chave do certificado não é RSA".into());
    }
    let der = folha.to_der().map_err(|e| e.to_string())?;
    let nome = entrada(folha.subject_name(), Nid::COMMONNAME);
    let (titular, depois) = nome.split_once(':').unwrap_or((&nome, ""));
    // ICP-Brasil: 2.16.76.1.3.3 é o CNPJ; 2.16.76.1.3.1 traz nascimento (8) e CPF (11).
    let cnpj = outro_nome(&der, 3).filter(|c| cnpj_valido(c));
    let cpf = || outro_nome(&der, 1).and_then(|d| Some(d.get(8..19)?.to_string())).filter(|c| cpf_valido(c));
    let do_nome = || Some(depois.trim().to_uppercase()).filter(|c| cnpj_valido(c) || cpf_valido(c));
    Ok(Certificado {
        documento: cnpj.or_else(do_nome).or_else(cpf).unwrap_or_default(),
        titular: titular.trim().into(),
        emissor: entrada(folha.issuer_name(), Nid::COMMONNAME),
        inicio: data(folha.not_before())?,
        fim: data(folha.not_after())?,
        cadeia: p.ca.map(|c| c.into_iter().collect()).unwrap_or_default(),
        chave,
        folha,
    })
}

impl Certificado {
    /// Certificado vencido assina do mesmo jeito, mas o eSocial recusa.
    pub fn vigente(&self) -> Result<(), String> {
        let agora = Local::now();
        if agora > self.fim {
            Err(format!("o certificado venceu em {}", self.fim.format("%d/%m/%Y")))
        } else if agora < self.inicio {
            Err(format!("o certificado só vale a partir de {}", self.inicio.format("%d/%m/%Y")))
        } else {
            Ok(())
        }
    }
}

fn entrada(n: &X509NameRef, nid: Nid) -> String {
    n.entries_by_nid(nid).next().and_then(|e| e.data().to_string().ok()).unwrap_or_default()
}

fn data(t: &Asn1TimeRef) -> Result<DateTime<Local>, String> {
    let d = Asn1Time::from_unix(0).and_then(|z| z.diff(t)).map_err(|e| e.to_string())?;
    let s = i64::from(d.days) * 86400 + i64::from(d.secs);
    DateTime::from_timestamp(s, 0).map(|d| d.with_timezone(&Local)).ok_or_else(|| "validade ilegível".into())
}

/// Texto do `otherName` 2.16.76.1.3.N no certificado.
fn outro_nome(der: &[u8], n: u8) -> Option<String> {
    let oid = [0x06, 0x05, 0x60, 0x4C, 0x01, 0x03, n];
    let i = der.windows(oid.len()).position(|w| w == oid)? + oid.len();
    // [0] EXPLICIT { OCTET STRING | PrintableString | UTF8String }, todos com tamanho curto.
    let r = der.get(i..)?;
    let tam = *r.get(3)? as usize;
    if r[0] != 0xA0 || tam > 127 {
        return None;
    }
    String::from_utf8(r.get(4..4 + tam)?.to_vec()).ok()
}

pub fn rfc3339(t: &DateTime<Local>) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// Datas gravadas pela versão em Go (RFC 3339) e por esta.
pub fn ler_data(s: &str) -> Option<NaiveDateTime> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Local).naive_local())
}
