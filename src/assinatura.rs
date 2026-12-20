//! XMLDSig do eSocial: envelopada, URI vazia, C14N 1.0 inclusiva e RSA-SHA256.
use crate::certificado::Certificado;
use crate::xml::c14n;
use openssl::base64::{decode_block, encode_block};
use openssl::hash::MessageDigest;
use openssl::sha::sha256;
use openssl::sign::{Signer, Verifier};
use openssl::x509::X509;
use roxmltree::Document;

const DS: &str = "http://www.w3.org/2000/09/xmldsig#";

fn signed_info(digest: &str) -> String {
    format!(
        concat!(
            r#"<SignedInfo xmlns="{0}">"#,
            r#"<CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"></CanonicalizationMethod>"#,
            r#"<SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"></SignatureMethod>"#,
            r#"<Reference URI=""><Transforms>"#,
            r#"<Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"></Transform>"#,
            r#"<Transform Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"></Transform></Transforms>"#,
            r#"<DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"></DigestMethod>"#,
            r#"<DigestValue>{1}</DigestValue></Reference></SignedInfo>"#
        ),
        DS, digest
    )
}

/// Assina o evento. Uma assinatura que já exista é trocada.
pub fn assinar(xml: &str, cert: &Certificado) -> Result<String, String> {
    cert.vigente()?;
    let xml = sem_assinatura(xml)?;
    let digest = encode_block(&sha256(&c14n(&xml, true)?));
    let info = signed_info(&digest); // já na forma canônica
    let erro = |e: openssl::error::ErrorStack| format!("falha ao assinar: {e}");
    let mut s = Signer::new(MessageDigest::sha256(), &cert.chave).map_err(erro)?;
    let valor = encode_block(&s.sign_oneshot_to_vec(info.as_bytes()).map_err(erro)?);
    let folha = encode_block(&cert.folha.to_der().map_err(erro)?);
    let bloco = format!(
        concat!(
            r#"<Signature xmlns="{}">{}<SignatureValue>{}</SignatureValue><KeyInfo><X509Data>"#,
            r#"<X509Certificate>{}</X509Certificate></X509Data></KeyInfo></Signature>"#
        ),
        DS,
        info.replacen(&format!(" xmlns=\"{DS}\""), "", 1),
        valor,
        folha
    );
    let i = xml.rfind("</eSocial>").ok_or("o XML não termina em </eSocial>")?;
    Ok(format!("{}{bloco}{}", &xml[..i], &xml[i..]))
}

fn sem_assinatura(xml: &str) -> Result<String, String> {
    let d = Document::parse(xml).map_err(|e| format!("XML malformado: {e}"))?;
    let s = d.root_element().children().find(|n| n.has_tag_name((DS, "Signature"))).map(|n| n.range());
    Ok(match s {
        Some(r) => format!("{}{}", &xml[..r.start], &xml[r.end..]),
        None => xml.into(),
    })
}

/// Confere o resumo e a assinatura com o certificado que vai no próprio XML.
pub fn verificar(xml: &str) -> Result<(), String> {
    let d = Document::parse(xml).map_err(|e| format!("XML malformado: {e}"))?;
    let s = d.root_element().children().find(|n| n.has_tag_name((DS, "Signature"))).ok_or("o evento não está assinado")?;
    let texto = |nome: &str| -> Result<String, String> {
        let n = s.descendants().find(|n| n.has_tag_name((DS, nome))).ok_or(format!("assinatura sem <{nome}>"))?;
        Ok(n.text().unwrap_or_default().split_whitespace().collect())
    };
    let digest = texto("DigestValue")?;
    if digest != encode_block(&sha256(&c14n(xml, true)?)) {
        return Err("o conteúdo foi alterado depois da assinatura".into());
    }
    let info = s.children().find(|n| n.has_tag_name((DS, "SignedInfo"))).ok_or("assinatura sem <SignedInfo>")?;
    // O SignedInfo é canonicalizado fora do documento; o namespace herdado entra de volta.
    let solto = xml[info.range()].replacen("<SignedInfo>", &format!("<SignedInfo xmlns=\"{DS}\">"), 1);
    let canonico = c14n(&solto, false)?;
    let erro = |_| "assinatura ilegível".to_string();
    let folha = X509::from_der(&decode_block(&texto("X509Certificate")?).map_err(erro)?).map_err(erro)?;
    let chave = folha.public_key().map_err(erro)?;
    let mut v = Verifier::new(MessageDigest::sha256(), &chave).map_err(erro)?;
    match v.verify_oneshot(&decode_block(&texto("SignatureValue")?).map_err(erro)?, &canonico) {
        Ok(true) => Ok(()),
        _ => Err("a assinatura não confere com o certificado".into()),
    }
}
