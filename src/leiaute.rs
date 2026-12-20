//! Lê os XSD oficiais e, a partir deles, monta a tela, escreve o XML e lê o XML de volta.
//! Nenhum campo de evento é escrito à mão: trocou o XSD, trocaram a tela e o XML.
use crate::tabelas;
use crate::xml::{XSD, nome_xsd};
use chrono::NaiveDate;
use roxmltree::{Document, Node};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};

/// Caminho do campo (`cat/atestado/emitente/nmEmit`, `cat/x[2]/y`, `z/@cpfDep`) e o valor.
/// Um grupo aberto na tela aparece com valor vazio.
pub type Campos = BTreeMap<String, String>;

#[derive(Debug, Clone)]
pub struct No {
    pub nome: String,
    pub atributo: bool,
    pub rotulo: String,
    pub ajuda: Vec<String>,
    pub min: u32,
    pub max: u32,
    /// Irmãos com o mesmo número são alternativas: só um pode ser informado.
    pub escolha: Option<usize>,
    pub tipo: Tipo,
}

#[derive(Debug, Clone)]
pub enum Tipo {
    Campo(Campo),
    Grupo(Vec<No>),
}

#[derive(Debug, Clone, Default)]
pub struct Campo {
    pub opcoes: Vec<(String, String)>,
    pub base: String,
    pub tabela: Option<String>,
}

#[derive(Debug)]
pub struct Leiaute {
    pub tag: String,
    pub namespace: String,
    pub nos: Vec<No>,
}

/// Preenchidos pelo programa; não aparecem na tela.
const DO_SISTEMA: [&str; 5] =
    ["ideEvento/tpAmb", "ideEvento/procEmi", "ideEvento/verProc", "ideEmpregador/tpInsc", "ideEmpregador/nrInsc"];

struct Leitor<'a> {
    docs: [&'a Document<'a>; 2],
    escolhas: usize,
}

fn filhos<'a>(n: Node<'a, 'a>, nome: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.has_tag_name(("http://www.w3.org/2001/XMLSchema", nome)))
}

fn textos(n: Node) -> Vec<String> {
    n.children()
        .filter(|c| c.tag_name().name() == "annotation")
        .flat_map(|a| a.children())
        .filter_map(|d| d.text())
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty() && !["REGRA:", "CHAVE_GRUPO", "CONDICAO_GRUPO: OC"].iter().any(|p| t.starts_with(p)))
        .map(|t| legivel(t.trim_start_matches("DESCRICAO_COMPLETA:")))
        .collect()
}

/// `{tpAcid}(./tpAcid) = [1]` vira `tpAcid = [1]`.
fn legivel(s: &str) -> String {
    let mut out = String::new();
    let mut r = s;
    while let Some(i) = r.find('{') {
        let Some(f) = r[i..].find('}').map(|f| i + f) else { break };
        out += &r[..i];
        out += &r[i + 1..f];
        r = &r[f + 1..];
        if r.starts_with('(')
            && let Some(p) = r.find(')')
        {
            r = &r[p + 1..];
        }
    }
    let t = out + r;
    match t.strip_prefix("CONDICAO_GRUPO:") {
        Some(c) => format!("Quando informar (O = obrigatório, OC = opcional, N = não informar): {}", c.trim()),
        None => t,
    }
}

impl<'a> Leitor<'a> {
    fn achar(&self, tag: &'static str, nome: &str) -> Option<Node<'a, 'a>> {
        let nome = nome.rsplit(':').next()?;
        self.docs.iter().find_map(|d| filhos(d.root_element(), tag).find(|n| n.attribute("name") == Some(nome)))
    }

