//! Telas e ações. Um pedido vira um `Req`, `rotear` devolve um `Resp`.
use crate::auth::{self, Auth};
use crate::banco::{self, Banco, Colaborador, Evento, POR_PAGINA};
use crate::canteiro::{self, Canteiro, Resultado};
use crate::certificado::{self, Certificado};
use crate::envio::{self, Balanco, Problema};
use crate::leiaute::Campos;
use crate::{VERSAO, catalogo, documento, importador, tabelas};
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use include_dir::{Dir, include_dir};
use minijinja::value::{Serde, Value};
use minijinja::Environment;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static MODELOS: Dir = include_dir!("$CARGO_MANIFEST_DIR/ativos/templates");
static ATIVOS: Dir = include_dir!("$CARGO_MANIFEST_DIR/ativos/static");
const MAX_CORPO: usize = 12 << 20;

/// Dados da tela; aceita tudo o que o serde serializa.
macro_rules! ctx {
    (@v $k:ident) => { Value::from(Serde(&$k)) };
    (@v $k:ident $v:expr) => { Value::from(Serde(&$v)) };
    ($($k:ident $(=> $v:expr)?),* $(,)?) => { Value::from_pairs([$((stringify!($k), ctx!(@v $k $($v)?))),*]) };
}

pub struct Estado {
    pub banco: Banco,
    pub auth: Auth,
    pub dir: PathBuf,
    modelos: Environment<'static>,
    /// Um envio por vez: clique duplo não manda o mesmo evento duas vezes.
    envio: Mutex<()>,
    indice: AtomicU64,
}

impl Estado {
    pub fn novo(banco: Banco, auth: Auth, dir: PathBuf) -> Result<Estado, String> {
        let semente = chrono::Utc::now().timestamp().unsigned_abs();
        Ok(Estado { banco, auth, dir, modelos: modelos()?, envio: Mutex::default(), indice: semente.into() })
    }
}

fn modelos() -> Result<Environment<'static>, String> {
    let mut e = Environment::new();
    for f in MODELOS.files() {
        let nome = f.path().to_str().unwrap_or_default();
        e.add_template(nome, f.contents_utf8().unwrap_or_default()).map_err(|e| format!("{e:#}"))?;
    }
    // O escape padrão troca também a barra, que aparece em todo nome de campo.
    e.set_formatter(|out, _, v| {
        let t = v.to_string();
        let r = if v.is_safe() { t } else { escapar(&t) };
        std::fmt::Write::write_str(out, &r).map_err(minijinja::Error::from)
    });
    e.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    e.add_filter("doc", |s: String| documento::formatar(&s));
    e.add_filter("quando", |s: String| certificado::ler_data(&s).map_or(String::new(), |d| d.format("%d/%m/%Y %H:%M").to_string()));
    e.add_filter("dia", |s: String| {
        let d = chrono::NaiveDate::parse_from_str(s.get(..10).unwrap_or(&s), "%Y-%m-%d");
        d.map_or(s, |d| d.format("%d/%m/%Y").to_string())
    });
    e.add_filter("reais", |c: i64| {
        let v = banco::decimal(c.abs());
        let (i, f) = v.split_once('.').unwrap_or((&v, "00"));
        let mut o = String::new();
        for (n, d) in i.chars().enumerate() {
            if n > 0 && (i.len() - n) % 3 == 0 {
                o.push('.');
            }
            o.push(d);
        }
        format!("{}R$ {o},{f}", if c < 0 { "-" } else { "" })
    });
    e.add_filter("totalizador", |t: String| importador::nome_totalizador(&t).to_string());
    e.add_filter("situacao", |s: String, protocolo: String| situacao(&s, &protocolo).0);
    e.add_filter("cor", |s: String, protocolo: String| situacao(&s, &protocolo).1);
    Ok(e)
}

fn escapar(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn situacao(s: &str, protocolo: &str) -> (String, &'static str) {
    let (t, c) = match s {
        "pronto" => ("Pronto para assinar", "warn"),
        "assinado" => ("Assinado", "info"),
        "simulado" => ("Simulado (não enviado)", "neutral"),
        "transmitido" => ("Transmitido, aguardando recibo", "info"),
        "aceito" => ("Aceito pelo eSocial", "ok"),
        "rejeitado" if protocolo.is_empty() => ("Com erro na conferência", "err"),
        "rejeitado" => ("Rejeitado pelo eSocial", "err"),
        s => (s, "neutral"),
    };
    (t.into(), c)
}

pub struct Req {
    metodo: String,
    caminho: String,
    query: Vec<(String, String)>,
    form: Vec<(String, String)>,
    arquivos: Vec<(String, String, Bytes)>,
    cab: HeaderMap,
    ip: std::net::IpAddr,
}

impl Req {
    fn de<'a>(v: &'a [(String, String)], k: &str) -> &'a str {
        v.iter().find(|x| x.0 == k).map_or("", |x| x.1.trim())
    }
    fn q(&self, k: &str) -> &str {
        Self::de(&self.query, k)
    }
    fn f(&self, k: &str) -> &str {
        Self::de(&self.form, k)
    }
    fn cab(&self, k: &str) -> Option<&str> {
        self.cab.get(k)?.to_str().ok()
    }
    fn sessao(&self) -> &str {
        let c = self.cab("cookie").unwrap_or_default();
        c.split(';').filter_map(|p| p.trim().split_once('=')).find(|p| p.0 == auth::COOKIE).map_or("", |p| p.1)
    }
    fn pagina(&self) -> i64 {
        self.q("pagina").parse().unwrap_or(1)
    }
}

