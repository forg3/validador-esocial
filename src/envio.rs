//! O caminho do evento: gravar, validar, assinar, transmitir e buscar o recibo.
use crate::banco::{Banco, Config, Evento};
use crate::certificado::{self, Certificado};
use crate::governo::{self, ParaEnviar};
use crate::http::Falha;
use crate::leiaute::{self, Campos, Leiaute};
use crate::{assinatura, catalogo, documento, regras, xml};
use chrono::Local;
use roxmltree::Document;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const VER_PROC: &str = concat!("ve-", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Serialize)]
pub struct Problema {
    pub texto: String,
    /// Campo da tela, quando dá para apontar.
    pub caminho: String,
}

impl From<String> for Problema {
    fn from(texto: String) -> Self {
        Problema { texto, caminho: String::new() }
    }
}

pub fn textos(p: &[Problema]) -> String {
    p.iter().map(|x| x.texto.as_str()).collect::<Vec<_>>().join("; ")
}

fn banco(e: rusqlite::Error) -> String {
    format!("falha no banco de dados: {e}")
}

pub fn leiaute_de(ev: &catalogo::Evento) -> Result<&'static Leiaute, String> {
    leiaute::obter(ev.tag, Local::now().date_naive()).ok_or_else(|| format!("leiaute do {} não encontrado", ev.codigo))
}

fn conferir(l: &Leiaute, campos: &Campos, x: &str) -> Vec<Problema> {
    let hoje = Local::now().date_naive();
    let mut p: Vec<Problema> = l
        .faltando(campos)
        .into_iter()
        .map(|(c, r)| Problema { texto: format!("{}: preencha ({r})", c.rsplit('/').next().unwrap_or(&c)), caminho: c })
        .collect();
    if p.is_empty()
        && let Err(e) = xml::validar_xsd(x, &l.tag, hoje)
    {
        p.extend(e.into_iter().map(Problema::from));
    }
    p.extend(regras::conferir(l, campos, hoje).into_iter().map(Problema::from));
    p
}

/// Monta e confere o evento. Só entra na fila o que passa no XSD oficial e nas regras. `id` corrige um da fila.
pub fn gravar(b: &Banco, ev: &catalogo::Evento, campos: &mut Campos, id: Option<&str>) -> Result<String, Vec<Problema>> {
    let um = |e: String| vec![Problema::from(e)];
    let cfg = b.config().map_err(|e| um(banco(e)))?;
    let Some((tp, nr)) = documento::empregador(&cfg.cnpj) else {
        return Err(um("cadastre a empresa antes, em Empresa e Certificado".into()));
    };
    let l = leiaute_de(ev).map_err(um)?;
    for (k, v) in [
        ("ideEvento/tpAmb", cfg.ambiente.to_string()),
        ("ideEvento/procEmi", "1".into()),
        ("ideEvento/verProc", VER_PROC.into()),
        ("ideEmpregador/tpInsc", tp.to_string()),
        ("ideEmpregador/nrInsc", nr),
    ] {
        campos.insert(k.into(), v);
    }
    leiaute::normalizar(l, campos);
    let novo = documento::novo_id(&cfg.cnpj).ok_or_else(|| um("CNPJ ou CPF da empresa inválido".into()))?;
    let x = l.montar(&novo, campos);
    let p = conferir(l, campos, &x);
    if !p.is_empty() {
        return Err(p);
    }
    let cpf = cpf_do_trabalhador(l, campos);
    let ok = match id {
        Some(i) => b.corrigir_evento(i, ev.codigo, cfg.ambiente, &cpf, &x),
        None => b.inserir_evento(&novo, ev.codigo, cfg.ambiente, &cpf, &x),
    };
    match ok {
        Ok(true) => Ok(id.map_or(novo, String::from)),
        Ok(false) => Err(um("este evento já foi entregue ao governo e não pode mais ser alterado".into())),
        Err(e) => Err(um(banco(e))),
    }
}

fn cpf_do_trabalhador(l: &Leiaute, campos: &Campos) -> String {
    let p = l.preenchidos(campos);
    ["cpfTrab", "cpfBenef"].iter().find_map(|n| p.iter().find(|x| x.0.nome == *n)).map_or(String::new(), |x| x.2.into())
}