    fn no(&mut self, n: Node<'a, 'a>, escolha: Option<usize>) -> Option<No> {
        let nome = n.attribute("name")?.to_string(); // sem nome só o ds:Signature
        let atributo = n.tag_name().name() == "attribute";
        let mut docs = textos(n);
        let complexo = filhos(n, "complexType").next().or_else(|| self.achar("complexType", n.attribute("type")?));
        let tipo = if let Some(c) = complexo {
            if docs.is_empty() {
                docs = textos(c);
            }
            let mut v = vec![];
            self.grupo(c, None, &mut v);
            Tipo::Grupo(v)
        } else {
            let mut campo = Campo::default();
            self.simples(n, &mut campo, &mut docs);
            Tipo::Campo(campo)
        };
        let vezes = |a: &str, p: u32| match n.attribute(a) {
            Some("unbounded") => u32::MAX,
            Some(x) => x.parse().unwrap_or(p),
            None => p,
        };
        let min = match (atributo, escolha) {
            (true, _) => u32::from(n.attribute("use") == Some("required")),
            (_, Some(_)) => 0,
            _ => vezes("minOccurs", 1),
        };
        let mut no = No { rotulo: nome.clone(), nome, atributo, ajuda: docs, min, max: vezes("maxOccurs", 1), escolha, tipo };
        if !no.ajuda.is_empty() {
            let d = no.ajuda.remove(0);
            match d.find(". ") {
                Some(i) if d.chars().count() > 110 => {
                    no.rotulo = d[..i].into();
                    no.ajuda.insert(0, d[i + 2..].into());
                }
                _ => no.rotulo = d.trim_end_matches('.').into(),
            }
            if let Some(r) = ["Preencher com o ", "Preencher com a ", "Informar o ", "Informar a "].iter().find_map(|p| no.rotulo.strip_prefix(p)) {
                let mut c = r.chars();
                no.rotulo = c.next().map_or(String::new(), |x| x.to_uppercase().chain(c).collect());
            }
        }
        if let Tipo::Campo(c) = &mut no.tipo {
            c.tabela = tabela_do_campo(&no.nome, &no.ajuda, &no.rotulo);
        }
        Some(no)
    }

    fn grupo(&mut self, n: Node<'a, 'a>, escolha: Option<usize>, v: &mut Vec<No>) {
        for c in n.children().filter(Node::is_element) {
            match c.tag_name().name() {
                "element" | "attribute" => v.extend(self.no(c, escolha)),
                "sequence" | "complexContent" => self.grupo(c, escolha, v),
                "choice" => {
                    self.escolhas += 1;
                    let e = self.escolhas;
                    self.grupo(c, Some(e), v);
                }
                "extension" => {
                    if let Some(b) = c.attribute("base").and_then(|b| self.achar("complexType", b)) {
                        self.grupo(b, escolha, v);
                    }
                    self.grupo(c, escolha, v);
                }
                _ => {}
            }
        }
    }

    /// Segue a cadeia `type` → `simpleType` → `restriction base` juntando documentação e opções.
    fn simples(&self, n: Node<'a, 'a>, campo: &mut Campo, docs: &mut Vec<String>) {
        let st = filhos(n, "simpleType").next().or_else(|| {
            campo.base = n.attribute("type").unwrap_or_default().into();
            self.achar("simpleType", n.attribute("type")?)
        });
        let Some(st) = st else { return };
        if n.tag_name().name() != "simpleType" || docs.is_empty() {
            docs.extend(textos(st));
        }
        let Some(r) = filhos(st, "restriction").next() else { return };
        if campo.opcoes.is_empty() {
            campo.opcoes = filhos(r, "enumeration")
                .map(|e| (e.attribute("value").unwrap_or_default().into(), textos(e).join(" ")))
                .collect();
        }
        let base = r.attribute("base").unwrap_or_default();
        campo.base = base.into();
        if let Some(pai) = self.achar("simpleType", base) {
            if docs.is_empty() {
                docs.extend(textos(pai));
            }
            self.restricao(pai, campo);
        }
    }

    fn restricao(&self, st: Node<'a, 'a>, campo: &mut Campo) {
        let Some(r) = filhos(st, "restriction").next() else { return };
        if campo.opcoes.is_empty() {
            campo.opcoes = filhos(r, "enumeration")
                .map(|e| (e.attribute("value").unwrap_or_default().into(), textos(e).join(" ")))
                .collect();
        }
        campo.base = r.attribute("base").unwrap_or_default().into();
        if let Some(pai) = self.achar("simpleType", r.attribute("base").unwrap_or_default()) {
            self.restricao(pai, campo);
        }
    }
}

fn tabela_do_campo(nome: &str, ajuda: &[String], rotulo: &str) -> Option<String> {
    if nome.to_lowercase().contains("cbo") {
        return Some("CBO".into());
    }
    let t = ajuda.iter().map(String::as_str).chain([rotulo]).find_map(|a| {
        let i = a.find("Tabela ")? + 7;
        let n = a.get(i..i + 2)?;
        tabelas::itens(n).is_some().then(|| n.to_string())
    })?;
    // Só quando o próprio campo é o código da tabela, não quando a regra apenas a cita.
    ajuda
        .iter()
        .map(String::as_str)
        .chain([rotulo])
        .any(|a| a.contains(&format!("existente na Tabela {t}")) || a.contains(&format!("conforme Tabela {t}")))
        .then_some(t)
}

