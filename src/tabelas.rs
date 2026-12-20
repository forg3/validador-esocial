//! Tabelas oficiais do eSocial e CBO, embutidas.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Tabela {
    pub titulo: String,
    pub itens: Vec<(String, String)>,
}

fn todas() -> &'static BTreeMap<String, Tabela> {
    static T: OnceLock<BTreeMap<String, Tabela>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t: BTreeMap<String, Tabela> =
            serde_json::from_str(include_str!("../ativos/tabelas/esocial.json")).expect("tabelas embutidas");
        t.insert("CBO".into(), serde_json::from_str(include_str!("../ativos/tabelas/cbo.json")).expect("CBO embutida"));
        t
    })
}

pub fn itens(n: &str) -> Option<&'static Tabela> {
    todas().get(n)
}

pub fn descricao(n: &str, codigo: &str) -> Option<&'static str> {
    itens(n)?.itens.iter().find(|(c, _)| c == codigo).map(|(_, d)| d.as_str())
}

/// Minúsculas e sem acento, para a busca.
pub fn simples(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Até `max` itens que têm todas as palavras da busca no código ou na descrição.
pub fn buscar(n: &str, q: &str, max: usize) -> Vec<&'static (String, String)> {
    let q = simples(q);
    let palavras: Vec<&str> = q.split_whitespace().collect();
    let Some(t) = itens(n) else { return vec![] };
    t.itens
        .iter()
        .filter(|(c, d)| {
            let alvo = format!("{c} {}", simples(d));
            palavras.iter().all(|p| alvo.contains(p))
        })
        .take(max)
        .collect()
}
