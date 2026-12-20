//! Leitura, C14N e validação por XSD, com o libxml2 embutido no binário.
use chrono::NaiveDate;
use include_dir::{Dir, include_dir};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::{Mutex, Once, OnceLock};

pub static XSD: Dir = include_dir!("$CARGO_MANIFEST_DIR/ativos/xsd");

#[repr(C)]
struct Arquivo {
    nome: *const c_char,
    dados: *const c_char,
    tam: usize,
}
type Aviso = extern "C" fn(*mut c_void, c_int, *const c_char);

unsafe extern "C" {
    fn ve_iniciar();
    fn ve_esquema(principal: *const c_char, lista: *const Arquivo, n: usize, cb: Aviso, ud: *mut c_void) -> *mut c_void;
    fn ve_validar(e: *mut c_void, xml: *const c_char, tam: c_int, cb: Aviso, ud: *mut c_void) -> c_int;
    fn ve_c14n(xml: *const c_char, tam: c_int, assinado: c_int, out: *mut *mut u8, cb: Aviso, ud: *mut c_void) -> c_int;
    fn ve_livre(p: *mut u8);
}

type Avisos = Vec<(i32, String)>;

extern "C" fn anotar(ud: *mut c_void, linha: c_int, msg: *const c_char) {
    // SAFETY: `ud` é o &mut Avisos passado em cada chamada abaixo e `msg` é uma string C do libxml2.
    unsafe { (*ud.cast::<Avisos>()).push((linha, CStr::from_ptr(msg).to_string_lossy().trim().to_string())) }
}

/// Prepara a biblioteca antes de qualquer outra linha de execução usá-la.
pub fn iniciar() {
    static I: Once = Once::new();
    // SAFETY: chamado uma vez, antes de qualquer outra função do libxml2.
    I.call_once(|| unsafe { ve_iniciar() });
}

fn tamanho(xml: &str) -> Result<c_int, String> {
    c_int::try_from(xml.len()).map_err(|_| "XML grande demais".into())
}

/// C14N 1.0 do documento. Com `sem_assinatura`, o `<Signature>` da raiz sai antes.
pub fn c14n(xml: &str, sem_assinatura: bool) -> Result<Vec<u8>, String> {
    iniciar();
    let mut av: Avisos = vec![];
    let mut p = std::ptr::null_mut();
    // SAFETY: ponteiro e tamanho vêm do mesmo &str; `p` só é lido com o tamanho devolvido e liberado em seguida.
    unsafe {
        let n = ve_c14n(xml.as_ptr().cast(), tamanho(xml)?, sem_assinatura.into(), &mut p, anotar, (&raw mut av).cast());
        if n < 0 || p.is_null() {
            return Err(format!("XML malformado: {}", primeiro(&av)));
        }
        let v = std::slice::from_raw_parts(p, n as usize).to_vec();
        ve_livre(p);
        Ok(v)
    }
}

fn primeiro(av: &Avisos) -> String {
    av.first().map_or("conteúdo ilegível".into(), |(l, m)| format!("linha {l}: {m}"))
}

struct Esquema(*mut c_void);
// SAFETY: depois de compilado, o xmlSchema é só leitura; cada validação cria o próprio contexto.
unsafe impl Send for Esquema {}
unsafe impl Sync for Esquema {}

/// Nome do XSD que vale na data. Arquivo `evtX-AAAA-MM-DD.xsd` substitui `evtX.xsd` a partir do dia do nome.
pub fn nome_xsd(tag: &str, dia: NaiveDate) -> Option<String> {
    let dia = dia.format("%Y-%m-%d").to_string();
    XSD.files()
        .filter_map(|f| f.path().file_stem()?.to_str())
        .filter(|n| *n == tag || n.strip_prefix(tag).and_then(|r| r.strip_prefix('-')).is_some_and(|d| *d <= *dia))
        .max()
        .map(|n| format!("{n}.xsd"))
}

fn esquema(nome: &str) -> Result<&'static Esquema, String> {
    static C: OnceLock<Mutex<HashMap<String, &'static Esquema>>> = OnceLock::new();
    let mut c = C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = c.get(nome) {
        return Ok(e);
    }
    iniciar();
    let nomes: Vec<(CString, &[u8])> = XSD
        .files()
        .filter_map(|f| Some((CString::new(f.path().to_str()?).ok()?, f.contents())))
        .collect();
    let lista: Vec<Arquivo> =
        nomes.iter().map(|(n, d)| Arquivo { nome: n.as_ptr(), dados: d.as_ptr().cast(), tam: d.len() }).collect();
    let principal = CString::new(nome).map_err(|e| e.to_string())?;
    let mut av: Avisos = vec![];
    // SAFETY: `lista` e os textos que ela aponta vivem até o fim da chamada.
    let p = unsafe { ve_esquema(principal.as_ptr(), lista.as_ptr(), lista.len(), anotar, (&raw mut av).cast()) };
    if p.is_null() {
        return Err(format!("não foi possível compilar {nome}: {}", primeiro(&av)));
    }
    // Fica na memória até o programa fechar: são no máximo um por tipo de evento.
    let e: &'static Esquema = Box::leak(Box::new(Esquema(p)));
    c.insert(nome.into(), e);
    Ok(e)
}