fn ler_arquivo(nome: &str) -> Option<&'static str> {
    Some(XSD.get_file(nome)?.contents_utf8()?.trim_start_matches('\u{feff}'))
}

/// Leiaute da `tag` (ex.: `evtCAT`) vigente no dia.
pub fn obter(tag: &str, dia: NaiveDate) -> Option<&'static Leiaute> {
    static C: OnceLock<Mutex<HashMap<String, &'static Leiaute>>> = OnceLock::new();
    let nome = nome_xsd(tag, dia)?;
    let mut c = C.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = c.get(&nome) {
        return Some(l);
    }
    let evento = Document::parse(ler_arquivo(&nome)?).ok()?;
    let tipos = Document::parse(ler_arquivo("tipos.xsd")?).ok()?;
    let raiz = filhos(evento.root_element(), "element").next()?;
    let seq = filhos(filhos(raiz, "complexType").next()?, "sequence").next()?;
    let alvo = filhos(seq, "element").find(|e| e.attribute("name") == Some(tag))?;
    let mut l = Leitor { docs: [&evento, &tipos], escolhas: 0 };
    let Tipo::Grupo(mut nos) = l.no(alvo, None)?.tipo else { return None };
    nos.retain(|n| !(n.atributo && n.nome == "Id"));
    let namespace = evento.root_element().attribute("targetNamespace")?.to_string();
    let l: &'static Leiaute = Box::leak(Box::new(Leiaute { tag: tag.into(), namespace, nos }));
    c.insert(nome, l);
    Some(l)
}

pub fn escapar(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            '\n' | '\r' | '\t' => o.push(' '),
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    o
}

/// Números das repetições de `prefixo[N]` presentes nos campos.
fn indices(campos: &Campos, prefixo: &str) -> BTreeSet<u64> {
    let p = format!("{prefixo}[");
    campos
        .range(p.clone()..)
        .take_while(|(k, _)| k.starts_with(&p))
        .filter_map(|(k, _)| k[p.len()..].split(']').next()?.parse().ok())
        .collect()
}

fn tem(campos: &Campos, caminho: &str) -> bool {
    campos.contains_key(caminho)
        || ["/", "["].iter().any(|s| {
            let p = format!("{caminho}{s}");
            campos.range(p.clone()..).next().is_some_and(|(k, _)| k.starts_with(&p))
        })
}

fn junta(base: &str, no: &No) -> String {
    let n = if no.atributo { format!("@{}", no.nome) } else { no.nome.clone() };
    if base.is_empty() { n } else { format!("{base}/{n}") }
}

fn instancias(no: &No, caminho: &str, campos: &Campos) -> Vec<String> {
    if no.max > 1 {
        indices(campos, caminho).into_iter().map(|i| format!("{caminho}[{i}]")).collect()
    } else if tem(campos, caminho) {
        vec![caminho.into()]
    } else {
        vec![]
    }
}