pub struct Resp {
    status: u16,
    tipo: &'static str,
    corpo: Vec<u8>,
    cab: Vec<(&'static str, String)>,
}

impl Resp {
    fn novo(status: u16, tipo: &'static str, corpo: impl Into<Vec<u8>>) -> Resp {
        Resp { status, tipo, corpo: corpo.into(), cab: vec![] }
    }
    fn html(s: String) -> Resp {
        Resp::novo(200, "text/html; charset=utf-8", s)
    }
    fn texto(status: u16, s: &str) -> Resp {
        Resp::novo(status, "text/plain; charset=utf-8", s)
    }
    fn json(v: &impl serde::Serialize) -> Resp {
        Resp::novo(200, "application/json", serde_json::to_vec(v).unwrap_or_default())
    }
    fn ir(para: &str) -> Resp {
        Resp::texto(303, "").com("Location", para)
    }
    fn com(mut self, k: &'static str, v: impl Into<String>) -> Resp {
        self.cab.push((k, v.into()));
        self
    }
    fn baixar(self, nome: &str) -> Resp {
        self.com("Content-Disposition", format!("attachment; filename=\"{nome}\""))
    }
}

/// Aviso no topo da tela.
#[derive(Default)]
struct Aviso {
    texto: String,
    erro: bool,
    detalhes: Vec<String>,
}

fn certo(t: impl Into<String>) -> Aviso {
    Aviso { texto: t.into(), ..Default::default() }
}

fn errado(t: impl Into<String>) -> Aviso {
    Aviso { texto: t.into(), erro: true, detalhes: vec![] }
}

type Saida = Result<Resp, String>;

fn bd<T>(r: banco::Res<T>) -> Result<T, String> {
    r.map_err(|e| format!("falha no banco de dados: {e}"))
}

pub fn codificar(s: &str) -> String {
    s.bytes().fold(String::new(), |o, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o + &(b as char).to_string() } else { o + &format!("%{b:02X}") }
    })
}

fn decodificar(s: &str, mais: bool) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |x: u8| (x as char).to_digit(16);
        match b[i] {
            b'%' if i + 2 < b.len() && hex(b[i + 1]).is_some() && hex(b[i + 2]).is_some() => {
                o.push((hex(b[i + 1]).unwrap_or(0) * 16 + hex(b[i + 2]).unwrap_or(0)) as u8);
                i += 2;
            }
            b'+' if mais => o.push(b' '),
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

fn pares(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once('=').unwrap_or((p, "")))
        .map(|(k, v)| (decodificar(k, true), decodificar(v, true)))
        .collect()
}

pub fn aplicacao(e: Arc<Estado>) -> axum::Router {
    axum::Router::new().fallback(entrada).layer(DefaultBodyLimit::disable()).with_state(e)
}

async fn entrada(State(e): State<Arc<Estado>>, ConnectInfo(de): ConnectInfo<SocketAddr>, r: Request) -> Response {
    let r = atender(e, de, r).await;
    let mut b = Response::builder().status(StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR));
    for (k, v) in [
        ("Content-Type", r.tipo),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        (
            "Content-Security-Policy",
            "default-src 'self'; base-uri 'none'; object-src 'none'; frame-ancestors 'none'; form-action 'self'; \
             img-src 'self' data:; style-src 'self' 'unsafe-inline'",
        ),
    ] {
        b = b.header(k, v);
    }
    if !r.cab.iter().any(|c| c.0 == "Cache-Control") {
        b = b.header("Cache-Control", "no-store");
    }
    for (k, v) in r.cab {
        b = b.header(k, v);
    }
    b.body(Body::from(r.corpo)).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn atender(e: Arc<Estado>, de: SocketAddr, r: Request) -> Resp {
    let (partes, corpo) = r.into_parts();
    let mut q = Req {
        metodo: partes.method.to_string(),
        caminho: partes.uri.path().to_string(),
        query: pares(partes.uri.query().unwrap_or_default()),
        form: vec![],
        arquivos: vec![],
        cab: partes.headers.clone(),
        ip: de.ip(),
    };
    let host = q.cab("host").unwrap_or_default().to_string();
    if !e.auth.host_permitido(&host) {
        return Resp::texto(421, "Endereço não autorizado.");
    }
    if let Some(a) = q.caminho.strip_prefix("/static/") {
        return estatico(a);
    }
    let publica = matches!(q.caminho.as_str(), "/login" | "/logout");
    if !publica && !e.auth.sessao_valida(q.sessao()) {
        return match q.metodo.as_str() {
            _ if q.cab("hx-request").is_some() => Resp::texto(401, "").com("HX-Redirect", "/login"),
            "GET" => Resp::ir("/login"),
            _ => Resp::texto(401, "Sessão encerrada. Entre de novo em /login."),
        };
    }
    if q.metodo != "GET" && q.metodo != "HEAD" {
        if !auth::origem_permitida(&host, q.cab("sec-fetch-site"), q.cab("origin"), q.cab("referer")) {
            return Resp::texto(403, "Pedido vindo de outro site.");
        }
        let Ok(b) = to_bytes(corpo, MAX_CORPO).await else {
            return Resp::texto(413, "O envio passa do limite de 12 MB.");
        };
        if q.cab("content-type").unwrap_or_default().starts_with("multipart/form-data") {
            if let Err(m) = multipart(&mut q, Request::from_parts(partes, Body::from(b))).await {
                return Resp::texto(400, &m);
            }
        } else {
            q.form = pares(&String::from_utf8_lossy(&b));
        }
        let t = q.cab("x-csrf-token").unwrap_or_else(|| q.f("csrf_token"));
        if !auth::iguais(t.as_bytes(), e.auth.csrf.as_bytes()) {
            return Resp::texto(403, "A página ficou antiga. Recarregue e tente de novo.");
        }
    }
    let r = tokio::task::spawn_blocking(move || rotear(&e, &q)).await;
    match r {
        Ok(Ok(r)) => r,
        Ok(Err(m)) => {
            eprintln!("erro: {m}");
            Resp::texto(500, m.lines().next().unwrap_or_default())
        }
        Err(_) => Resp::texto(500, "Falha interna. O pedido não foi concluído."),
    }
}

async fn multipart(q: &mut Req, r: Request) -> Result<(), String> {
    let ruim = |_| "Formulário ilegível.".to_string();
    let mut m = Multipart::from_request(r, &()).await.map_err(|_| "Formulário ilegível.")?;
    while let Some(c) = m.next_field().await.map_err(ruim)? {
        let nome = c.name().unwrap_or_default().to_string();
        match c.file_name().map(String::from) {
            Some(arq) => q.arquivos.push((nome, arq, c.bytes().await.map_err(ruim)?)),
            None => q.form.push((nome, c.text().await.map_err(ruim)?)),
        }
    }
    Ok(())
}

