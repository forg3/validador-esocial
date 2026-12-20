//! Webservice do eSocial: envio de lote e consulta do resultado.
use crate::certificado::Certificado;
use crate::http::{Falha, Pedido, Resposta, pedir};
use crate::leiaute::escapar;
use roxmltree::{Document, Node};
use std::time::Duration;

const ENVIO: &str = "/servicos/empregador/enviarloteeventos/WsEnviarLoteEventos.svc";
const CONSULTA: &str = "/servicos/empregador/consultarloteeventos/WsConsultarLoteEventos.svc";
const ACAO: &str = "http://www.esocial.gov.br/servicos/empregador/lote/eventos/envio";
/// Limite do eSocial por lote.
pub const MAX_LOTE: usize = 50;

fn endereco(ambiente: i64, consulta: bool) -> String {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let (a, b) = (var("ESOCIAL_WS_ENVIO"), var("ESOCIAL_WS_CONSULTA"));
    let trocado = if consulta { b.or(a) } else { a.or(b) };
    trocado.unwrap_or_else(|| {
        let host = match (ambiente, consulta) {
            (1, false) => "webservices.envio.esocial.gov.br",
            (1, true) => "webservices.consulta.esocial.gov.br",
            _ => "webservices.producaorestrita.esocial.gov.br",
        };
        format!("https://{host}{}", if consulta { CONSULTA } else { ENVIO })
    })
}

#[derive(Debug, Default, Clone)]
pub struct Retorno {
    pub codigo: i64,
    pub descricao: String,
    pub ocorrencias: Vec<String>,
}

impl Retorno {
    pub fn texto(&self) -> String {
        let mut t = format!("{} (código {})", self.descricao, self.codigo);
        if !self.ocorrencias.is_empty() {
            t += ": ";
            t += &self.ocorrencias.join("; ");
        }
        t
    }
}

#[derive(Debug, Default)]
pub struct Envio {
    pub lote: Retorno,
    pub protocolo: String,
}

#[derive(Debug, Default)]
pub struct Consulta {
    pub lote: Retorno,
    pub eventos: Vec<RetornoEvento>,
}

#[derive(Debug)]
pub struct RetornoEvento {
    pub id: String,
    pub retorno: Retorno,
    pub recibo: String,
}

pub struct ParaEnviar<'a> {
    pub id: &'a str,
    pub xml: &'a str,
}

/// Lote com os eventos já assinados. `empregador` é quem declara (do evento); quem transmite é o titular do
/// certificado, que pode ser o procurador.
pub fn lote(grupo: u8, empregador: (&str, &str), transmissor: &str, eventos: &[ParaEnviar]) -> String {
    let tp = if transmissor.len() == 11 { 2 } else { 1 };
    let mut o = format!(
        concat!(
            r#"<eSocial xmlns="http://www.esocial.gov.br/schema/lote/eventos/envio/v1_1_1"><envioLoteEventos grupo="{}">"#,
            "<ideEmpregador><tpInsc>{}</tpInsc><nrInsc>{}</nrInsc></ideEmpregador>",
            "<ideTransmissor><tpInsc>{}</tpInsc><nrInsc>{}</nrInsc></ideTransmissor><eventos>"
        ),
        grupo,
        escapar(empregador.0),
        escapar(empregador.1),
        tp,
        escapar(transmissor)
    );
    for e in eventos {
        let x = e.xml.trim_start_matches('\u{feff}').trim();
        let x = if x.starts_with("<?xml") { x.split_once("?>").map_or(x, |p| p.1) } else { x };
        o += &format!("<evento Id=\"{}\">{}</evento>", escapar(e.id), x.trim());
    }
    o + "</eventos></envioLoteEventos></eSocial>"
}

fn envelope(ns: &str, operacao: &str, campo: &str, corpo: &str) -> String {
    format!(
        concat!(
            r#"<soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/" xmlns:v1="{0}">"#,
            "<soapenv:Header/><soapenv:Body><v1:{1}><v1:{2}>{3}</v1:{2}></v1:{1}></soapenv:Body></soapenv:Envelope>"
        ),
        ns, operacao, campo, corpo
    )
}

fn chamar(url: &str, acao: &str, corpo: &str, cert: &Certificado) -> Result<String, Falha> {
    let r = pedir(&Pedido {
        metodo: "POST",
        url,
        cabecalhos: &[("Content-Type", "text/xml; charset=utf-8"), ("SOAPAction", acao)],
        corpo: corpo.as_bytes(),
        cert: Some(cert),
        prazo: Duration::from_secs(90),
    })?;
    interpretar(&r)
}