/// Cada evento do arquivo (um lote tem vários) vira um evento novo da empresa em uso.
pub fn importar(b: &Banco, texto: &str) -> Vec<Result<String, Vec<Problema>>> {
    let um = |e: String| vec![Err(vec![Problema::from(e)])];
    let t = texto.trim_start_matches('\u{feff}').trim();
    let d = match Document::parse(t) {
        Ok(d) => d,
        Err(e) => return um(format!("XML malformado: {e}")),
    };
    let achados: Vec<_> = d.descendants().filter(|n| catalogo::por_tag(n.tag_name().name()).is_some()).collect();
    match achados.as_slice() {
        [] => um("o arquivo não é um evento do eSocial enviado pelo empregador".into()),
        [_] => vec![importar_um(b, t)],
        // Cada um está no seu próprio <eSocial>, que traz o namespace.
        v => v.iter().map(|n| importar_um(b, &t[n.parent_element().unwrap_or(*n).range()])).collect(),
    }
}

/// A assinatura que o XML trouxer é descartada.
fn importar_um(b: &Banco, t: &str) -> Result<String, Vec<Problema>> {
    let um = |e: String| vec![Problema::from(e)];
    let (ev, declarante) = {
        let d = Document::parse(t).map_err(|e| um(format!("XML malformado: {e}")))?;
        let mut tags = d.descendants().filter(roxmltree::Node::is_element);
        let Some((n, ev)) = tags.find_map(|n| Some((n, catalogo::por_tag(n.tag_name().name())?))) else {
            return Err(um("evento não reconhecido".into()));
        };
        let emp = n.children().find(|c| c.tag_name().name() == "ideEmpregador");
        let nr = emp.and_then(|e| e.children().find(|c| c.tag_name().name() == "nrInsc")).and_then(|n| n.text());
        (ev, nr.unwrap_or_default().trim().to_string())
    };
    let cfg = b.config().map_err(|e| um(banco(e)))?;
    let dono = documento::empregador(&cfg.cnpj).map(|e| e.1).unwrap_or_default();
    if !dono.is_empty() && !declarante.is_empty() && !declarante.starts_with(&dono) {
        return Err(um(format!("o evento é do empregador {declarante}, mas a empresa em uso é {dono}")));
    }
    let l = leiaute_de(ev).map_err(um)?;
    let mut campos = l.ler(t).map_err(um)?;
    gravar(b, ev, &mut campos, None)
}

/// Confere o XML como está na fila e grava o resultado.
pub fn validar(b: &Banco, e: &Evento) -> Result<(), String> {
    const MUDA: [&str; 3] = ["pronto", "rejeitado", "simulado"];
    let r = conferir_xml(e);
    match &r {
        Ok(()) => b.mudar(&e.id, &MUDA, "pronto", "Conferido no XSD oficial e nas regras do leiaute.").map_err(banco)?,
        Err(m) => b.mudar(&e.id, &["pronto", "rejeitado", "simulado", "assinado"], "rejeitado", m).map_err(banco)?,
    };
    r
}

fn conferir_xml(e: &Evento) -> Result<(), String> {
    let ev = catalogo::por_codigo(&e.tipo).ok_or_else(|| format!("o evento {} não é enviado pelo empregador", e.tipo))?;
    let l = leiaute_de(ev)?;
    let p = conferir(l, &l.ler(&e.xml_gerado)?, &e.xml_gerado);
    if p.is_empty() { Ok(()) } else { Err(textos(&p)) }
}

/// Caminho gravado pela versão em Go era relativo à pasta em que o programa foi aberto.
fn arquivo_do_certificado(dir: &Path, cfg: &Config) -> Option<PathBuf> {
    let p = PathBuf::from(&cfg.certificado_path);
    if cfg.certificado_path.is_empty() {
        return None;
    }
    let norma = cfg.certificado_path.replace('\\', "/");
    let dentro = norma.find("certificados/").map(|i| dir.join(&norma[i..]));
    [Some(p.clone()), dentro].into_iter().flatten().find(|p| p.is_file()).or(Some(p))
}