fn estatico(a: &str) -> Resp {
    let Some(f) = ATIVOS.get_file(a) else { return Resp::texto(404, "Não encontrado.") };
    let tipo = match a.rsplit('.').next().unwrap_or_default() {
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    Resp::novo(200, tipo, f.contents()).com("Cache-Control", "max-age=86400")
}

fn rotear(e: &Estado, q: &Req) -> Saida {
    let p: Vec<String> = q.caminho.split('/').filter(|s| !s.is_empty()).map(|s| decodificar(s, false)).collect();
    let p: Vec<&str> = p.iter().map(String::as_str).collect();
    match (q.metodo.as_str(), p.as_slice()) {
        ("GET", ["login"]) => login(e, "", 200),
        ("POST", ["login"]) => entrar(e, q),
        ("POST", ["logout"]) => {
            e.auth.fechar_sessao(q.sessao());
            Ok(Resp::ir("/login").com("Set-Cookie", format!("{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0", auth::COOKIE)))
        }
        ("GET", [] | ["dashboard"]) => painel(e),
        ("GET", ["configuracao"]) => configuracao(e, None),
        ("POST", ["configuracao"]) => salvar_empresa(e, q),
        ("POST", ["configuracao", "certificado"]) => carregar_certificado(e, q),
        ("POST", ["configuracao", "testar"]) => testar_certificado(e, q),
        ("POST", ["configuracao", "modo-transmissao"]) => mudar_modo(e, q),
        ("GET", ["perfis"]) => configuracao(e, None),
        ("POST", ["perfis", id, "ativar"]) => ativar_perfil(e, id),
        ("DELETE", ["perfis", id]) => {
            let ok = bd(e.banco.excluir_perfil(id))?;
            configuracao(e, Some(if ok { certo("Empresa removida da lista.") } else { errado("A empresa em uso não pode ser removida.") }))
        }
        ("GET", ["colaboradores"]) => colaboradores(e, q, None),
        ("POST", ["colaboradores"]) => salvar_colaborador(e, q),
        ("DELETE", ["colaboradores", id]) => {
            bd(e.banco.excluir_colaborador(id))?;
            colaboradores(e, &atual(q), Some(certo("Colaborador excluído. Os eventos dele continuam na fila.")))
        }
        ("GET", ["colaboradores", "modelo-csv"]) => {
            Ok(Resp::novo(200, "text/csv; charset=utf-8", importador::MODELO_CSV).baixar("modelo_colaboradores.csv"))
        }
        ("POST", ["colaboradores", "importar-csv"]) => importar_csv(e, q),
        ("GET", ["eventos"]) => catalogo_tela(e, q),
        ("POST", ["eventos", "importar"]) => importar_xml(e, q),
        ("GET", ["eventos", "novo", c] | ["eventos", c]) => evento_novo(e, q, c),
        ("GET", ["eventos", c, "parte"]) => evento_parte(e, q, c),
        ("POST", ["eventos", c]) => evento_gravar(e, q, c),
        ("GET", ["fila"]) => fila(e, q, None),
        ("POST", ["fila", "lote", acao]) => lote(e, q, acao),
        ("GET", ["fila", id, "xml"]) => {
            let Some(ev) = bd(e.banco.evento(id))? else { return Ok(Resp::texto(404, "Evento não encontrado.")) };
            Ok(Resp::novo(200, "application/xml; charset=utf-8", ev.xml()).baixar(&format!("{}.xml", codificar(id))))
        }
        ("GET", ["fila", id, "detalhes"]) => {
            let Some(ev) = bd(e.banco.evento(id))? else { return Ok(Resp::texto(404, "Evento não encontrado.")) };
            pintar(e, "detalhes.html", ctx! { ev => ev, xml => ev.xml(), assinado => !ev.xml_assinado.is_empty() })
        }
        ("GET", ["fila", id, modo @ ("editar" | "retificar")]) => evento_editar(e, q, id, modo),
        ("POST", ["fila", id, acao]) => um(e, q, id, acao),
        ("DELETE", ["fila", id]) => {
            let Some(_vez) = livre(e) else { return voltar(e, q, errado(OCUPADO)) };
            let ok = bd(e.banco.excluir_evento(id))?;
            let a = if ok { certo("Evento excluído da fila.") } else { errado("Evento transmitido só sai depois do recibo: consulte-o antes.") };
            voltar(e, q, a)
        }
        ("GET", ["relatorios"]) => relatorios(e, q, None),
        ("POST", ["relatorios", "importar"]) => importar_retorno(e, q),
        ("GET", ["relatorios", "exportar"]) => exportar(e, q),
        ("DELETE", ["relatorios", id]) => {
            bd(e.banco.excluir_retorno(id))?;
            relatorios(e, &atual(q), Some(certo("Totalizador removido.")))
        }
        ("GET", ["canteiro"]) => canteiro_tela(e, None),
        ("POST", ["canteiro", "config"]) => canteiro_config(e, q),
        ("POST", ["canteiro", "buscar"]) => canteiro_buscar(e),
        ("POST", ["canteiro", id, "resultado"]) => canteiro_resultado(e, id),
        ("GET", ["api", "tabela", n]) => Ok(Resp::json(&tabelas::buscar(n, q.q("q"), 12))),
        ("GET", ["api", "colaboradores"]) => Ok(Resp::json(&bd(e.banco.colaboradores(q.q("q"), 1))?.0.iter().take(12).collect::<Vec<_>>())),
        _ => Ok(Resp::texto(404, "Página não encontrada.")),
    }
}

// ---------------------------------------------------------------- telas

fn pintar(e: &Estado, modelo: &str, ctx: Value) -> Saida {
    let t = e.modelos.get_template(modelo).map_err(|x| format!("{x:#}"))?;
    Ok(Resp::html(t.render(ctx).map_err(|x| format!("tela {modelo}: {x:#}"))?))
}

fn tela(e: &Estado, modelo: &str, titulo: &str, menu: &str, aviso: Option<Aviso>, ctx: Value) -> Saida {
    let cfg = bd(e.banco.config())?;
    let aviso = aviso.map(|a| ctx! { texto => a.texto, erro => a.erro, detalhes => a.detalhes });
    let vencido = certificado::ler_data(&cfg.certificado_valido_ate).is_some_and(|d| d < chrono::Local::now().naive_local());
    let base = ctx! {
        titulo, menu, aviso, cfg, vencido, versao => VERSAO, csrf => e.auth.csrf, real => cfg.real(),
        total_eventos => catalogo::EVENTOS.len(),
    };
    pintar(e, modelo, minijinja::context! { ..ctx, ..base })
}

fn login(e: &Estado, erro: &str, status: u16) -> Saida {
    let r = bd(e.banco.config())?.razao_social;
    let mut s = pintar(e, "login.html", ctx! { csrf => e.auth.csrf, erro, razao_social => r, versao => VERSAO })?;
    s.status = status;
    Ok(s)
}

fn entrar(e: &Estado, q: &Req) -> Saida {
    if !e.auth.permitir("login", q.ip, 8) {
        return Ok(Resp::texto(429, "Muitas tentativas. Espere um minuto.").com("Retry-After", "60"));
    }
    // A senha não passa por `f`, que corta espaços.
    let senha = q.form.iter().find(|x| x.0 == "senha").map_or("", |x| x.1.as_str());
    if !e.auth.senha_certa(senha) {
        return login(e, "Senha incorreta. Esqueceu? Feche o programa e abra com -senha \"NOVA SENHA\".", 401);
    }
    e.auth.perdoar("login", q.ip);
    let c = format!("{}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", auth::COOKIE, e.auth.abrir_sessao(), auth::HORAS * 3600);
    Ok(Resp::ir("/").com("Set-Cookie", c))
}

fn grupos(filtro: impl Fn(&catalogo::Evento) -> bool) -> Vec<Value> {
    catalogo::GRUPOS
        .iter()
        .map(|g| (g, catalogo::EVENTOS.iter().filter(|e| e.grupo == *g && filtro(e)).collect::<Vec<_>>()))
        .filter(|(_, v)| !v.is_empty())
        .map(|(nome, eventos)| ctx! { nome, eventos })
        .collect()
}

fn painel(e: &Estado) -> Saida {
    let n = bd(e.banco.contagem())?;
    let de = |s: &str| n.get(s).copied().unwrap_or(0);
    let ctx = ctx! {
        colaboradores => bd(e.banco.total_colaboradores())?, prontos => de("pronto"), assinados => de("assinado"),
        transmitidos => de("transmitido"), aceitos => de("aceito"), rejeitados => de("rejeitado"),
        recentes => bd(e.banco.recentes(10))?, grupos => grupos(|_| true),
    };
    tela(e, "painel.html", "Painel", "painel", None, ctx)
}

fn catalogo_tela(e: &Estado, q: &Req) -> Saida {
    let busca = tabelas::simples(q.q("q"));
    let g = q.q("grupo");
    let l = grupos(|x| (g.is_empty() || x.grupo == g) && tabelas::simples(&format!("{} {} {}", x.codigo, x.nome, x.descricao)).contains(&busca));
    tela(e, "catalogo.html", "Eventos", "eventos", None, ctx! { grupos => l, q => q.q("q"), grupo => g, nomes => catalogo::GRUPOS })
}

// ---------------------------------------------------------------- empresa e certificado

fn configuracao(e: &Estado, a: Option<Aviso>) -> Saida {
    tela(e, "configuracao.html", "Empresa e Certificado", "configuracao", a, ctx! { perfis => bd(e.banco.perfis())? })
}

fn salvar_empresa(e: &Estado, q: &Req) -> Saida {
    let doc = documento::limpar(q.f("cnpj"));
    if q.f("razao_social").is_empty() || documento::empregador(&doc).is_none() {
        return configuracao(e, Some(errado("Informe o nome e um CNPJ (ou CPF, se for pessoa física) válido.")));
    }
    // Trocar de empresa traz o certificado dela, nunca o da anterior.
    let mut c = match bd(e.banco.config())? {
        c if c.cnpj == doc || c.cnpj.is_empty() => c,
        c => bd(e.banco.config_do_perfil(true, &doc))?.unwrap_or(banco::Config { modo_transmissao: c.modo_transmissao, ..Default::default() }),
    };
    c.razao_social = q.f("razao_social").into();
    c.cnpj = doc;
    c.ambiente = if q.f("ambiente") == "1" { 1 } else { 2 };
    bd(e.banco.salvar_config(&c))?;
    configuracao(e, Some(certo("Empresa gravada.")))
}

fn ativar_perfil(e: &Estado, id: &str) -> Saida {
    let Some(c) = bd(e.banco.config_do_perfil(false, id))? else {
        return configuracao(e, Some(errado("Empresa não encontrada.")));
    };
    bd(e.banco.salvar_config(&c))?;
    configuracao(e, Some(certo(format!("{} está em uso.", c.razao_social))))
}

/// Abre o certificado com limite de tentativas de senha.
fn abrir(e: &Estado, q: &Req) -> Result<Certificado, String> {
    if !e.auth.permitir("certificado", q.ip, 6) {
        return Err("muitas tentativas de senha; espere um minuto".into());
    }
    let senha = q.form.iter().find(|x| x.0 == "senha_a1").map_or("", |x| x.1.as_str());
    let c = envio::abrir_certificado(&e.dir, &bd(e.banco.config())?, senha)?;
    e.auth.perdoar("certificado", q.ip);
    Ok(c)
}

fn carregar_certificado(e: &Estado, q: &Req) -> Saida {
    let mut cfg = bd(e.banco.config())?;
    let Some((_, _, b)) = q.arquivos.iter().find(|a| a.0 == "arquivo_pfx" && !a.2.is_empty()) else {
        return configuracao(e, Some(errado("Escolha o arquivo .pfx ou .p12.")));
    };
    if cfg.cnpj.is_empty() {
        return configuracao(e, Some(errado("Grave os dados da empresa antes do certificado.")));
    }
    if !e.auth.permitir("certificado", q.ip, 6) {
        return configuracao(e, Some(errado("Muitas tentativas de senha. Espere um minuto.")));
    }
    let senha = q.form.iter().find(|x| x.0 == "senha_a1").map_or("", |x| x.1.as_str());
    let c = match certificado::abrir(b, senha).and_then(|c| c.vigente().map(|()| c)) {
        Ok(c) => c,
        Err(m) => return configuracao(e, Some(errado(format!("Certificado não gravado: {m}.")))),
    };
    e.auth.perdoar("certificado", q.ip);
    let arq = e.dir.join("certificados").join(format!("{}.pfx", cfg.cnpj));
    crate::gravar_privado(&arq, b)?;
    cfg.certificado_path = arq.to_string_lossy().into_owned();
    cfg.certificado_valido_ate = certificado::rfc3339(&c.fim);
    bd(e.banco.salvar_config(&cfg))?;
    let mut t = format!("Certificado de {} gravado, válido até {}.", c.titular, c.fim.format("%d/%m/%Y"));
    if documento::empregador(&c.documento) != documento::empregador(&cfg.cnpj) {
        t += &format!(" Ele é de {}: para enviar por esta empresa é preciso procuração no eSocial.", documento::formatar(&c.documento));
    }
    configuracao(e, Some(certo(t)))
}

fn testar_certificado(e: &Estado, q: &Req) -> Saida {
    let a = match abrir(e, q) {
        Ok(c) => Aviso {
            texto: "O certificado abre e está na validade.".into(),
            erro: false,
            detalhes: vec![
                format!("Titular: {} ({})", c.titular, documento::formatar(&c.documento)),
                format!("Emissor: {}", c.emissor),
                format!("Validade: {} a {}", c.inicio.format("%d/%m/%Y"), c.fim.format("%d/%m/%Y")),
            ],
        },
        Err(m) => errado(format!("O certificado não serve: {m}.")),
    };
    configuracao(e, Some(a))
}

fn mudar_modo(e: &Estado, q: &Req) -> Saida {
    let mut c = bd(e.banco.config())?;
    let real = q.f("modo_transmissao") == "real";
    if real && c.certificado_path.is_empty() {
        return configuracao(e, Some(errado("Carregue o certificado A1 antes de ligar o envio real.")));
    }
    c.modo_transmissao = if real { "real" } else { "simulado" }.into();
    bd(e.banco.salvar_config(&c))?;
    let t = if real { "Envio real ligado: transmitir manda o evento ao governo." } else { "Simulação ligada: nada sai deste computador." };
    configuracao(e, Some(certo(t)))
}

// ---------------------------------------------------------------- colaboradores

/// Filtros da página em que a pessoa estava, para voltar a ela depois de uma ação.
fn atual(q: &Req) -> Req {
    let url = q.cab("hx-current-url").unwrap_or_default();
    Req {
        metodo: "GET".into(),
        caminho: url.split_once("://").map_or("", |u| u.1).split(['?', '#']).next().unwrap_or_default().split_once('/').map_or("", |p| p.1).into(),
        query: pares(url.split_once('?').map_or("", |u| u.1).split('#').next().unwrap_or_default()),
        form: vec![],
        arquivos: vec![],
        cab: HeaderMap::new(),
        ip: q.ip,
    }
}

fn paginas(total: i64, pagina: i64) -> Value {
    ctx! { total, pagina, ultima => banco::pagina_valida(i64::MAX, total), de => ((pagina - 1) * POR_PAGINA + 1).min(total),
    ate => (pagina * POR_PAGINA).min(total) }
}

fn colaboradores(e: &Estado, q: &Req, a: Option<Aviso>) -> Saida {
    let (lista, total, pagina) = bd(e.banco.colaboradores(q.q("q"), q.pagina()))?;
    let editar = bd(e.banco.colaborador(q.q("editar")))?;
    let ctx = ctx! { lista, editar, q => q.q("q"), paginas => paginas(total, pagina), base => format!("q={}", codificar(q.q("q"))) };
    tela(e, "colaboradores.html", "Colaboradores", "colaboradores", a, ctx)
}

fn salvar_colaborador(e: &Estado, q: &Req) -> Saida {
    let c = Colaborador {
        nome: q.f("nome").into(),
        cpf: documento::digitos(q.f("cpf")),
        matricula: q.f("matricula").into(),
        cargo: q.f("cargo").into(),
        cbo: documento::digitos(q.f("cbo")),
        data_admissao: importador::data(q.f("data_admissao")).unwrap_or_default(),
        setor: q.f("setor").into(),
        ..Default::default()
    };
    let a = if c.nome.is_empty() || !documento::cpf_valido(&c.cpf) {
        errado("Colaborador não gravado: informe o nome e um CPF válido.")
    } else if q.form.iter().any(|x| x.1.chars().count() > importador::MAX_TEXTO) {
        errado(format!("Colaborador não gravado: há campo com mais de {} letras.", importador::MAX_TEXTO))
    } else {
        bd(e.banco.salvar_colaboradores(std::slice::from_ref(&c)))?;
        certo(format!("{} gravado.", c.nome))
    };
    colaboradores(e, &atual(q), Some(a))
}

fn importar_csv(e: &Estado, q: &Req) -> Saida {
    let b = q.arquivos.iter().find(|a| a.0 == "arquivo_csv").map_or(&[][..], |a| &a.2);
    let a = match importador::colaboradores(b) {
        Err(m) => errado(format!("Planilha não importada: {m}.")),
        Ok((l, erros)) => {
            bd(e.banco.salvar_colaboradores(&l))?;
            let ruim = erros.len();
            let mut d: Vec<String> = erros.into_iter().take(30).collect();
            if ruim > 30 {
                d.push(format!("e mais {} linhas", ruim - 30));
            }
            let t = format!("{} colaborador(es) gravado(s), {ruim} linha(s) recusada(s).", l.len());
            Aviso { texto: t, erro: ruim > 0 || l.is_empty(), detalhes: d }
        }
    };
    colaboradores(e, &atual(q), Some(a))
}

// ---------------------------------------------------------------- formulário do evento

struct Formulario<'a> {
    ev: &'static catalogo::Evento,
    campos: &'a Campos,
    /// Evento da fila que está sendo corrigido.
    id: &'a str,
    erros: Vec<Problema>,
}

