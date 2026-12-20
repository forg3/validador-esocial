use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use validador_esocial::{VERSAO, auth::Auth, banco::Banco, privado, web, xml};

const AJUDA: &str = "\
Validador eSocial

  -porta N          porta da tela (padrão 8000)
  -dados PASTA      onde ficam o banco e o certificado
  -senha SENHA      define a senha de acesso (ou variável ESOCIAL_SENHA)
  -host ENDEREÇO    endereço de escuta (padrão 127.0.0.1)
  -sem-navegador    não abre o navegador
  -versao           mostra a versão";

struct Opcoes {
    porta: u16,
    dados: PathBuf,
    senha: Option<String>,
    host: String,
    navegador: bool,
}

/// `./dados`, se existir, continua valendo: é onde a versão em Go gravava.
fn pasta_padrao() -> PathBuf {
    let local = PathBuf::from("dados");
    if local.join("esocial.db").is_file() {
        return local;
    }
    let var = |v: &str| std::env::var_os(v).filter(|x| !x.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    let pasta = base.map_or(local, |b| b.join("validador-esocial"));
    // O MSI da 1.x gravava na pasta do programa, onde o usuário comum não escreve.
    for v in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(antiga) = var(v).filter(|_| cfg!(windows)).map(|p| p.join("Validador eSocial").join("dados")) else { continue };
        if antiga.join("esocial.db").is_file() && !pasta.join("esocial.db").exists() {
            match validador_esocial::trazer_dados(&antiga, &pasta) {
                Ok(()) => println!("Dados da versão anterior copiados de {}.", antiga.display()),
                Err(e) => eprintln!("Não consegui copiar os dados da versão anterior, em {}: {e}", antiga.display()),
            }
        }
    }
    pasta
}

fn opcoes() -> Result<Option<Opcoes>, String> {
    let senha = std::env::var("ESOCIAL_SENHA").ok().filter(|s| !s.is_empty());
    let mut o = Opcoes { porta: 8000, dados: PathBuf::new(), senha, host: "127.0.0.1".into(), navegador: true };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        let (nome, junto) = x.split_once('=').map_or((x.as_str(), None), |(n, v)| (n, Some(v.to_string())));
        let mut valor = || junto.clone().or_else(|| a.next()).ok_or_else(|| format!("faltou o valor de {nome}"));
        match nome.trim_start_matches('-') {
            "porta" => o.porta = valor()?.parse().map_err(|_| "porta inválida")?,
            "dados" => o.dados = valor()?.into(),
            "senha" => o.senha = Some(valor()?).filter(|s| !s.is_empty()),
            "host" => o.host = valor()?,
            "sem-navegador" => o.navegador = junto.as_deref() == Some("false"),
            "versao" | "version" => {
                println!("{VERSAO}");
                return Ok(None);
            }
            "h" | "help" | "ajuda" => {
                println!("{AJUDA}");
                return Ok(None);
            }
            _ => return Err(format!("opção desconhecida: {x}\n\n{AJUDA}")),
        }
    }
    if o.dados.as_os_str().is_empty() {
        o.dados = pasta_padrao();
    }
    Ok(Some(o))
}

fn abrir_navegador(url: &str) {
    let (prog, args): (_, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    // O filho é esperado à parte para não virar processo zumbi.
    if let Ok(mut f) = std::process::Command::new(prog).args(args).arg(url).spawn() {
        std::thread::spawn(move || f.wait());
    }
}

async fn parar() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut t) => tokio::select! { () = ctrl_c => {}, _ = t.recv() => {} },
            Err(_) => ctrl_c.await,
        }
    }
    #[cfg(not(unix))]
    ctrl_c.await;
}

fn rodar(o: Opcoes) -> Result<(), String> {
    let pasta = |e| format!("não consegui usar a pasta {}: {e}", o.dados.display());
    std::fs::create_dir_all(&o.dados).map_err(pasta)?;
    let dados = std::path::absolute(&o.dados).map_err(pasta)?;
    privado(&dados, true);
    let arquivo = dados.join("esocial.db");
    let banco = Banco::abrir(&arquivo).map_err(|e| format!("não consegui abrir o banco {}: {e}", arquivo.display()))?;
    let auth = Auth::novo(&dados, o.senha.as_deref(), &o.host)?;
    let senha = auth.senha_inicial.clone();
    xml::iniciar();
    let app = web::aplicacao(Arc::new(web::Estado::novo(banco, auth, dados.clone())?));
    let url = format!("http://localhost:{}", o.porta);
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    let r = rt.block_on(async {
        let l = tokio::net::TcpListener::bind((o.host.trim_matches(['[', ']']), o.porta)).await.map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                format!("a porta {} já está em uso. O programa já está aberto em {url}? Se não, use -porta 8001", o.porta)
            }
            _ => format!("não consegui abrir a porta {}: {e}", o.porta),
        })?;
        println!("Validador eSocial {VERSAO}\n  Tela:  {url}\n  Dados: {}", dados.display());
        if !matches!(o.host.as_str(), "127.0.0.1" | "localhost" | "::1") {
            println!("  ATENÇÃO: aberto para a rede em {} sem criptografia.", o.host);
        }
        if let Some(s) = senha {
            println!("\n  SENHA DE ACESSO: {s}\n  Anote: ela não aparece de novo. Para trocar, abra com -senha \"NOVA SENHA\".\n");
        }
        println!("  Ctrl+C encerra.");
        if o.navegador {
            abrir_navegador(&url);
        }
        axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(parar())
            .await
            .map_err(|e| e.to_string())
    });
    rt.shutdown_timeout(std::time::Duration::from_secs(5));
    r
}

fn main() -> ExitCode {
    match opcoes().and_then(|o| o.map_or(Ok(()), rodar)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(m) => {
            eprintln!("Erro: {m}");
            // Aberto com dois cliques no Windows, a janela fecharia antes da leitura.
            if cfg!(windows) && std::env::args().len() == 1 {
                eprintln!("Tecle Enter para fechar.");
                let _ = std::io::stdin().read_line(&mut String::new());
            }
            ExitCode::FAILURE
        }
    }
}