impl Leiaute {
    /// Escreve o evento na ordem do XSD. Campo vazio não sai; nada é inventado no lugar dele.
    pub fn montar(&self, id: &str, campos: &Campos) -> String {
        let mut o = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<eSocial xmlns=\"{}\"><{} Id=\"{}\">",
            self.namespace,
            self.tag,
            escapar(id)
        );
        Self::escrever(&self.nos, "", campos, &mut o);
        o + &format!("</{}></eSocial>", self.tag)
    }

    fn escrever(nos: &[No], base: &str, campos: &Campos, o: &mut String) {
        for no in nos.iter().filter(|n| !n.atributo) {
            for c in instancias(no, &junta(base, no), campos) {
                match &no.tipo {
                    Tipo::Campo(_) => {
                        let v = campos.get(&c).map_or("", |v| v.trim());
                        if !v.is_empty() {
                            *o += &format!("<{0}>{1}</{0}>", no.nome, escapar(v));
                        }
                    }
                    Tipo::Grupo(f) => {
                        let mut dentro = String::new();
                        Self::escrever(f, &c, campos, &mut dentro);
                        let mut atr = String::new();
                        for a in f.iter().filter(|a| a.atributo) {
                            if let Some(v) = campos.get(&junta(&c, a)).map(|v| v.trim()).filter(|v| !v.is_empty()) {
                                atr += &format!(" {}=\"{}\"", a.nome, escapar(v));
                            }
                        }
                        *o += &format!("<{0}{atr}>{dentro}</{0}>", no.nome);
                    }
                }
            }
        }
    }

    /// Lê um evento pronto para os campos da tela. Erro se houver algo que o leiaute não conhece.
    pub fn ler(&self, xml: &str) -> Result<Campos, String> {
        let d = Document::parse(xml.trim_start_matches('\u{feff}')).map_err(|e| format!("XML malformado: {e}"))?;
        let alvo = d
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == self.tag)
            .ok_or_else(|| format!("o XML não tem <{}>", self.tag))?;
        self.ler_elemento(alvo)
    }

    pub fn ler_elemento(&self, evento: Node) -> Result<Campos, String> {
        let mut c = Campos::new();
        Self::ler_nos(&self.nos, evento, "", &mut c)?;
        Ok(c)
    }

    fn ler_nos(nos: &[No], pai: Node, base: &str, c: &mut Campos) -> Result<(), String> {
        for a in pai.attributes().filter(|a| a.name() != "Id") {
            let no = nos.iter().find(|n| n.atributo && n.nome == a.name());
            let no = no.ok_or_else(|| format!("atributo {} não existe no leiaute atual", a.name()))?;
            c.insert(junta(base, no), a.value().into());
        }
        let mut n_de: HashMap<&str, u64> = HashMap::new();
        for f in pai.children().filter(Node::is_element) {
            let nome = f.tag_name().name();
            let no = nos.iter().find(|n| !n.atributo && n.nome == nome);
            let no = no.ok_or_else(|| format!("campo <{nome}> não existe no leiaute atual"))?;
            let i = n_de.entry(&no.nome).or_default();
            *i += 1;
            let cam = if no.max > 1 { format!("{}[{i}]", junta(base, no)) } else { junta(base, no) };
            match &no.tipo {
                Tipo::Campo(_) => {
                    c.insert(cam, f.text().unwrap_or_default().trim().into());
                }
                Tipo::Grupo(g) => {
                    c.insert(cam.clone(), String::new());
                    Self::ler_nos(g, f, &cam, c)?;
                }
            }
        }
        Ok(())
    }

    /// Campos obrigatórios em branco dentro dos grupos presentes: (caminho, rótulo).
    pub fn faltando(&self, campos: &Campos) -> Vec<(String, String)> {
        fn ir(nos: &[No], base: &str, campos: &Campos, v: &mut Vec<(String, String)>) {
            for no in nos {
                let cam = junta(base, no);
                if DO_SISTEMA.contains(&cam.as_str()) {
                    continue;
                }
                let mut inst = instancias(no, &cam, campos);
                if inst.is_empty() && no.min > 0 {
                    inst.push(if no.max > 1 { format!("{cam}[1]") } else { cam });
                }
                for c in inst {
                    match &no.tipo {
                        Tipo::Grupo(g) => ir(g, &c, campos, v),
                        Tipo::Campo(_) if no.min > 0 && campos.get(&c).is_none_or(|x| x.trim().is_empty()) => {
                            v.push((c, no.rotulo.clone()));
                        }
                        Tipo::Campo(_) => {}
                    }
                }
            }
        }
        let mut v = vec![];
        ir(&self.nos, "", campos, &mut v);
        v
    }

    /// Tela: a árvore com os valores de agora.
    pub fn tela(&self, campos: &Campos) -> Vec<Quadro> {
        quadros(&self.nos, "", campos)
    }

    /// Um pedaço da tela, para os botões "Incluir". `caminho` traz os índices dos pais.
    pub fn parte(&self, caminho: &str, indice: u64) -> Option<(Quadro, Item)> {
        let mut nos = &self.nos;
        let mut base = String::new();
        let mut partes = caminho.split('/').peekable();
        while let Some(p) = partes.next() {
            let nome = p.split('[').next()?;
            let no = nos.iter().find(|n| n.nome == nome && !n.atributo)?;
            let cam = junta(&base, no);
            if partes.peek().is_none() {
                let cam = if no.max > 1 { format!("{cam}[{indice}]") } else { cam };
                return Some((quadro(no, cam.clone(), vec![]), item(no, cam, &Campos::new())));
            }
            base = match p.split_once('[') {
                Some((_, i)) => format!("{cam}[{}]", i.trim_end_matches(']').parse::<u64>().ok()?),
                None => cam,
            };
            let Tipo::Grupo(g) = &no.tipo else { return None };
            nos = g;
        }
        None
    }

    /// Percorre os campos preenchidos: (nó, caminho, valor).
    pub fn preenchidos<'c>(&'c self, campos: &'c Campos) -> Vec<(&'c No, String, &'c str)> {
        fn ir<'c>(nos: &'c [No], base: &str, campos: &'c Campos, v: &mut Vec<(&'c No, String, &'c str)>) {
            for no in nos {
                for c in instancias(no, &junta(base, no), campos) {
                    match &no.tipo {
                        Tipo::Campo(_) => {
                            if let Some(x) = campos.get(&c).filter(|x| !x.trim().is_empty()) {
                                v.push((no, c, x.trim()));
                            }
                        }
                        Tipo::Grupo(g) => ir(g, &c, campos, v),
                    }
                }
            }
        }
        let mut v = vec![];
        ir(&self.nos, "", campos, &mut v);
        v
    }
}