fn formulario(e: &Estado, f: Formulario) -> Saida {
    let l = envio::leiaute_de(f.ev)?;
    let ctx = ctx! { ev => f.ev, quadros => l.tela(f.campos), id => f.id, erros => f.erros };
    tela(e, "evento.html", &format!("{} {}", f.ev.codigo, f.ev.nome), "eventos", None, ctx)
}

fn evento_novo(e: &Estado, q: &Req, codigo: &str) -> Saida {
    let Some(ev) = catalogo::por_codigo(codigo) else { return Ok(Resp::texto(404, "Evento não encontrado no catálogo.")) };
    let l = envio::leiaute_de(ev)?;
    let mut c = Campos::new();
    let mut por = |k: &str, v: &str| {
        if !v.is_empty() && l.parte(k, 1).is_some() {
            c.insert(k.into(), v.into());
        }
    };
    por("ideEvento/indRetif", "1");
    if let Some(x) = bd(e.banco.colaborador(q.q("colaborador_id")))? {
        for g in ["ideVinculo", "trabalhador", "ideTrabalhador", "ideTrabSemVinculo"] {
            por(&format!("{g}/cpfTrab"), &x.cpf);
            por(&format!("{g}/matricula"), &x.matricula);
            por(&format!("{g}/nmTrab"), &x.nome);
        }
        por("vinculo/matricula", &x.matricula);
    }
    formulario(e, Formulario { ev, campos: &c, id: "", erros: vec![] })
}