/// Erro de HTTP ou de SOAP não é recusa do evento: o eSocial nem chegou a avaliar.
fn interpretar(r: &Resposta) -> Result<String, Falha> {
    let t = r.texto();
    let doc = Document::parse(t.trim_start_matches('\u{feff}'));
    if let Ok(d) = &doc
        && let Some(f) = achar(d.root(), "Fault")
    {
        let m = texto(f, "faultstring").or_else(|| texto(f, "Text")).unwrap_or_default();
        return Err(Falha::NaoEnviado(format!("o eSocial devolveu uma falha: {m}")));
    }
    match r.status {
        200 if doc.is_ok() => Ok(t),
        200 => Err(Falha::SemResposta("o eSocial respondeu algo que não é XML".into())),
        403 => Err(Falha::NaoEnviado("o eSocial recusou o certificado (HTTP 403)".into())),
        s if s >= 500 => Err(Falha::SemResposta(format!("o eSocial está indisponível (HTTP {s})"))),
        s => Err(Falha::NaoEnviado(format!("o eSocial respondeu HTTP {s}"))),
    }
}

pub fn enviar(ambiente: i64, lote: &str, cert: &Certificado) -> Result<Envio, Falha> {
    let corpo = envelope(&format!("{ACAO}/v1_1_0"), "EnviarLoteEventos", "loteEventos", lote);
    let acao = format!("{ACAO}/v1_1_0/ServicoEnviarLoteEventos/EnviarLoteEventos");
    let t = chamar(&endereco(ambiente, false), &acao, &corpo, cert)?;
    ler_envio(&t)
}

fn ler_envio(t: &str) -> Result<Envio, Falha> {
    let d = Document::parse(t.trim_start_matches('\u{feff}')).map_err(|e| Falha::SemResposta(e.to_string()))?;
    let lote = retorno(d.root());
    if lote.codigo == 0 {
        return Err(Falha::SemResposta("a resposta do eSocial veio sem código".into()));
    }
    Ok(Envio { lote, protocolo: texto(d.root(), "protocoloEnvio").unwrap_or_default() })
}

pub fn consultar(ambiente: i64, protocolo: &str, cert: &Certificado) -> Result<Consulta, Falha> {
    let pedido = format!(
        concat!(
            r#"<eSocial xmlns="http://www.esocial.gov.br/schema/lote/eventos/envio/consulta/retornoProcessamento/v1_0_0">"#,
            "<consultaLoteEventos><protocoloEnvio>{}</protocoloEnvio></consultaLoteEventos></eSocial>"
        ),
        escapar(protocolo)
    );
    let ns = format!("{ACAO}/consulta/retornoProcessamento/v1_1_0");
    let corpo = envelope(&ns, "ConsultarLoteEventos", "consulta", &pedido);
    let acao = format!("{ns}/ServicoConsultarLoteEventos/ConsultarLoteEventos");
    let t = chamar(&endereco(ambiente, true), &acao, &corpo, cert)?;
    ler_consulta(&t)
}

fn ler_consulta(t: &str) -> Result<Consulta, Falha> {
    let d = Document::parse(t.trim_start_matches('\u{feff}')).map_err(|e| Falha::SemResposta(e.to_string()))?;
    let eventos = d
        .descendants()
        .filter(|n| n.tag_name().name() == "evento" && n.has_attribute("Id"))
        .map(|n| RetornoEvento {
            id: n.attribute("Id").unwrap_or_default().into(),
            retorno: achar(n, "processamento").map(retorno).unwrap_or_default(),
            recibo: texto(n, "nrRecibo").unwrap_or_default(),
        })
        .collect();
    let status = achar(d.root(), "status").map(retorno).unwrap_or_default();
    if status.codigo == 0 {
        return Err(Falha::SemResposta("a resposta do eSocial veio sem código".into()));
    }
    Ok(Consulta { lote: status, eventos })
}

fn achar<'a>(n: Node<'a, 'a>, nome: &str) -> Option<Node<'a, 'a>> {
    n.descendants().find(|d| d.tag_name().name() == nome)
}

fn texto(n: Node, nome: &str) -> Option<String> {
    Some(n.descendants().find(|d| d.tag_name().name() == nome)?.text()?.trim().to_string())
}

fn retorno(n: Node) -> Retorno {
    let ocorrencias = n
        .descendants()
        .filter(|d| d.tag_name().name() == "ocorrencia")
        .map(|o| {
            let onde = texto(o, "localizacao").filter(|l| !l.is_empty()).map(|l| format!(" [{l}]")).unwrap_or_default();
            format!("{} {}{onde}", texto(o, "codigo").unwrap_or_default(), texto(o, "descricao").unwrap_or_default())
        })
        .collect();
    Retorno {
        codigo: texto(n, "cdResposta").and_then(|c| c.parse().ok()).unwrap_or(0),
        descricao: texto(n, "descResposta").unwrap_or_default(),
        ocorrencias,
    }
}
