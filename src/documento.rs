//! CPF, CNPJ (inclusive alfanumérico) e o Id do evento.
use chrono::{DateTime, Local};
use std::sync::atomic::{AtomicU32, Ordering};

/// Só letras e números, em maiúsculas. O CNPJ passou a aceitar letras.
pub fn limpar(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

pub fn digitos(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn dv(valores: &[u32], pesos: impl Iterator<Item = u32>) -> u32 {
    let r = valores.iter().zip(pesos).map(|(v, p)| v * p).sum::<u32>() % 11;
    if r < 2 { 0 } else { 11 - r }
}

pub fn cpf_valido(s: &str) -> bool {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    d.len() == 11
        && s.len() == 11
        && d.iter().any(|x| *x != d[0])
        && d[9] == dv(&d[..9], (2..=10).rev())
        && d[10] == dv(&d[..10], (2..=11).rev())
}

/// Letras valem o código ASCII menos 48 (IN RFB 2.229/2024); os dois dígitos finais são sempre numéricos.
pub fn cnpj_valido(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 14 || !b[..12].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) {
        return false;
    }
    if !b[12..].iter().all(u8::is_ascii_digit) || b.iter().all(|x| *x == b[0]) {
        return false;
    }
    let v: Vec<u32> = b.iter().map(|c| u32::from(*c) - 48).collect();
    let pesos = |n: u32| (2..=n).rev().chain((2..=9).rev());
    v[12] == dv(&v[..12], pesos(5)) && v[13] == dv(&v[..13], pesos(6))
}

/// Quem declara: (tpInsc, nrInsc) do grupo ideEmpregador. Empresa usa a raiz de 8; pessoa física, o CPF.
pub fn empregador(doc: &str) -> Option<(u8, String)> {
    let d = limpar(doc);
    if cnpj_valido(&d) {
        Some((1, d[..8].into()))
    } else if cpf_valido(&d) {
        Some((2, d))
    } else {
        None
    }
}

/// `ID` + tpInsc + inscrição com 14 posições + AAAAMMDDHHMMSS + sequencial de 5.
pub fn novo_id(doc: &str) -> Option<String> {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let (tp, nr) = empregador(doc)?;
    let agora: DateTime<Local> = Local::now();
    let n = SEQ.fetch_add(1, Ordering::Relaxed) % 99999 + 1;
    Some(format!("ID{tp}{nr:0<14}{}{n:05}", agora.format("%Y%m%d%H%M%S")))
}

pub fn id_valido(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 36
        && id.starts_with("ID")
        && b[2].is_ascii_digit()
        && b[3..15].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        && b[15..].iter().all(u8::is_ascii_digit)
}

pub fn formatar(doc: &str) -> String {
    let d = limpar(doc);
    match d.len() {
        11 => format!("{}.{}.{}-{}", &d[..3], &d[3..6], &d[6..9], &d[9..]),
        14 => format!("{}.{}.{}/{}-{}", &d[..2], &d[2..5], &d[5..8], &d[8..12], &d[12..]),
        _ => doc.into(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn digitos_verificadores() {
        assert!(cpf_valido("11144477735"));
        assert!(!cpf_valido("11111111111"));
        assert!(!cpf_valido("11144477734"));
        assert!(cnpj_valido("11222333000181"));
        assert!(!cnpj_valido("11222333000182"));
        // Exemplo publicado pela Receita para o CNPJ alfanumérico.
        assert!(cnpj_valido("12ABC34501DE35"));
        assert!(!cnpj_valido("12ABC34501DE36"));
    }

    #[test]
    fn ids() {
        let a = novo_id("12.ABC.345/01DE-35").unwrap();
        assert!(a.starts_with("ID112ABC345000000") && id_valido(&a), "{a}");
        assert_ne!(a, novo_id("12ABC34501DE35").unwrap());
        assert!(novo_id("11144477735").unwrap().starts_with("ID211144477735000"));
        assert!(novo_id("").is_none());
    }
}