fn evento_parte(e: &Estado, q: &Req, codigo: &str) -> Saida {
    let Some(ev) = catalogo::por_codigo(codigo) else { return Ok(Resp::texto(404, "")) };
    let n = e.indice.fetch_add(1, Ordering::Relaxed);
    match envio::leiaute_de(ev)?.parte(q.q("caminho"), n) {
        Some((q, i)) => pintar(e, "parte.html", ctx! { q, i }),
        None => Ok(Resp::texto(404, "Campo não encontrado no leiaute.")),
    }
}

fn evento_gravar(e: &Estado, q: &Req, codigo: &str) -> Saida {
    let Some(ev) = catalogo::por_codigo(codigo) else { return Ok(Resp::texto(404, "")) };
    let mut c: Campos = q.form.iter().filter(|(k, _)| k != "csrf_token" && !k.starts_with('_')).cloned().collect();
    let id = Some(q.f("_id")).filter(|i| !i.is_empty());
    let vez = livre(e);
    if id.is_some() && vez.is_none() {
        let erros = vec![Problema::from(OCUPADO.to_string())];
        return formulario(e, Formulario { ev, campos: &c, id: id.unwrap_or_default(), erros });
    }
    match envio::gravar(&e.banco, ev, &mut c, id) {
        Ok(i) => {
            let a = certo(format!("{} conferido no XSD oficial e gravado na fila ({i}).", ev.codigo));
            let raiz = Req { query: vec![], cab: HeaderMap::new(), ..atual(q) };
            Ok(fila(e, &raiz, Some(a))?.com("HX-Push-Url", "/fila"))
        }
        Err(erros) => formulario(e, Formulario { ev, campos: &c, id: id.unwrap_or_default(), erros }),
    }
}