pub fn abrir_certificado(dir: &Path, cfg: &Config, senha: &str) -> Result<Certificado, String> {
    let arq = arquivo_do_certificado(dir, cfg).ok_or("carregue o certificado A1 em Empresa e Certificado")?;
    if senha.is_empty() {
        return Err("informe a senha do certificado".into());
    }
    let b = std::fs::read(&arq).map_err(|e| format!("não consegui ler o certificado {}: {e}", arq.display()))?;
    let c = certificado::abrir(&b, senha)?;
    c.vigente()?;
    Ok(c)
}

pub fn assinar(b: &Banco, e: &Evento, cert: &Certificado) -> Result<(), String> {
    if matches!(e.status.as_str(), "transmitido" | "aceito") {
        return Err("o evento já foi entregue ao governo".into());
    }
    validar(b, e)?;
    let x = assinatura::assinar(&e.xml_gerado, cert)?;
    assinatura::verificar(&x)?;
    match b.gravar_assinatura(&e.id, &x).map_err(banco)? {
        true => Ok(()),
        false => Err("o evento mudou enquanto era assinado; tente de novo".into()),
    }
}

/// O que o lote precisa saber, lido do próprio XML.
struct Cabecalho {
    id: String,
    ambiente: i64,
    tp: String,
    nr: String,
}

fn cabecalho(x: &str) -> Option<Cabecalho> {
    let d = Document::parse(x).ok()?;
    let ev = d.root_element().children().find(|n| n.has_attribute("Id"))?;
    let t = |g: &str, c: &str| {
        let g = ev.children().find(|n| n.tag_name().name() == g)?;
        Some(g.children().find(|n| n.tag_name().name() == c)?.text()?.trim().to_string())
    };
    Some(Cabecalho {
        id: ev.attribute("Id")?.into(),
        ambiente: t("ideEvento", "tpAmb")?.parse().ok()?,
        tp: t("ideEmpregador", "tpInsc")?,
        nr: t("ideEmpregador", "nrInsc")?,
    })
}

#[derive(Default)]
pub struct Balanco {
    pub certos: usize,
    pub erros: Vec<String>,
}

fn pode_enviar(e: &Evento, cfg: &Config) -> Result<Cabecalho, String> {
    if e.status != "assinado" {
        return Err(match e.status.as_str() {
            "transmitido" | "aceito" => "o evento já foi entregue ao governo".into(),
            _ => "assine o evento antes de transmitir".into(),
        });
    }
    assinatura::verificar(&e.xml_assinado).map_err(|m| format!("{m}. Assine de novo com o certificado"))?;
    let c = cabecalho(&e.xml_assinado).ok_or("o XML não traz ambiente e empregador")?;
    if !cfg.real() {
        return Err("o envio está em modo de simulação; ligue o envio real em Empresa e Certificado".into());
    }
    if c.ambiente != cfg.ambiente {
        return Err("o evento foi feito para outro ambiente do eSocial; abra em Corrigir e grave de novo".into());
    }
    Ok(c)
}

