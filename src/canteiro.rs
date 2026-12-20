//! Cliente do Canteiro Prime: busca os eventos pendentes e devolve o recibo ou o erro. Não guarda o XML.
use crate::http::{Pedido, Resposta, pedir, url};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

/// Eventos do Canteiro entram na fila com este prefixo no Id.
pub const PREFIXO: &str = "cp-";
const ARQUIVO: &str = "canteiro.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Canteiro {
    pub url: String,
    pub token: String,
}

#[derive(Deserialize)]
pub struct Pendente {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tipo: String,
    #[serde(default)]
    pub ambiente: String,
    #[serde(default)]
    pub xml: String,
}

impl Pendente {
    pub fn ambiente(&self) -> i64 {
        if self.ambiente == "producao" { 1 } else { 2 }
    }
}

#[derive(Serialize)]
pub struct Resultado<'a> {
    pub status: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub protocolo: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub recibo: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub mensagem: &'a str,
}

pub enum Erro {
    /// Cancelado ou já finalizado lá: o XML pode sair daqui.
    Conflito,
    Outro(String),
}

impl Canteiro {
    pub fn carregar(dir: &Path) -> Canteiro {
        let mut c: Canteiro =
            std::fs::read(dir.join(ARQUIVO)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for (v, campo) in [("CANTEIRO_URL", &mut c.url), ("CANTEIRO_TOKEN", &mut c.token)] {
            if let Some(x) = std::env::var(v).ok().filter(|x| !x.is_empty()) {
                *campo = x;
            }
        }
        c.url = c.url.trim().trim_end_matches('/').into();
        c.token = c.token.trim().into();
        c
    }

    pub fn salvar(&self, dir: &Path) -> Result<(), String> {
        crate::gravar_privado(&dir.join(ARQUIVO), &serde_json::to_vec(self).map_err(|e| e.to_string())?)
    }

    pub fn validar(&self) -> Result<(), String> {
        let u = url(&self.url).filter(|_| !self.token.is_empty());
        let u = u.ok_or("Canteiro Prime não configurado: informe o endereço e o token do agente")?;
        let local = matches!(u.host.as_str(), "localhost" | "127.0.0.1" | "[::1]");
        if !u.tls && !local {
            return Err("o endereço do Canteiro Prime precisa começar com https://".into());
        }
        Ok(())
    }

    fn fazer(&self, metodo: &str, caminho: &str, corpo: &[u8]) -> Result<Resposta, Erro> {
        self.validar().map_err(Erro::Outro)?;
        let r = pedir(&Pedido {
            metodo,
            url: &format!("{}{caminho}", self.url),
            cabecalhos: &[
                ("Authorization", &format!("Bearer {}", self.token)),
                ("Accept", "application/json"),
                ("Content-Type", "application/json"),
            ],
            corpo,
            cert: None,
            prazo: Duration::from_secs(30),
        })
        .map_err(|e| Erro::Outro(format!("não foi possível falar com o Canteiro Prime: {e}")))?;
        match r.status {
            200..=299 => Ok(r),
            401 => Err(Erro::Outro("o Canteiro Prime recusou o token (inválido ou revogado): gere outro em /esocial/agente".into())),
            409 => Err(Erro::Conflito),
            s => Err(Erro::Outro(format!("o Canteiro Prime respondeu {s}"))),
        }
    }

    pub fn pendentes(&self) -> Result<Vec<Pendente>, String> {
        #[derive(Deserialize)]
        struct R {
            #[serde(default)]
            eventos: Option<Vec<Pendente>>,
        }
        match self.fazer("GET", "/esocial/api/pendentes", b"") {
            Ok(r) => serde_json::from_slice::<R>(&r.corpo)
                .map(|r| r.eventos.unwrap_or_default())
                .map_err(|_| "resposta do Canteiro Prime fora do formato esperado".into()),
            Err(Erro::Outro(e)) => Err(e),
            Err(Erro::Conflito) => Err("o Canteiro Prime recusou o pedido (409)".into()),
        }
    }

    /// Repetir o mesmo resultado é seguro: o Canteiro reconhece.
    pub fn enviar(&self, id: &str, r: &Resultado) -> Result<(), Erro> {
        let corpo = serde_json::to_vec(r).map_err(|e| Erro::Outro(e.to_string()))?;
        self.fazer("POST", &format!("/esocial/api/{}/resultado", crate::web::codificar(id)), &corpo).map(|_| ())
    }
}
