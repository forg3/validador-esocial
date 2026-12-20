//! Medidas de tempo. Uso: cargo test --release --test medir -- --ignored --nocapture
mod apoio;
use apoio::{CNPJ, SENHA, exemplo, pfx};
use std::time::Instant;
use validador_esocial::{assinatura, certificado, documento, leiaute, xml};

#[test]
#[ignore = "só mede"]
fn medir() {
    let hoje = chrono::Local::now().date_naive();
    let l = leiaute::obter("evtMonit", hoje).unwrap();
    let x = l.montar(&documento::novo_id(CNPJ).unwrap(), &exemplo("evtMonit", hoje));
    let i = Instant::now();
    xml::validar_xsd(&x, "evtMonit", hoje).unwrap();
    println!("xsd, primeira vez: {:?}", i.elapsed());
    let i = Instant::now();
    (0..1000).for_each(|_| xml::validar_xsd(&x, "evtMonit", hoje).unwrap());
    println!("xsd por evento: {:?}", i.elapsed() / 1000);
    let p = pfx(&format!("E:{CNPJ}"), 30);
    let i = Instant::now();
    (0..50).for_each(|_| drop(certificado::abrir(&p, SENHA).unwrap()));
    println!("abrir o certificado: {:?}", i.elapsed() / 50);
    let c = certificado::abrir(&p, SENHA).unwrap();
    let i = Instant::now();
    (0..500).for_each(|_| drop(assinatura::assinar(&x, &c).unwrap()));
    println!("assinar: {:?}", i.elapsed() / 500);
}