/// Agrupa por empregador e tipo de evento, porque o eSocial recusa lote misturado, e envia de 50 em 50.
#[allow(clippy::type_complexity)]
pub fn transmitir(b: &Banco, cfg: &Config, eventos: &[Evento], cert: impl FnOnce() -> Result<Certificado, String>) -> Balanco {
    let mut r = Balanco::default();
    let mut grupos: BTreeMap<(u8, String, String), Vec<(&Evento, Cabecalho)>> = BTreeMap::new();
    for e in eventos {
        match pode_enviar(e, cfg) {
            Ok(c) => {
                let g = catalogo::por_codigo(&e.tipo).map_or(2, catalogo::Evento::grupo_lote);
                grupos.entry((g, c.tp.clone(), c.nr.clone())).or_default().push((e, c));
            }
            Err(m) => r.erros.push(format!("{} {}: {m}", e.tipo, e.id)),
        }
    }
    if grupos.is_empty() {
        return r;
    }
    let cert = match cert() {
        Ok(c) if !c.documento.is_empty() => c,
        Ok(_) => {
            r.erros.push("o certificado não traz CNPJ nem CPF do titular".into());
            return r;
        }
        Err(m) => {
            r.erros.push(m);
            return r;
        }
    };
    for ((grupo, tp, nr), lista) in &grupos {
        for parte in lista.chunks(governo::MAX_LOTE) {
            let itens: Vec<ParaEnviar> = parte.iter().map(|(e, c)| ParaEnviar { id: &c.id, xml: &e.xml_assinado }).collect();
            let ids: Vec<&str> = parte.iter().map(|(e, _)| e.id.as_str()).collect();
            let lote = governo::lote(*grupo, (tp, nr), &cert.documento, &itens);
            // Só o protocolo tira o evento de "assinado". Sem ele, o mesmo Id pode ser enviado de novo.
            let falha = match governo::enviar(cfg.ambiente, &lote, &cert) {
                Ok(v) if matches!(v.lote.codigo, 201 | 202) && !v.protocolo.is_empty() => {
                    match b.gravar_protocolo(&ids, &v.protocolo, &v.lote.texto()) {
                        Ok(n) if n == ids.len() => {
                            r.certos += n;
                            continue;
                        }
                        Ok(_) => format!("o governo recebeu o lote (protocolo {}), mas um dos eventos foi excluído daqui", v.protocolo),
                        Err(e) => format!("o governo recebeu o lote (protocolo {}), mas não consegui gravar: {e}", v.protocolo),
                    }
                }
                Ok(v) => format!("o eSocial não recebeu o lote: {}", v.lote.texto()),
                Err(Falha::NaoEnviado(m)) => m,
                Err(Falha::SemResposta(m)) => format!(
                    "{m}. O governo PODE ter recebido. Confira no portal do eSocial antes de transmitir de novo: \
                     se o evento estiver lá, digite o recibo em Detalhes"
                ),
            };
            for id in &ids {
                let _ = b.mudar(id, &["assinado"], "assinado", &format!("Não transmitido: {falha}"));
            }
            r.erros.push(falha);
        }
    }
    r
}

/// Pergunta ao governo o resultado de cada protocolo e grava o recibo ou a recusa de cada evento.
pub fn consultar(b: &Banco, eventos: &[Evento], cert: &Certificado) -> Balanco {
    let mut r = Balanco::default();
    let protocolos: BTreeMap<&str, i64> =
        eventos.iter().filter(|e| e.status == "transmitido").map(|e| (e.protocolo.as_str(), e.ambiente)).collect();
    if protocolos.is_empty() {
        r.erros.push("nenhum evento aguardando recibo".into());
    }
    for (p, ambiente) in protocolos {
        let c = match governo::consultar(ambiente, p, cert) {
            Ok(c) => c,
            Err(m) => {
                r.erros.push(m.to_string());
                continue;
            }
        };
        if c.lote.codigo == 101 {
            r.erros.push(format!("o protocolo {p} ainda está em processamento; consulte de novo em alguns minutos"));
            continue;
        }
        let do_lote = match b.do_protocolo(p) {
            Ok(l) => l,
            Err(e) => {
                r.erros.push(banco(e));
                continue;
            }
        };
        for e in do_lote {
            // O Id que o governo conhece é o do XML, não o da fila.
            let id = cabecalho(&e.xml_assinado).map(|c| c.id).unwrap_or_default();
            let Some(x) = c.eventos.iter().find(|x| x.id == id) else {
                r.erros.push(format!("{} {}: o governo não trouxe este evento na resposta ({}). Se continuar assim, confira no portal do eSocial e resolva em Detalhes", e.tipo, e.id, c.lote.texto()));
                continue;
            };
            let aceito = matches!(x.retorno.codigo, 201 | 202);
            if !aceito && !(400..500).contains(&x.retorno.codigo) {
                r.erros.push(format!("{} {}: {}", e.tipo, e.id, x.retorno.texto()));
                continue;
            }
            match b.gravar_resultado(&e.id, aceito, &x.recibo, &x.retorno.texto()) {
                Ok(()) if aceito => r.certos += 1,
                Ok(()) => r.erros.push(format!("{} {} recusado: {}", e.tipo, e.id, x.retorno.texto())),
                Err(m) => r.erros.push(banco(m)),
            }
        }
    }
    r
}
