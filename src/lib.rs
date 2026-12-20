//! Validador eSocial: gera, valida, assina e transmite eventos no computador de quem usa.
pub mod assinatura;
pub mod auth;
pub mod banco;
pub mod canteiro;
pub mod catalogo;
pub mod certificado;
pub mod documento;
pub mod envio;
pub mod governo;
pub mod http;
pub mod importador;
pub mod leiaute;
pub mod regras;
pub mod tabelas;
pub mod web;
pub mod xml;

use std::path::Path;

pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

/// Só o dono lê. No Windows a pasta do usuário já é fechada aos outros.
pub fn privado(caminho: &Path, pasta: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = if pasta { 0o700 } else { 0o600 };
        let _ = std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(modo));
    }
    #[cfg(not(unix))]
    let _ = (caminho, pasta);
}

/// Grava ao lado e troca: queda no meio não deixa o arquivo pela metade.
pub fn gravar_privado(caminho: &Path, dados: &[u8]) -> Result<(), String> {
    let erro = |e: std::io::Error| format!("não consegui gravar {}: {e}", caminho.display());
    if let Some(p) = caminho.parent() {
        std::fs::create_dir_all(p).map_err(erro)?;
        privado(p, true);
    }
    let tmp = caminho.with_extension("novo");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&tmp).map_err(erro)?;
    std::io::Write::write_all(&mut f, dados).and_then(|()| f.sync_all()).map_err(erro)?;
    drop(f);
    std::fs::rename(&tmp, caminho).map_err(erro)
}
