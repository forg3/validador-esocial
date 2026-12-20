//! SQLite local. Mesmo esquema da versão em Go: o banco antigo abre sem conversão.
use chrono::Local;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub type Res<T> = rusqlite::Result<T>;
pub const POR_PAGINA: i64 = 50;

pub struct Banco(Mutex<Connection>);

#[derive(Debug, Clone, Default, Serialize)]
pub struct Config {
    pub razao_social: String,
    /// CNPJ, ou CPF quando o empregador é pessoa física.
    pub cnpj: String,
    pub ambiente: i64,
    pub certificado_path: String,
    pub certificado_valido_ate: String,
    pub modo_transmissao: String,
}

impl Config {
    pub fn real(&self) -> bool {
        self.modo_transmissao == "real"
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Colaborador {
    pub id: String,
    pub nome: String,
    pub cpf: String,
    pub matricula: String,
    pub cargo: String,
    pub cbo: String,
    pub data_admissao: String,
    pub setor: String,
}

/// O XML só vem em `evento`; a lista não o carrega.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Evento {
    pub id: String,
    pub tipo: String,
    pub nome: String,
    pub cpf: String,
    pub ambiente: i64,
    pub status: String,
    pub protocolo: String,
    pub recibo: String,
    pub mensagem: String,
    pub criado_em: String,
    pub atualizado_em: String,
    #[serde(skip)]
    pub xml_gerado: String,
    #[serde(skip)]
    pub xml_assinado: String,
}

impl Evento {
    pub fn xml(&self) -> &str {
        if self.xml_assinado.is_empty() { &self.xml_gerado } else { &self.xml_assinado }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Perfil {
    pub id: String,
    pub razao_social: String,
    pub cnpj: String,
    pub ambiente: i64,
    pub certificado_valido_ate: String,
    pub ativo: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Retorno {
    pub id: String,
    pub tipo: String,
    pub per_apur: String,
    pub cpf: String,
    pub matricula: String,
    pub recibo: String,
    /// Campo monetário → soma em centavos.
    pub valores: BTreeMap<String, i64>,
}

pub fn agora() -> String {
    Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

pub fn novo_id(prefixo: &str) -> String {
    let mut b = [0u8; 12];
    openssl::rand::rand_bytes(&mut b).expect("sem fonte de aleatoriedade");
    b.iter().fold(format!("{prefixo}-"), |s, x| s + &format!("{x:02x}"))
}

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS configuracao (
    id TEXT PRIMARY KEY, razao_social TEXT NOT NULL DEFAULT '', cnpj TEXT NOT NULL DEFAULT '',
    ambiente INTEGER NOT NULL DEFAULT 2, tipo_certificado TEXT NOT NULL DEFAULT 'A1',
    certificado_path TEXT NOT NULL DEFAULT '', certificado_valido_ate TEXT, atualizado_em TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS colaborador (
    id TEXT PRIMARY KEY, nome TEXT NOT NULL, cpf TEXT NOT NULL UNIQUE, matricula TEXT NOT NULL DEFAULT '',
    cargo TEXT NOT NULL DEFAULT '', cbo TEXT NOT NULL DEFAULT '', data_admissao TEXT NOT NULL DEFAULT '',
    setor TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'ativo', criado_em TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS evento (
    id TEXT PRIMARY KEY, tipo TEXT NOT NULL, colaborador_id TEXT, ambiente INTEGER NOT NULL DEFAULT 2,
    status TEXT NOT NULL DEFAULT 'pronto', xml_gerado TEXT NOT NULL, xml_assinado TEXT NOT NULL DEFAULT '',
    protocolo TEXT NOT NULL DEFAULT '', recibo TEXT NOT NULL DEFAULT '', mensagem_retorno TEXT NOT NULL DEFAULT '',
    criado_em TEXT NOT NULL, atualizado_em TEXT NOT NULL,
    FOREIGN KEY (colaborador_id) REFERENCES colaborador(id) ON DELETE SET NULL);
CREATE TABLE IF NOT EXISTS retorno_totalizacao (
    id TEXT PRIMARY KEY, tipo TEXT NOT NULL, descricao_tipo TEXT NOT NULL DEFAULT '', per_apur TEXT NOT NULL DEFAULT '',
    cpf_trab TEXT NOT NULL DEFAULT '', matricula TEXT NOT NULL DEFAULT '', nr_recibo TEXT NOT NULL DEFAULT '',
    valores TEXT NOT NULL DEFAULT '{}', total_centavos INTEGER NOT NULL DEFAULT 0, importado_em TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS perfil_empresa (
    id TEXT PRIMARY KEY, razao_social TEXT NOT NULL DEFAULT '', cnpj TEXT NOT NULL DEFAULT '',
    ambiente INTEGER NOT NULL DEFAULT 2, tipo_certificado TEXT NOT NULL DEFAULT 'A1',
    certificado_path TEXT NOT NULL DEFAULT '', certificado_valido_ate TEXT NOT NULL DEFAULT '',
    procurador_nome TEXT NOT NULL DEFAULT '', procurador_doc TEXT NOT NULL DEFAULT '', ativo INTEGER NOT NULL DEFAULT 0,
    criado_em TEXT NOT NULL, atualizado_em TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_retorno_per_apur ON retorno_totalizacao (per_apur);
CREATE INDEX IF NOT EXISTS idx_retorno_cpf ON retorno_totalizacao (cpf_trab);
CREATE UNIQUE INDEX IF NOT EXISTS idx_perfil_cnpj ON perfil_empresa (cnpj);
CREATE INDEX IF NOT EXISTS idx_evento_criado ON evento (criado_em);
CREATE INDEX IF NOT EXISTS idx_evento_status ON evento (status, criado_em);
CREATE INDEX IF NOT EXISTS idx_evento_protocolo ON evento (protocolo);
CREATE INDEX IF NOT EXISTS idx_evento_colaborador ON evento (colaborador_id);
CREATE INDEX IF NOT EXISTS idx_colaborador_nome ON colaborador (nome);
";

const COLS: &str = "e.id, e.tipo, COALESCE(c.nome,''), COALESCE(c.cpf,''), e.ambiente, e.status, e.protocolo, e.recibo,
    e.mensagem_retorno, e.criado_em, e.atualizado_em";
const DE: &str = "FROM evento e LEFT JOIN colaborador c ON c.id = e.colaborador_id";

fn evento_de(r: &Row) -> Res<Evento> {
    Ok(Evento {
        id: r.get(0)?,
        tipo: r.get(1)?,
        nome: r.get(2)?,
        cpf: r.get(3)?,
        ambiente: r.get(4)?,
        status: r.get(5)?,
        protocolo: r.get(6)?,
        recibo: r.get(7)?,
        mensagem: r.get(8)?,
        criado_em: r.get(9)?,
        atualizado_em: r.get(10)?,
        ..Default::default()
    })
}

fn evento_com_xml(r: &Row) -> Res<Evento> {
    Ok(Evento { xml_gerado: r.get(11)?, xml_assinado: r.get(12)?, ..evento_de(r)? })
}

fn colaborador_de(r: &Row) -> Res<Colaborador> {
    Ok(Colaborador {
        id: r.get(0)?,
        nome: r.get(1)?,
        cpf: r.get(2)?,
        matricula: r.get(3)?,
        cargo: r.get(4)?,
        cbo: r.get(5)?,
        data_admissao: r.get(6)?,
        setor: r.get(7)?,
    })
}

/// `%` e `_` digitados na busca valem como texto.
fn curinga(q: &str) -> String {
    format!("%{}%", q.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// Página pedida, limitada ao que existe.
pub fn pagina_valida(pagina: i64, total: i64) -> i64 {
    pagina.clamp(1, ((total + POR_PAGINA - 1) / POR_PAGINA).max(1))
}

impl Banco {
    pub fn abrir(arquivo: &Path) -> Res<Banco> {
        let c = Connection::open(arquivo)?;
        // secure_delete: o que sai da fila (dado de saúde) não fica no arquivo.
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA secure_delete=ON;",
        )?;
        crate::privado(arquivo, false);
        c.execute_batch(ESQUEMA)?;
        let tem: bool = c.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('configuracao') WHERE name = 'modo_transmissao'",
            [],
            |r| r.get(0),
        )?;
        if !tem {
            c.execute_batch("ALTER TABLE configuracao ADD COLUMN modo_transmissao TEXT NOT NULL DEFAULT 'simulado'")?;
        }
        let b = Banco(Mutex::new(c));
        // Quem só usava a tela de configuração ainda não tem a empresa na lista.
        let cfg = b.config()?;
        if !cfg.cnpj.is_empty() {
            b.salvar_config(&cfg)?;
        }
        Ok(b)
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn config(&self) -> Res<Config> {
        let c = self.c().query_row(
            "SELECT razao_social, cnpj, ambiente, certificado_path, COALESCE(certificado_valido_ate,''), modo_transmissao
             FROM configuracao WHERE id = 'config'",
            [],
            |r| {
                Ok(Config {
                    razao_social: r.get(0)?,
                    cnpj: r.get(1)?,
                    ambiente: r.get(2)?,
                    certificado_path: r.get(3)?,
                    certificado_valido_ate: r.get(4)?,
                    modo_transmissao: r.get(5)?,
                })
            },
        );
        Ok(c.optional()?.unwrap_or(Config { ambiente: 2, modo_transmissao: "simulado".into(), ..Default::default() }))
    }

    /// Grava a empresa em uso e mantém a lista de empresas igual a ela.
    pub fn salvar_config(&self, c: &Config) -> Res<()> {
        let mut g = self.c();
        let t = g.transaction()?;
        let modo = if c.real() { "real" } else { "simulado" };
        t.execute(
            "INSERT INTO configuracao (id, razao_social, cnpj, ambiente, certificado_path, certificado_valido_ate, atualizado_em, modo_transmissao)
             VALUES ('config', ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET razao_social=?1, cnpj=?2, ambiente=?3, certificado_path=?4,
                certificado_valido_ate=?5, atualizado_em=?6, modo_transmissao=?7, tipo_certificado='A1'",
            params![c.razao_social, c.cnpj, c.ambiente, c.certificado_path, c.certificado_valido_ate, agora(), modo],
        )?;
        t.execute("UPDATE perfil_empresa SET ativo = 0 WHERE ativo = 1 AND cnpj <> ?1", [&c.cnpj])?;
        t.execute(
            "INSERT INTO perfil_empresa (id, razao_social, cnpj, ambiente, certificado_path, certificado_valido_ate, ativo, criado_em, atualizado_em)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)
             ON CONFLICT(cnpj) DO UPDATE SET razao_social=?2, ambiente=?4, certificado_path=?5, certificado_valido_ate=?6,
                ativo=1, atualizado_em=?7",
            params![novo_id("perfil"), c.razao_social, c.cnpj, c.ambiente, c.certificado_path, c.certificado_valido_ate, agora()],
        )?;
        t.commit()
    }

    pub fn perfis(&self) -> Res<Vec<Perfil>> {
        self.c()
            .prepare("SELECT id, razao_social, cnpj, ambiente, certificado_valido_ate, ativo FROM perfil_empresa ORDER BY ativo DESC, razao_social")?
            .query_map([], |r| {
                Ok(Perfil {
                    id: r.get(0)?,
                    razao_social: r.get(1)?,
                    cnpj: r.get(2)?,
                    ambiente: r.get(3)?,
                    certificado_valido_ate: r.get(4)?,
                    ativo: r.get(5)?,
                })
            })?
            .collect()
    }

    /// Dados de uma empresa da lista, prontos para virar a empresa em uso.
    pub fn config_do_perfil(&self, coluna_cnpj: bool, chave: &str) -> Res<Option<Config>> {
        let modo = self.config()?.modo_transmissao;
        let onde = if coluna_cnpj { "cnpj" } else { "id" };
        self.c()
            .query_row(
                &format!("SELECT razao_social, cnpj, ambiente, certificado_path, certificado_valido_ate FROM perfil_empresa WHERE {onde} = ?1"),
                [chave],
                |r| {
                    Ok(Config {
                        razao_social: r.get(0)?,
                        cnpj: r.get(1)?,
                        ambiente: r.get(2)?,
                        certificado_path: r.get(3)?,
                        certificado_valido_ate: r.get(4)?,
                        modo_transmissao: modo,
                    })
                },
            )
            .optional()
    }

    pub fn excluir_perfil(&self, id: &str) -> Res<bool> {
        Ok(self.c().execute("DELETE FROM perfil_empresa WHERE id = ?1 AND ativo = 0", [id])? > 0)
    }

    pub fn colaboradores(&self, q: &str, pagina: i64) -> Res<(Vec<Colaborador>, i64, i64)> {
        let c = self.c();
        let d = crate::documento::digitos(q);
        let so_numeros = !d.is_empty() && q.chars().all(|c| c.is_ascii_digit() || ".- ".contains(c));
        let cpf = curinga(if so_numeros { &d } else { q });
        let onde = "WHERE ?1 = '%%' OR nome LIKE ?1 ESCAPE '\\' OR matricula LIKE ?1 ESCAPE '\\' OR cargo LIKE ?1 ESCAPE '\\' OR cpf LIKE ?2 ESCAPE '\\'";
        let total = c.query_row(&format!("SELECT COUNT(*) FROM colaborador {onde}"), params![curinga(q), cpf], |r| r.get(0))?;
        let pagina = pagina_valida(pagina, total);
        let lista = c
            .prepare(&format!(
                "SELECT id, nome, cpf, matricula, cargo, cbo, data_admissao, setor FROM colaborador {onde} ORDER BY nome, id LIMIT ?3 OFFSET ?4"
            ))?
            .query_map(params![curinga(q), cpf, POR_PAGINA, (pagina - 1) * POR_PAGINA], colaborador_de)?
            .collect::<Res<_>>()?;
        Ok((lista, total, pagina))
    }

    pub fn colaborador(&self, id: &str) -> Res<Option<Colaborador>> {
        self.c()
            .query_row(
                "SELECT id, nome, cpf, matricula, cargo, cbo, data_admissao, setor FROM colaborador WHERE id = ?1",
                [id],
                colaborador_de,
            )
            .optional()
    }

    /// Quem já existe (mesmo CPF) é atualizado; campo vazio não apaga o que estava gravado.
    pub fn salvar_colaboradores(&self, lista: &[Colaborador]) -> Res<()> {
        let mut g = self.c();
        let t = g.transaction()?;
        {
            let mut s = t.prepare(
                "INSERT INTO colaborador (id, nome, cpf, matricula, cargo, cbo, data_admissao, setor, status, criado_em)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'ativo', ?9)
                 ON CONFLICT(cpf) DO UPDATE SET nome = ?2, status = 'ativo',
                    matricula = COALESCE(NULLIF(?4,''), matricula), cargo = COALESCE(NULLIF(?5,''), cargo),
                    cbo = COALESCE(NULLIF(?6,''), cbo), data_admissao = COALESCE(NULLIF(?7,''), data_admissao),
                    setor = COALESCE(NULLIF(?8,''), setor)",
            )?;
            for c in lista {
                s.execute(params![novo_id("col"), c.nome, c.cpf, c.matricula, c.cargo, c.cbo, c.data_admissao, c.setor, agora()])?;
            }
        }
        t.commit()
    }

    pub fn excluir_colaborador(&self, id: &str) -> Res<()> {
        self.c().execute("DELETE FROM colaborador WHERE id = ?1", [id]).map(|_| ())
    }

    pub fn total_colaboradores(&self) -> Res<i64> {
        self.c().query_row("SELECT COUNT(*) FROM colaborador", [], |r| r.get(0))
    }

    /// Situação → quantidade.
    pub fn contagem(&self) -> Res<BTreeMap<String, i64>> {
        self.c()
            .prepare("SELECT status, COUNT(*) FROM evento GROUP BY status")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    pub fn fila(&self, status: &str, q: &str, pagina: i64) -> Res<(Vec<Evento>, i64, i64)> {
        let c = self.c();
        let mut cond = vec![];
        let mut p: Vec<String> = vec![];
        if !status.is_empty() {
            p.push(status.into());
            cond.push("e.status = ?1".to_string());
        }
        if !q.trim().is_empty() {
            p.push(curinga(q));
            let n = p.len();
            let campos = ["e.id", "e.tipo", "e.recibo", "e.protocolo", "c.nome", "c.cpf"];
            let ou: Vec<String> = campos.iter().map(|x| format!("{x} LIKE ?{n} ESCAPE '\\'")).collect();
            cond.push(format!("({})", ou.join(" OR ")));
        }
        let onde = if cond.is_empty() { String::new() } else { format!("WHERE {}", cond.join(" AND ")) };
        // Sem busca, a contagem não precisa da tabela de colaboradores.
        let de = if q.trim().is_empty() { "FROM evento e" } else { DE };
        let total = c.query_row(&format!("SELECT COUNT(*) {de} {onde}"), params_from_iter(&p), |r| r.get(0))?;
        let pagina = pagina_valida(pagina, total);
        let sql = format!(
            "SELECT {COLS} {DE} {onde} ORDER BY e.criado_em DESC, e.rowid DESC LIMIT {POR_PAGINA} OFFSET {}",
            (pagina - 1) * POR_PAGINA
        );
        let l = c.prepare(&sql)?.query_map(params_from_iter(&p), evento_de)?.collect::<Res<_>>()?;
        Ok((l, total, pagina))
    }

    pub fn recentes(&self, n: i64) -> Res<Vec<Evento>> {
        self.c()
            .prepare(&format!("SELECT {COLS} {DE} ORDER BY e.criado_em DESC, e.rowid DESC LIMIT ?1"))?
            .query_map([n], evento_de)?
            .collect()
    }

    pub fn do_canteiro(&self) -> Res<Vec<Evento>> {
        self.c()
            .prepare(&format!("SELECT {COLS} {DE} WHERE e.id LIKE 'cp-%' ORDER BY e.criado_em DESC, e.rowid DESC"))?
            .query_map([], evento_de)?
            .collect()
    }

    pub fn evento(&self, id: &str) -> Res<Option<Evento>> {
        self.c()
            .query_row(&format!("SELECT {COLS}, e.xml_gerado, e.xml_assinado {DE} WHERE e.id = ?1"), [id], evento_com_xml)
            .optional()
    }

    /// Com o XML, do mais antigo para o mais novo.
    pub fn eventos_em(&self, status: &str) -> Res<Vec<Evento>> {
        self.c()
            .prepare(&format!("SELECT {COLS}, e.xml_gerado, e.xml_assinado {DE} WHERE e.status = ?1 ORDER BY e.criado_em, e.rowid"))?
            .query_map([status], evento_com_xml)?
            .collect()
    }

    pub fn do_protocolo(&self, protocolo: &str) -> Res<Vec<Evento>> {
        self.c()
            .prepare(&format!("SELECT {COLS}, e.xml_gerado, e.xml_assinado {DE} WHERE e.protocolo = ?1 AND e.status = 'transmitido'"))?
            .query_map([protocolo], evento_com_xml)?
            .collect()
    }

    /// `false` se o Id já existe.
    pub fn inserir_evento(&self, id: &str, tipo: &str, ambiente: i64, cpf: &str, xml: &str) -> Res<bool> {
        let n = self.c().execute(
            "INSERT INTO evento (id, tipo, colaborador_id, ambiente, status, xml_gerado, criado_em, atualizado_em)
             VALUES (?1, ?2, (SELECT id FROM colaborador WHERE cpf = ?3), ?4, 'pronto', ?5, ?6, ?6) ON CONFLICT(id) DO NOTHING",
            params![id, tipo, cpf, ambiente, xml, agora()],
        )?;
        Ok(n > 0)
    }

    /// Troca o conteúdo e volta para "pronto". Evento já entregue ao governo não muda.
    pub fn corrigir_evento(&self, id: &str, tipo: &str, ambiente: i64, cpf: &str, xml: &str) -> Res<bool> {
        let n = self.c().execute(
            "UPDATE evento SET xml_gerado = ?2, xml_assinado = '', status = 'pronto', protocolo = '', recibo = '', mensagem_retorno = '',
                ambiente = ?3, colaborador_id = (SELECT id FROM colaborador WHERE cpf = ?4), atualizado_em = ?5
             WHERE id = ?1 AND tipo = ?6 AND status NOT IN ('transmitido', 'aceito')",
            params![id, xml, ambiente, cpf, agora(), tipo],
        )?;
        Ok(n > 0)
    }

    /// Muda a situação só se ela ainda for a esperada: dois cliques não passam por cima um do outro.
    pub fn mudar(&self, id: &str, de: &[&str], para: &str, mensagem: &str) -> Res<bool> {
        let onde = de.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(",");
        let n = self.c().execute(
            &format!("UPDATE evento SET status = ?2, mensagem_retorno = ?3, atualizado_em = ?4 WHERE id = ?1 AND status IN ({onde})"),
            params![id, para, mensagem, agora()],
        )?;
        Ok(n > 0)
    }

    pub fn gravar_assinatura(&self, id: &str, xml: &str) -> Res<bool> {
        let n = self.c().execute(
            "UPDATE evento SET status = 'assinado', xml_assinado = ?2, protocolo = '', mensagem_retorno = '', atualizado_em = ?3
             WHERE id = ?1 AND status NOT IN ('transmitido', 'aceito')",
            params![id, xml, agora()],
        )?;
        Ok(n > 0)
    }

    /// Quantos eventos ficaram com o protocolo.
    pub fn gravar_protocolo(&self, ids: &[&str], protocolo: &str, mensagem: &str) -> Res<usize> {
        let mut g = self.c();
        let t = g.transaction()?;
        let mut n = 0;
        for id in ids {
            n += t.execute(
                "UPDATE evento SET status = 'transmitido', protocolo = ?2, mensagem_retorno = ?3, atualizado_em = ?4 WHERE id = ?1",
                params![id, protocolo, mensagem, agora()],
            )?;
        }
        t.commit()?;
        Ok(n)
    }

    /// Volta para "assinado", pronto para enviar de novo.
    pub fn liberar(&self, id: &str) -> Res<bool> {
        let n = self.c().execute(
            "UPDATE evento SET status = 'assinado', mensagem_retorno = 'Liberado para novo envio. Protocolo anterior: ' || protocolo,
                protocolo = '', atualizado_em = ?2 WHERE id = ?1 AND status = 'transmitido'",
            params![id, agora()],
        )?;
        Ok(n > 0)
    }

    /// Recibo que a pessoa viu no portal do eSocial, quando a resposta não chegou aqui.
    pub fn gravar_recibo(&self, id: &str, recibo: &str) -> Res<bool> {
        let n = self.c().execute(
            "UPDATE evento SET status = 'aceito', recibo = ?2, mensagem_retorno = 'Recibo digitado a partir do portal do eSocial.',
                atualizado_em = ?3 WHERE id = ?1 AND status IN ('transmitido', 'assinado') AND xml_assinado <> ''",
            params![id, recibo, agora()],
        )?;
        Ok(n > 0)
    }

    pub fn gravar_resultado(&self, id: &str, aceito: bool, recibo: &str, mensagem: &str) -> Res<()> {
        self.c()
            .execute(
                "UPDATE evento SET status = ?2, recibo = ?3, mensagem_retorno = ?4, atualizado_em = ?5 WHERE id = ?1 AND status = 'transmitido'",
                params![id, if aceito { "aceito" } else { "rejeitado" }, recibo, mensagem, agora()],
            )
            .map(|_| ())
    }

    /// Evento transmitido e sem resposta não sai: o protocolo se perderia.
    pub fn excluir_evento(&self, id: &str) -> Res<bool> {
        Ok(self.c().execute("DELETE FROM evento WHERE id = ?1 AND status <> 'transmitido'", [id])? > 0)
    }

    pub fn salvar_retornos(&self, lista: &[Retorno]) -> Res<()> {
        let mut g = self.c();
        let t = g.transaction()?;
        for r in lista {
            // Importar o mesmo arquivo de novo troca o registro, não soma duas vezes.
            t.execute(
                "DELETE FROM retorno_totalizacao WHERE tipo = ?1 AND per_apur = ?2 AND cpf_trab = ?3 AND nr_recibo = ?4",
                params![r.tipo, r.per_apur, r.cpf, r.recibo],
            )?;
            let v: BTreeMap<&String, String> = r.valores.iter().map(|(k, c)| (k, decimal(*c))).collect();
            t.execute(
                "INSERT INTO retorno_totalizacao (id, tipo, per_apur, cpf_trab, matricula, nr_recibo, valores, importado_em)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![r.id, r.tipo, r.per_apur, r.cpf, r.matricula, r.recibo, serde_json::to_string(&v).unwrap_or_default(), agora()],
            )?;
        }
        t.commit()
    }

    pub fn retornos(&self, periodo: &str) -> Res<Vec<Retorno>> {
        self.c()
            .prepare(
                "SELECT id, tipo, per_apur, cpf_trab, matricula, nr_recibo, valores FROM retorno_totalizacao
                 WHERE ?1 = '' OR per_apur = ?1 ORDER BY per_apur DESC, tipo, cpf_trab, id",
            )?
            .query_map([periodo], |r| {
                let v: String = r.get(6)?;
                let v: BTreeMap<String, String> = serde_json::from_str(&v).unwrap_or_default();
                let mut valores = BTreeMap::new();
                for (k, x) in v {
                    // A versão em Go gravava repetições como "vrCpSeg#2".
                    let campo = k.split('#').next().unwrap_or(&k).to_string();
                    *valores.entry(campo).or_default() += centavos(&x).unwrap_or(0);
                }
                Ok(Retorno {
                    id: r.get(0)?,
                    tipo: r.get(1)?,
                    per_apur: r.get(2)?,
                    cpf: r.get(3)?,
                    matricula: r.get(4)?,
                    recibo: r.get(5)?,
                    valores,
                })
            })?
            .collect()
    }

    pub fn periodos(&self) -> Res<Vec<String>> {
        self.c()
            .prepare("SELECT DISTINCT per_apur FROM retorno_totalizacao WHERE per_apur <> '' ORDER BY per_apur DESC")?
            .query_map([], |r| r.get(0))?
            .collect()
    }

    pub fn excluir_retorno(&self, id: &str) -> Res<()> {
        self.c().execute("DELETE FROM retorno_totalizacao WHERE id = ?1", [id]).map(|_| ())
    }
}

/// "1500", "1500.5", "-10.00" e "1.500,00" em centavos.
pub fn centavos(v: &str) -> Option<i64> {
    let v = v.trim();
    let v = if v.contains(',') { v.replace('.', "").replace(',', ".") } else { v.to_string() };
    let (neg, v) = v.strip_prefix('-').map_or((false, v.as_str()), |r| (true, r));
    let (i, f) = v.split_once('.').unwrap_or((v, ""));
    if i.is_empty() || f.len() > 2 || !(i.to_string() + f).bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = i.parse::<i64>().ok()?.checked_mul(100)? + format!("{f:0<2}").parse::<i64>().ok()?;
    Some(if neg { -n } else { n })
}

pub fn decimal(c: i64) -> String {
    format!("{}{}.{:02}", if c < 0 { "-" } else { "" }, c.abs() / 100, c.abs() % 100)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn valores() {
        for (t, c) in [("1500", 150000), ("1500.5", 150050), ("-10.00", -1000), ("1.500,07", 150007), ("0.01", 1)] {
            assert_eq!(centavos(t), Some(c), "{t}");
        }
        assert_eq!(centavos("abc"), None);
        assert_eq!(decimal(-5), "-0.05");
    }

    #[test]
    fn paginas() {
        assert_eq!((pagina_valida(0, 0), pagina_valida(9, 101), pagina_valida(2, 100)), (1, 3, 2));
    }
}