const ASSINATURA_DE_PROVA: &str = concat!(
    r#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo>"#,
    r#"<CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/>"#,
    r#"<SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"/><Reference URI=""><Transforms>"#,
    r#"<Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"/></Transforms>"#,
    r#"<DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"/><DigestValue>MA==</DigestValue>"#,
    r#"</Reference></SignedInfo><SignatureValue>MA==</SignatureValue></Signature>"#
);

/// Valida pelo XSD oficial da `tag` (ex.: `evtCAT`) vigente no `dia`. O erro traz a lista do que corrigir.
pub fn validar_xsd(xml: &str, tag: &str, dia: NaiveDate) -> Result<(), Vec<String>> {
    let um = |m: String| vec![m];
    let nome = nome_xsd(tag, dia).ok_or_else(|| um(format!("não há leiaute oficial para <{tag}>")))?;
    let e = esquema(&nome).map_err(um)?;
    // O XSD exige a assinatura, que ainda não existe na hora de conferir o rascunho.
    let com_prova = match xml.rfind("</eSocial>") {
        Some(i) if !xml.contains("<Signature") => format!("{}{ASSINATURA_DE_PROVA}{}", &xml[..i], &xml[i..]),
        _ => xml.to_string(),
    };
    let mut av: Avisos = vec![];
    // SAFETY: `e` vive para sempre; ponteiro e tamanho vêm da mesma String.
    let r = unsafe {
        ve_validar(e.0, com_prova.as_ptr().cast(), tamanho(&com_prova).map_err(um)?, anotar, (&raw mut av).cast())
    };
    match r {
        0 => Ok(()),
        -1 => Err(um(format!("XML malformado: {}", primeiro(&av)))),
        _ => {
            let mut v: Vec<String> = vec![];
            for (_, m) in &av {
                let t = traduzir(m);
                if !t.is_empty() && !v.contains(&t) {
                    v.push(t);
                }
            }
            if v.is_empty() {
                v.push("reprovado pelo XSD oficial".into());
            }
            Err(v)
        }
    }
}

fn sem_ns(s: &str) -> String {
    let mut out = String::new();
    let mut r = s;
    while let Some(i) = r.find('{') {
        let Some(f) = r[i..].find('}') else { break };
        out += &r[..i];
        r = &r[i + f + 1..];
    }
    out + r
}

/// Troca a mensagem do libxml2 por uma frase em português. Vazio = repetição que não ajuda.
fn traduzir(m: &str) -> String {
    let entre = |s: &str, a: &str, b: &str| -> Option<String> {
        let i = s.find(a)? + a.len();
        Some(s[i..i + s[i..].find(b)?].trim().to_string())
    };
    // O valor digitado pode ter chaves; só tira o endereço do esquema.
    let m = if m.contains("{http") { sem_ns(m) } else { m.to_string() };
    let campo = match (entre(&m, "Element '", "'"), entre(&m, "attribute '", "'")) {
        (Some(e), Some(a)) => format!("{e}, atributo {a}"),
        (Some(e), None) => e,
        _ => return m,
    };
    let esperado = entre(&m, "Expected is one of (", ")").or_else(|| entre(&m, "Expected is (", ")"));
    let valor = entre(&m, "The value '", "'").unwrap_or_default();
    if m.contains("Missing child element") {
        format!("{campo}: falta preencher {}", esperado.unwrap_or_default())
    } else if m.contains("is required but missing") {
        format!("{campo}: obrigatório")
    } else if m.contains("This element is not expected") {
        match esperado {
            Some(x) => format!("{campo}: fora do lugar ou falta antes dele: {x}"),
            None => format!("{campo}: não é aceito aqui"),
        }
    } else if m.contains("No matching global") {
        format!("{campo}: não é a raiz de um evento deste tipo")
    } else if m.contains("[facet 'pattern']") || m.contains("[facet 'enumeration']") {
        if valor.is_empty() { format!("{campo}: falta preencher") } else { format!("{campo}: o valor \"{valor}\" não é aceito") }
    } else if m.contains("[facet 'minLength']") {
        format!("{campo}: texto curto demais ou vazio")
    } else if m.contains("[facet 'maxLength']") {
        format!("{campo}: texto longo demais (máximo {})", entre(&m, "maximum length of '", "'").unwrap_or_default())
    } else if m.contains("[facet 'length']") {
        format!("{campo}: quantidade de caracteres errada")
    } else if m.contains("[facet '") {
        format!("{campo}: o valor \"{valor}\" está fora do limite")
    } else if m.contains("is not a valid value of the") {
        match entre(&m, ": '", "' is not a valid") {
            Some(v) if v.is_empty() => format!("{campo}: falta preencher"),
            Some(v) => format!("{campo}: o valor \"{v}\" não é aceito"),
            None => String::new(),
        }
    } else {
        m
    }
}