fn evento_editar(e: &Estado, q: &Req, id: &str, modo: &str) -> Saida {
    let Some(x) = bd(e.banco.evento(id))? else { return fila(e, q, Some(errado("Evento não encontrado."))) };
    let entregue = matches!(x.status.as_str(), "transmitido" | "aceito");
    let retifica = modo == "retificar";
    if id.starts_with(canteiro::PREFIXO) {
        return canteiro_tela(e, Some(errado("Evento do Canteiro Prime se corrige lá; depois busque de novo.")));
    }
    if retifica != (x.status == "aceito") || (entregue && !retifica) {
        return fila(e, q, Some(errado("Só evento ainda não entregue se corrige, e só evento aceito se retifica.")));
    }
    let Some(ev) = catalogo::por_codigo(&x.tipo) else { return fila(e, q, Some(errado("Tipo de evento desconhecido."))) };
    let l = envio::leiaute_de(ev)?;
    let mut c = match l.ler(&x.xml_gerado) {
        Ok(c) => c,
        Err(m) => return fila(e, q, Some(errado(format!("Não dá para abrir este XML na tela: {m}.")))),
    };
    if retifica {
        if l.parte("ideEvento/indRetif", 1).is_none() {
            return fila(e, q, Some(errado("Evento de tabela não se retifica: envie um novo com \"alteração\".")));
        }
        c.insert("ideEvento/indRetif".into(), "2".into());
        c.insert("ideEvento/nrRecibo".into(), x.recibo.clone());
    }
    let erros = if x.mensagem.is_empty() || retifica { vec![] } else { vec![Problema::from(x.mensagem.clone())] };
    formulario(e, Formulario { ev, campos: &c, id: if retifica { "" } else { id }, erros: if x.status == "rejeitado" { erros } else { vec![] } })
}

fn importar_xml(e: &Estado, q: &Req) -> Saida {
    let (mut n, mut erros) = (0, vec![]);
    for (_, nome, b) in q.arquivos.iter().filter(|a| a.0 == "arquivo_xml" && !a.2.is_empty()) {
        for r in envio::importar(&e.banco, &importador::texto(b)) {
            match r {
                Ok(_) => n += 1,
                Err(p) => erros.push(format!("{nome}: {}", envio::textos(&p))),
            }
        }
    }
    let a = Aviso {
        texto: if n == 0 && erros.is_empty() { "Escolha ao menos um arquivo XML.".into() } else { format!("{n} evento(s) importado(s), {} recusado(s).", erros.len()) },
        erro: n == 0 || !erros.is_empty(),
        detalhes: erros,
    };
    let raiz = Req { query: vec![], ..atual(q) };
    Ok(fila(e, &raiz, Some(a))?.com("HX-Push-Url", "/fila"))
}

// ---------------------------------------------------------------- fila

fn fila(e: &Estado, q: &Req, a: Option<Aviso>) -> Saida {
    let status = Some(q.q("status")).filter(|s| *s != "todos").unwrap_or_default();
    let (lista, total, pagina) = bd(e.banco.fila(status, q.q("q"), q.pagina()))?;
    let n = bd(e.banco.contagem())?;
    let filtros: Vec<Value> = [
        ("", "Todos"),
        ("pronto", "Prontos"),
        ("assinado", "Assinados"),
        ("transmitido", "Transmitidos"),
        ("aceito", "Aceitos"),
        ("rejeitado", "Com erro"),
        ("simulado", "Simulados"),
    ]
    .into_iter()
    .map(|(s, nome)| ctx! { status => s, nome, total => if s.is_empty() { n.values().sum::<i64>() } else { n.get(s).copied().unwrap_or(0) } })
    .collect();
    let base = format!("status={}&q={}", codificar(status), codificar(q.q("q")));
    let ctx = ctx! { lista, filtros, status, q => q.q("q"), paginas => paginas(total, pagina), base, n };
    tela(e, "fila.html", "Fila de Transmissão", "fila", a, ctx)
}

/// Depois de uma ação, a mesma tela em que a pessoa estava.
fn voltar(e: &Estado, q: &Req, a: Aviso) -> Saida {
    let de = atual(q);
    if de.caminho == "canteiro" { canteiro_tela(e, Some(a)) } else { fila(e, &de, Some(a)) }
}

fn balanco(b: Balanco, oque: &str) -> Aviso {
    match (b.certos, b.erros.len()) {
        (0, 0) => errado(format!("Nenhum evento para {oque}.")),
        (n, 0) => certo(format!("{n} evento(s): {oque} concluído.")),
        (0, 1) => errado(b.erros.into_iter().next().unwrap_or_default()),
        (n, f) => Aviso { texto: format!("{n} evento(s) certos e {f} aviso(s) ao {oque}."), erro: true, detalhes: b.erros },
    }
}