#[derive(Debug, Serialize)]
pub struct Quadro {
    pub nome: String,
    pub caminho: String,
    pub rotulo: String,
    pub ajuda: Vec<String>,
    pub obrigatorio: bool,
    pub repete: bool,
    pub escolha: bool,
    pub grupo: bool,
    pub tipo: &'static str,
    pub opcoes: Vec<(String, String)>,
    pub tabela: Option<String>,
    pub itens: Vec<Item>,
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub caminho: String,
    pub valor: String,
    pub filhos: Vec<Quadro>,
    /// Dados do próprio nó, para desenhar o item sozinho.
    pub grupo: bool,
    pub removivel: bool,
}

fn item(no: &No, caminho: String, campos: &Campos) -> Item {
    let filhos = match &no.tipo {
        Tipo::Grupo(g) => quadros(g, &caminho, campos),
        Tipo::Campo(_) => vec![],
    };
    Item {
        valor: campos.get(&caminho).cloned().unwrap_or_default(),
        grupo: matches!(no.tipo, Tipo::Grupo(_)),
        removivel: no.min == 0 || no.max > 1,
        filhos,
        caminho,
    }
}

fn quadro(no: &No, caminho: String, itens: Vec<Item>) -> Quadro {
    let (opcoes, tabela, tipo) = match &no.tipo {
        Tipo::Campo(c) => (c.opcoes.clone(), c.tabela.clone(), if c.base == "xs:date" { "date" } else { "text" }),
        Tipo::Grupo(_) => (vec![], None, ""),
    };
    Quadro {
        nome: no.nome.clone(),
        rotulo: no.rotulo.clone(),
        ajuda: no.ajuda.clone(),
        obrigatorio: no.min > 0,
        repete: no.max > 1,
        escolha: no.escolha.is_some(),
        grupo: matches!(no.tipo, Tipo::Grupo(_)),
        tipo,
        opcoes,
        tabela,
        itens,
        caminho,
    }
}

fn quadros(nos: &[No], base: &str, campos: &Campos) -> Vec<Quadro> {
    let mut v = vec![];
    for no in nos {
        let caminho = junta(base, no);
        if DO_SISTEMA.contains(&caminho.as_str()) {
            continue;
        }
        let grupo = matches!(no.tipo, Tipo::Grupo(_));
        let mut inst = instancias(no, &caminho, campos);
        if inst.is_empty() && (no.min > 0 || (!grupo && no.max == 1)) {
            inst.push(if no.max > 1 { format!("{caminho}[1]") } else { caminho.clone() });
        }
        let itens: Vec<Item> = inst.into_iter().map(|c| item(no, c, campos)).collect();
        if grupo && no.min > 0 && itens.iter().all(|i| i.filhos.is_empty()) {
            continue; // ideEmpregador: tudo é do sistema
        }
        v.push(quadro(no, caminho, itens));
    }
    v
}

/// Tira a máscara do que a pessoa digitou, conforme o campo.
pub fn normalizar(l: &Leiaute, campos: &mut Campos) {
    let achados: Vec<(String, String)> = l
        .preenchidos(campos)
        .into_iter()
        .filter_map(|(no, c, v)| {
            let n = no.nome.as_str();
            let Tipo::Campo(campo) = &no.tipo else { return None };
            let novo = if n.starts_with("cpf") || n.starts_with("cnpj") || n == "nrInsc" || n == "cep" {
                crate::documento::limpar(v)
            } else if n.starts_with("hr") && v.len() == 5 && v.as_bytes()[2] == b':' {
                v.replace(':', "")
            } else if campo.base == "xs:decimal" && v.contains(',') {
                v.replace('.', "").replace(',', ".")
            } else {
                v.to_string()
            };
            Some((c, novo))
        })
        .collect();
    campos.extend(achados);
}
