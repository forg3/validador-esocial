//! Entrada de arquivos: planilha de colaboradores e retornos de totalização do governo.
use crate::banco::{Colaborador, Retorno, centavos, novo_id};
use crate::documento::{cpf_valido, digitos};
use crate::tabelas::simples;
use roxmltree::Document;

pub const MODELO_CSV: &str = "\u{feff}nome;cpf;matricula;cargo;cbo;data_admissao;setor\r\n";

/// Planilha salva pelo Excel brasileiro costuma vir em Windows-1252; "Texto Unicode" vem em UTF-16.
pub fn texto(b: &[u8]) -> String {
    let utf16 = |f: fn([u8; 2]) -> u16| {
        let u: Vec<u16> = b[2..].as_chunks::<2>().0.iter().map(|c| f(*c)).collect();
        String::from_utf16_lossy(&u)
    };
    let t = match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) if b.starts_with(&[0xFF, 0xFE]) => utf16(u16::from_le_bytes),
        Err(_) if b.starts_with(&[0xFE, 0xFF]) => utf16(u16::from_be_bytes),
        Err(_) => b.iter().map(|c| *c as char).collect(),
    };
    t.trim_start_matches('\u{feff}').to_string()
}

/// Maior texto aceito num campo de colaborador.
pub const MAX_TEXTO: usize = 200;

const COLUNAS: [(&str, &[&str]); 7] = [
    ("nome", &["nome", "nomecompleto", "trabalhador", "colaborador", "funcionario", "nomedotrabalhador"]),
    ("cpf", &["cpf", "cpftrab"]),
    ("matricula", &["matricula", "matriculaesocial", "registro"]),
    ("cargo", &["cargo", "funcao"]),
    ("cbo", &["cbo", "codigocbo"]),
    ("admissao", &["dataadmissao", "datadeadmissao", "admissao", "dtadm"]),
    ("setor", &["setor", "departamento"]),
];

/// Colaboradores aceitos e, linha a linha, o motivo de cada recusa.
pub fn colaboradores(b: &[u8]) -> Result<(Vec<Colaborador>, Vec<String>), String> {
    let t = texto(b);
    let cab = t.lines().next().unwrap_or_default();
    let sep = (*b";,\t").into_iter().max_by_key(|s| cab.bytes().filter(|c| c == s).count()).unwrap_or(b';');
    let mut l = csv::ReaderBuilder::new().delimiter(sep).flexible(true).trim(csv::Trim::All).from_reader(t.as_bytes());
    let cab = l.headers().map_err(|e| format!("planilha ilegível: {e}"))?.clone();
    let chave = |s: &str| simples(s).chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let onde: Vec<Option<usize>> =
        COLUNAS.iter().map(|(_, nomes)| cab.iter().position(|c| nomes.contains(&chave(c).as_str()))).collect();
    if onde[0].is_none() || onde[1].is_none() {
        return Err("a primeira linha precisa ter os títulos das colunas, com pelo menos \"nome\" e \"cpf\"".into());
    }
    let (mut ok, mut erros) = (Vec::<Colaborador>::new(), vec![]);
    let mut vistos = std::collections::HashSet::new();
    for r in l.records() {
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                erros.push(format!("linha ilegível: {e}"));
                continue;
            }
        };
        if r.iter().all(str::is_empty) {
            continue;
        }
        let n = r.position().map_or(0, |p| p.line());
        let v = |i: usize| onde[i].and_then(|c| r.get(c)).unwrap_or_default().to_string();
        // O Excel apaga os zeros da esquerda.
        let cpf = format!("{:0>11}", digitos(&v(1)));
        if v(0).is_empty() || !cpf_valido(&cpf) {
            erros.push(format!("linha {n}: {}", if v(0).is_empty() { "sem nome".into() } else { format!("CPF \"{}\" inválido", v(1)) }));
            continue;
        }
        let Some(data_admissao) = data(&v(5)) else {
            erros.push(format!("linha {n}: data de admissão \"{}\" inválida", v(5)));
            continue;
        };
        if !vistos.insert(cpf.clone()) {
            erros.push(format!("linha {n}: CPF {} repetido na planilha; valeu a primeira linha", v(1)));
            continue;
        }
        if r.iter().any(|x| x.chars().count() > MAX_TEXTO) {
            erros.push(format!("linha {n}: campo com mais de {MAX_TEXTO} letras"));
            continue;
        }
        ok.push(Colaborador {
            nome: v(0),
            cpf,
            matricula: v(2),
            cargo: v(3),
            cbo: digitos(&v(4)),
            data_admissao,
            setor: v(6),
            ..Default::default()
        });
    }
    Ok((ok, erros))
}