fn agir(e: &Estado, q: &Req, acao: &str, lista: &[Evento]) -> Result<Aviso, String> {
    let _um_por_vez = e.envio.lock().unwrap_or_else(|x| x.into_inner());
    // Quem esperou a vez enxerga o que o pedido anterior já fez.
    let lista: Vec<Evento> = lista.iter().filter_map(|x| e.banco.evento(&x.id).ok().flatten()).collect();
    let cfg = bd(e.banco.config())?;
    let mut b = Balanco::default();
    let mut somar = |x: &Evento, r: Result<(), String>| match r {
        Ok(()) => b.certos += 1,
        Err(m) => b.erros.push(format!("{} {}: {m}", x.tipo, x.id)),
    };
    let oque = match acao {
        "validar" => {
            for x in &lista {
                if matches!(x.status.as_str(), "transmitido" | "aceito") {
                    somar(x, Err("o evento já foi entregue ao governo".into()));
                } else {
                    somar(x, envio::validar(&e.banco, x));
                }
            }
            "conferir"
        }
        "simular" => {
            for x in &lista {
                let r = envio::validar(&e.banco, x).and_then(|()| {
                    bd(e.banco.mudar(&x.id, &["pronto"], "simulado", "Simulação: conferido aqui, nada foi enviado ao governo.")).map(|_| ())
                });
                somar(x, r);
            }
            "simular"
        }
        "assinar" if !lista.is_empty() => match abrir(e, q) {
            Ok(c) => {
                lista.iter().for_each(|x| somar(x, envio::assinar(&e.banco, x, &c)));
                "assinar"
            }
            Err(m) => return Ok(errado(format!("Nada foi assinado: {m}."))),
        },
        "transmitir" => {
            b = envio::transmitir(&e.banco, &cfg, &lista, || abrir(e, q));
            "transmitir"
        }
        "recibo" if !lista.is_empty() => match abrir(e, q) {
            Ok(c) => {
                b = envio::consultar(&e.banco, &lista, &c);
                "consultar o recibo"
            }
            Err(m) => return Ok(errado(format!("Recibo não consultado: {m}."))),
        },
        _ => "tratar",
    };
    Ok(balanco(b, oque))
}

const OCUPADO: &str = "Há um envio em andamento. Nada foi alterado: espere terminar e tente de novo.";

/// Excluir ou corrigir no meio de um envio perderia o recibo do que o governo já recebeu.
fn livre(e: &Estado) -> Option<std::sync::MutexGuard<'_, ()>> {
    match e.envio.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(g)) => Some(g.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// Saída para quando a resposta do governo não chegou: a pessoa confere no portal e diz o que viu.
fn resolver(e: &Estado, q: &Req, id: &str, acao: &str) -> Saida {
    let Some(_vez) = livre(e) else { return voltar(e, q, errado(OCUPADO)) };
    let a = if acao == "liberar" {
        let p = bd(e.banco.evento(id))?.map_or(String::new(), |x| x.protocolo);
        let m = format!("Liberado para novo envio. O protocolo anterior era {p}.");
        match bd(e.banco.mudar(id, &["transmitido"], "assinado", &m))? {
            true => certo("Evento liberado para novo envio."),
            false => errado("Só evento aguardando recibo pode ser liberado."),
        }
    } else {
        let r = q.f("recibo");
        let mut partes = r.split('.');
        let num = |p: Option<&str>, n: usize| p.is_some_and(|p| p.len() == n && p.bytes().all(|b| b.is_ascii_digit()));
        let ok = partes.next() == Some("1") && num(partes.next(), 1) && num(partes.next(), 19) && partes.next().is_none();
        if !ok {
            errado("Recibo inválido. Ele tem a forma 1.N.0000000000000000000, com 19 algarismos no fim.")
        } else if bd(e.banco.gravar_recibo(id, r))? {
            certo("Recibo gravado: evento aceito.")
        } else {
            errado("Só evento assinado ou aguardando recibo recebe recibo digitado.")
        }
    };
    voltar(e, q, a)
}

fn um(e: &Estado, q: &Req, id: &str, acao: &str) -> Saida {
    if matches!(acao, "liberar" | "recibo-digitado") {
        return resolver(e, q, id, acao);
    }
    if !matches!(acao, "validar" | "simular" | "assinar" | "transmitir" | "recibo") {
        return Ok(Resp::texto(404, "Página não encontrada."));
    }
    let a = match bd(e.banco.evento(id))? {
        Some(x) => agir(e, q, acao, &[x])?,
        None => errado("Evento não encontrado."),
    };
    voltar(e, q, a)
}

fn lote(e: &Estado, q: &Req, acao: &str) -> Saida {
    let status = match acao {
        "assinar" | "simular" => "pronto",
        "transmitir" => "assinado",
        "recibo" => "transmitido",
        _ => return Ok(Resp::texto(404, "Página não encontrada.")),
    };
    let lista = bd(e.banco.eventos_em(status))?;
    let a = agir(e, q, acao, &lista)?;
    voltar(e, q, a)
}

// ---------------------------------------------------------------- relatórios

fn relatorios(e: &Estado, q: &Req, a: Option<Aviso>) -> Saida {
    let per = q.q("periodo");
    let todos = bd(e.banco.retornos(per))?;
    let mut soma = std::collections::BTreeMap::<(std::cmp::Reverse<&str>, &str, &str), (i64, i64)>::new();
    for r in &todos {
        for (campo, v) in &r.valores {
            let s = soma.entry((std::cmp::Reverse(&r.per_apur), &r.tipo, campo)).or_default();
            *s = (s.0 + v, s.1 + 1);
        }
    }
    let resumo: Vec<Value> =
        soma.into_iter().map(|((p, tipo, campo), (total, n))| ctx! { periodo => p.0, tipo, campo, total, n }).collect();
    let total = todos.len() as i64;
    let pagina = banco::pagina_valida(q.pagina(), total);
    let lista: Vec<_> = todos.iter().skip(((pagina - 1) * POR_PAGINA) as usize).take(POR_PAGINA as usize).collect();
    let ctx = ctx! {
        resumo, lista, periodo => per, periodos => bd(e.banco.periodos())?, paginas => paginas(total, pagina),
        base => format!("periodo={}", codificar(per)), tipos => importador::TOTALIZADORES.map(|t| t.1),
    };
    tela(e, "relatorios.html", "Relatórios", "relatorios", a, ctx)
}

fn importar_retorno(e: &Estado, q: &Req) -> Saida {
    let (mut n, mut erros) = (0, vec![]);
    for (_, nome, b) in q.arquivos.iter().filter(|a| !a.2.is_empty()) {
        match importador::retornos(b) {
            Ok(l) => {
                bd(e.banco.salvar_retornos(&l))?;
                n += l.len();
            }
            Err(m) => erros.push(format!("{nome}: {m}")),
        }
    }
    let a = Aviso { texto: format!("{n} totalizador(es) importado(s), {} arquivo(s) recusado(s).", erros.len()), erro: n == 0 || !erros.is_empty(), detalhes: erros };
    relatorios(e, &atual(q), Some(a))
}

fn exportar(e: &Estado, q: &Req) -> Saida {
    let mut w = csv::WriterBuilder::new().delimiter(b';').from_writer(b"\xEF\xBB\xBF".to_vec());
    let mut l = |r: [&str; 7]| w.write_record(r).map_err(|e| e.to_string());
    l(["periodo", "evento", "cpf", "matricula", "recibo", "campo", "valor"])?;
    for r in bd(e.banco.retornos(q.q("periodo")))? {
        // Planilha executaria como fórmula um texto que começa assim.
        let seguro = |s: &str| if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
        let (per, cpf, mat, rec) = (seguro(&r.per_apur), seguro(&r.cpf), seguro(&r.matricula), seguro(&r.recibo));
        for (campo, v) in &r.valores {
            l([&per, importador::nome_totalizador(&r.tipo), &cpf, &mat, &rec, campo, &banco::decimal(*v).replace('.', ",")])?;
        }
    }
    let b = w.into_inner().map_err(|e| e.to_string())?;
    Ok(Resp::novo(200, "text/csv; charset=utf-8", b).baixar("totalizadores-esocial.csv"))
}

// ---------------------------------------------------------------- Canteiro Prime

fn canteiro_tela(e: &Estado, a: Option<Aviso>) -> Saida {
    let c = Canteiro::carregar(&e.dir);
    let ctx = ctx! { url => c.url, tem_token => !c.token.is_empty(), lista => bd(e.banco.do_canteiro())? };
    tela(e, "canteiro.html", "Canteiro Prime", "canteiro", a, ctx)
}

fn canteiro_config(e: &Estado, q: &Req) -> Saida {
    let mut c = Canteiro { url: q.f("url").trim_end_matches('/').into(), token: q.f("token").into() };
    if c.token.is_empty() {
        c.token = Canteiro::carregar(&e.dir).token;
    }
    let a = match c.validar().and_then(|()| c.salvar(&e.dir)) {
        Ok(()) => certo("Conexão gravada neste computador."),
        Err(m) => errado(m),
    };
    canteiro_tela(e, Some(a))
}

fn canteiro_buscar(e: &Estado) -> Saida {
    let pend = match Canteiro::carregar(&e.dir).pendentes() {
        Ok(p) => p,
        Err(m) => return canteiro_tela(e, Some(errado(m))),
    };
    let Some(_vez) = livre(e) else { return canteiro_tela(e, Some(errado(OCUPADO))) };
    let cfg = bd(e.banco.config())?;
    let (mut novos, mut mudou, mut tinha, mut outro, mut ruins) = (0, 0, 0, 0, 0);
    for p in &pend {
        let id_ok = !p.id.is_empty() && p.id.len() <= 80 && p.id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
        let Some(ev) = catalogo::por_codigo(&p.tipo).filter(|_| id_ok && !p.xml.trim().is_empty()) else {
            ruins += 1;
            continue;
        };
        if p.ambiente() != cfg.ambiente {
            outro += 1;
            continue;
        }
        let id = format!("{}{}", canteiro::PREFIXO, p.id);
        let campos = envio::leiaute_de(ev)?.ler(&p.xml).unwrap_or_default();
        let cpf = campos.get("ideVinculo/cpfTrab").map_or("", String::as_str);
        if bd(e.banco.inserir_evento(&id, ev.codigo, p.ambiente(), cpf, &p.xml))? {
            novos += 1;
            continue;
        }
        // Corrigido lá e ainda não enviado daqui: vale o novo. Com protocolo, o resultado precisa voltar antes.
        let velho = bd(e.banco.evento(&id))?.is_some_and(|x| x.protocolo.is_empty() && x.xml_gerado != p.xml);
        if velho && bd(e.banco.corrigir_evento(&id, ev.codigo, p.ambiente(), cpf, &p.xml))? { mudou += 1 } else { tinha += 1 }
    }
    let mut t = format!("{novos} evento(s) novo(s); {tinha} já estava(m) aqui.");
    if mudou > 0 {
        t += &format!(" {mudou} veio(vieram) corrigido(s) do Canteiro: assine de novo.");
    }
    if outro > 0 {
        t += &format!(" {outro} de outro ambiente do eSocial: troque em Empresa e Certificado.");
    }
    if ruins > 0 {
        t += &format!(" {ruins} veio(vieram) fora do formato.");
    }
    canteiro_tela(e, Some(if outro + ruins > 0 { errado(t) } else { certo(t) }))
}

fn canteiro_resultado(e: &Estado, id: &str) -> Saida {
    let (Some(x), Some(la)) = (bd(e.banco.evento(id))?, id.strip_prefix(canteiro::PREFIXO)) else {
        return canteiro_tela(e, Some(errado("Evento não encontrado.")));
    };
    let Some(_vez) = livre(e) else { return canteiro_tela(e, Some(errado(OCUPADO))) };
    let final_ = matches!(x.status.as_str(), "aceito" | "rejeitado");
    if x.protocolo.is_empty() || !(final_ || x.status == "transmitido") {
        let m = if x.status == "rejeitado" { format!("Reprovado na conferência, sem envio: {} Corrija no Canteiro e busque de novo.", x.mensagem) } else { "Este evento ainda não foi transmitido ao eSocial.".into() };
        return canteiro_tela(e, Some(errado(m)));
    }
    let r = Resultado { status: &x.status, protocolo: &x.protocolo, recibo: &x.recibo, mensagem: &x.mensagem };
    let a = match Canteiro::carregar(&e.dir).enviar(la, &r) {
        Ok(()) if !final_ => certo("O Canteiro já sabe que foi transmitido. Consulte o recibo e envie de novo."),
        Ok(()) => {
            bd(e.banco.excluir_evento(id))?; // entregue: o XML (dado de saúde) sai desta máquina
            certo("Resultado entregue ao Canteiro Prime; o XML saiu deste computador.")
        }
        Err(canteiro::Erro::Conflito) => {
            bd(e.banco.excluir_evento(id))?;
            errado("O Canteiro recusou (409): o evento foi cancelado ou já está finalizado lá. O XML saiu deste computador.")
        }
        Err(canteiro::Erro::Outro(m)) => errado(format!("Resultado não entregue, o evento continua aqui: {m}.")),
    };
    canteiro_tela(e, Some(a))
}