/// Data em AAAA-MM-DD; vazia continua vazia.
pub fn data(s: &str) -> Option<String> {
    if s.trim().is_empty() {
        return Some(String::new());
    }
    ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y"]
        .iter()
        .find_map(|f| chrono::NaiveDate::parse_from_str(s.trim(), f).ok())
        .filter(|d| (1900..2200).contains(&chrono::Datelike::year(d)))
        .map(|d| d.to_string())
}

pub const TOTALIZADORES: [(&str, &str); 8] = [
    ("evtBasesTrab", "S-5001 Contribuições sociais por trabalhador"),
    ("evtIrrfBenef", "S-5002 Imposto de renda por trabalhador"),
    ("evtBasesFGTS", "S-5003 FGTS por trabalhador"),
    ("evtCS", "S-5011 Contribuições sociais do empregador"),
    ("evtIrrf", "S-5012 Imposto de renda do empregador"),
    ("evtFGTS", "S-5013 FGTS do empregador"),
    ("evtTribProcTrab", "S-5501 Tributos de processo trabalhista"),
    ("evtFGTSProcTrab", "S-5503 FGTS de processo trabalhista"),
];

pub fn nome_totalizador(tipo: &str) -> &str {
    TOTALIZADORES.iter().find(|t| t.0 == tipo).map_or(tipo, |t| t.1)
}

/// Lê os totalizadores do arquivo. Soma cada campo `vr*` separadamente: somar campos diferentes não diz nada.
pub fn retornos(b: &[u8]) -> Result<Vec<Retorno>, String> {
    let t = texto(b);
    let d = Document::parse(&t).map_err(|e| format!("XML malformado: {e}"))?;
    let mut lista = vec![];
    for e in d.descendants().filter(|n| TOTALIZADORES.iter().any(|t| t.0 == n.tag_name().name())) {
        let campo = |nomes: &[&str]| {
            let n = e.descendants().find(|n| nomes.contains(&n.tag_name().name()));
            n.and_then(|n| n.text()).unwrap_or_default().trim().to_string()
        };
        let mut r = Retorno {
            id: novo_id("ret"),
            tipo: e.tag_name().name().into(),
            per_apur: campo(&["perApur"]),
            cpf: digitos(&campo(&["cpfTrab", "cpfBenef"])),
            matricula: campo(&["matricula"]),
            recibo: campo(&["nrRecArqBase"]),
            ..Default::default()
        };
        for n in e.descendants().filter(|n| n.is_element() && n.tag_name().name().starts_with("vr")) {
            if let Some(c) = n.text().and_then(centavos) {
                *r.valores.entry(n.tag_name().name().into()).or_default() += c;
            }
        }
        lista.push(r);
    }
    if lista.is_empty() {
        return Err("o arquivo não traz nenhum totalizador (S-5001 a S-5013, S-5501 ou S-5503)".into());
    }
    Ok(lista)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn planilhas() {
        let (c, e) = colaboradores("NOME,CPF,Data de Admissão\nAna,11144477735,05/03/2024\nBia,123,\n,11144477735,\nCaio,1144477735,".as_bytes()).unwrap();
        assert_eq!((c.len(), e.len()), (1, 3), "{e:?}");
        assert_eq!(c[0].data_admissao, "2024-03-05");
        assert!(e[0].contains("linha 3"));
        assert!(colaboradores(b"a;b\n1;2").is_err());
        assert_eq!(colaboradores("nome;cpf\nZé;191".as_bytes()).unwrap().0[0].cpf, "00000000191");
        let (c, e) = colaboradores("nome;cpf\nAna;11144477735\nBia;111.444.777-35".as_bytes()).unwrap();
        assert!(c.len() == 1 && c[0].nome == "Ana" && e[0].contains("repetido"), "{e:?}");
        let u: Vec<u8> = "\u{feff}nome\tcpf\nZé\t191".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(colaboradores(&u).unwrap().0[0].nome, "Zé");
    }

    #[test]
    fn totalizadores_por_campo_e_com_sinal() {
        let x = "<e><evtBasesFGTS Id='1'><perApur>2026-10</perApur><cpfTrab>11144477735</cpfTrab>\
                 <a><vrFGTS>10.00</vrFGTS></a><a><vrFGTS>-2.50</vrFGTS><vrBase>100.00</vrBase></a></evtBasesFGTS></e>";
        let r = &retornos(x.as_bytes()).unwrap()[0];
        assert_eq!((r.valores["vrFGTS"], r.valores["vrBase"]), (750, 10000));
        assert!(nome_totalizador(&r.tipo).starts_with("S-5003"));
        assert!(retornos(b"<a/>").is_err());
    }

    #[test]
    fn nomes_iguais_aos_xsd_oficiais() {
        for (tag, nome) in TOTALIZADORES {
            let f = crate::xml::XSD.get_file(format!("{tag}.xsd")).unwrap().contents_utf8().unwrap();
            assert!(f.contains(&format!("<xs:documentation>{} - ", &nome[..6])), "{tag} não é {nome}");
        }
    }
}
