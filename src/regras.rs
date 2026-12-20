//! Regras do leiaute que o XSD não expressa. Só entram as que dá para conferir sem consultar o governo.
use crate::documento::{cnpj_valido, cpf_valido};
use crate::leiaute::{Campos, Leiaute, Tipo};
use crate::tabelas;
use chrono::NaiveDate;

/// Códigos da Tabela 27 que exigem `obsProc`.
const PEDE_OBS: [&str; 14] = [
    "0583", "0998", "0999", "1128", "1230", "1992", "1993", "1994", "1995", "1996", "1997", "1998", "1999", "9999",
];
/// Códigos da Tabela 24 que exigem `dscAgNoc`.
const PEDE_DESCRICAO: [&str; 18] = [
    "01.01.001", "01.02.001", "01.03.001", "01.04.001", "01.05.001", "01.06.001", "01.07.001", "01.08.001",
    "01.09.001", "01.10.001", "01.12.001", "01.13.001", "01.14.001", "01.15.001", "01.16.001", "01.17.001",
    "01.18.001", "05.01.001",
];
const SEM_RISCO: &str = "09.01.001";

struct Conf<'a> {
    c: &'a Campos,
    erros: Vec<String>,
}

impl Conf<'_> {
    fn v(&self, k: &str) -> &str {
        self.c.get(k).map_or("", |v| v.trim())
    }
    fn exige(&mut self, se: bool, k: &str, motivo: &str) {
        if se && self.v(k).is_empty() {
            self.erros.push(format!("{}: obrigatório quando {motivo}", curto(k)));
        }
    }
    fn proibe(&mut self, se: bool, k: &str, motivo: &str) {
        if se && !self.v(k).is_empty() {
            self.erros.push(format!("{}: não informar quando {motivo}", curto(k)));
        }
    }
    fn exclusivo(&mut self, se: bool, k: &str, motivo: &str) {
        self.exige(se, k, motivo);
        self.proibe(!se, k, &format!("não for o caso de {motivo}"));
    }
    /// Grupos repetidos: `base[N]`.
    fn itens(&self, base: &str) -> Vec<String> {
        let p = format!("{base}[");
        let mut v: Vec<String> = self
            .c
            .keys()
            .filter(|k| k.starts_with(&p))
            .filter_map(|k| Some(k[..p.len() + k[p.len()..].find(']')? + 1].to_string()))
            .collect();
        v.dedup();
        v.sort();
        v.dedup();
        v
    }
    fn grupo(&self, base: &str) -> bool {
        let (a, b) = (format!("{base}/"), format!("{base}["));
        self.c.keys().any(|k| k == base || k.starts_with(&a) || k.starts_with(&b))
    }
    fn erro(&mut self, se: bool, m: &str) {
        if se {
            self.erros.push(m.into());
        }
    }
}

fn curto(k: &str) -> &str {
    k.rsplit('/').next().unwrap_or(k)
}

pub fn conferir(l: &Leiaute, campos: &Campos, hoje: NaiveDate) -> Vec<String> {
    let mut f = Conf { c: campos, erros: vec![] };
    let hoje = hoje.format("%Y-%m-%d").to_string();
    for (no, caminho, v) in l.preenchidos(campos) {
        let n = no.nome.as_str();
        if n.starts_with("cpf") && v.len() == 11 && !cpf_valido(v) {
            f.erros.push(format!("{n}: o CPF {v} não existe (dígito verificador)"));
        }
        if (n.starts_with("cnpj") || n == "nrInsc") && v.len() == 14 && !caminho.starts_with("ideEmpregador") {
            let tipo = format!("{}/tpInsc", caminho.rsplit_once('/').map_or("", |x| x.0));
            let outro = n == "nrInsc" && !matches!(f.v(&tipo), "1" | "");
            f.erro(!outro && !cnpj_valido(v), &format!("{n}: o CNPJ {v} não existe (dígito verificador)"));
        }
        if let Tipo::Campo(c) = &no.tipo
            && let Some(t) = &c.tabela
            && tabelas::descricao(t, v).is_none()
            && !(n == "codAgntCausador" && tabelas::descricao("15", v).is_some())
            // A CBO muda fora do leiaute; código novo não pode travar o envio.
            && t != "CBO"
        {
            f.erros.push(format!("{n}: o código \"{v}\" não está na Tabela {t} do eSocial"));
        }
    }
    match l.tag.as_str() {
        "evtCAT" => cat(&mut f, &hoje),
        "evtMonit" => aso(&mut f, &hoje),
        "evtExpRisco" => exposicao(&mut f),
        "evtInfoEmpregador" => empregador(&mut f),
        "evtAdmissao" => admissao(&mut f),
        "evtAltContratual" => {
            let dia = f.v("altContratual/dtAlteracao").to_string();
            jornada(&mut f, "altContratual/vinculo/infoContrato", &dia);
        }
        _ => {}
    }
    let retif = f.v("ideEvento/indRetif").to_string();
    f.exige(retif == "2", "ideEvento/nrRecibo", "o evento é retificação");
    f.proibe(retif == "1", "ideEvento/nrRecibo", "o evento é original");
    f.erros
}

fn cat(f: &mut Conf, hoje: &str) {
    let g = |f: &Conf, k: &str| f.v(&format!("cat/{k}")).to_string();
    let (acid, tp, cat, obito) = (g(f, "dtAcid"), g(f, "tpAcid"), g(f, "tpCat"), g(f, "indCatObito"));
    f.erro(acid.as_str() > hoje, "dtAcid: a data do acidente está no futuro");
    let com_hora = tp == "1" || (tp == "3" && acid.as_str() >= "2022-01-26");
    f.exige(com_hora, "cat/hrAcid", "o acidente é típico ou de trajeto");
    f.exige(tp == "1" || (tp == "3" && acid.as_str() >= "2022-07-20"), "cat/hrsTrabAntesAcid", "o acidente é típico ou de trajeto");
    for k in ["cat/hrAcid", "cat/hrsTrabAntesAcid"] {
        f.proibe(tp == "2", k, "é doença ocupacional");
    }
    f.erro(cat == "3" && obito == "N", "indCatObito: CAT de comunicação de óbito exige S");
    f.erro(cat == "2" && obito == "S", "indCatObito: CAT de reabertura exige N");
    f.exclusivo(obito == "S", "cat/dtObito", "houve óbito");
    let dt = g(f, "dtObito");
    f.erro(!dt.is_empty() && (dt < acid || dt.as_str() > hoje), "dtObito: fora do intervalo entre o acidente e hoje");
    if acid.as_str() >= "2023-01-16" {
        f.exige(true, "cat/ultDiaTrab", "o acidente é de 16/01/2023 em diante");
        f.exige(true, "cat/houveAfast", "o acidente é de 16/01/2023 em diante");
    }
    f.erro(g(f, "ultDiaTrab").as_str() > hoje, "ultDiaTrab: a data está no futuro");
    let local = g(f, "localAcidente/tpLocal");
    let l = local.as_str();
    let no_brasil = matches!(l, "1" | "3" | "4" | "5");
    f.exige(matches!(l, "1" | "3" | "5"), "cat/localAcidente/cep", "o local é no Brasil");
    for k in ["cat/localAcidente/codMunic", "cat/localAcidente/uf"] {
        f.exige(no_brasil, k, "o local é no Brasil");
    }
    for k in ["cat/localAcidente/cep", "cat/localAcidente/codMunic", "cat/localAcidente/uf"] {
        f.proibe(l == "2", k, "o local é no exterior");
    }
    for k in ["cat/localAcidente/pais", "cat/localAcidente/codPostal"] {
        if !l.is_empty() {
            f.exclusivo(l == "2", k, "acidente no exterior");
        }
    }
    let pj = f.v("ideEmpregador/tpInsc") == "1";
    f.erro(
        pj && matches!(l, "1" | "3") && !f.grupo("cat/localAcidente/ideLocalAcid"),
        "ideLocalAcid: informe o estabelecimento ou a obra do acidente",
    );
    let at = g(f, "atestado/dtAtendimento");
    f.erro(!at.is_empty() && (at < acid || at.as_str() > hoje), "dtAtendimento: fora do intervalo entre o acidente e hoje");
    f.erro(obito == "S" && g(f, "atestado/indAfast") == "S", "indAfast: deve ser N quando houve óbito");
    let oc = g(f, "atestado/emitente/ideOC");
    f.exige(matches!(oc.as_str(), "1" | "2"), "cat/atestado/emitente/ufOC", "o emitente é do CRM ou do CRO");
    f.erro(matches!(cat.as_str(), "2" | "3") && !f.grupo("cat/catOrigem"), "catOrigem: informe o recibo da CAT anterior");
    f.erro(cat == "1" && f.grupo("cat/catOrigem"), "catOrigem: não informar em CAT inicial");
}

fn aso(f: &mut Conf, hoje: &str) {
    let dt = f.v("exMedOcup/aso/dtAso").to_string();
    f.erro(dt.as_str() > hoje, "dtAso: a data do ASO está no futuro");
    for e in f.itens("exMedOcup/aso/exame") {
        let p = f.v(&format!("{e}/procRealizado")).to_string();
        f.exige(PEDE_OBS.contains(&p.as_str()), &format!("{e}/obsProc"), &format!("o procedimento é {p}"));
        f.exige(p == "0281", &format!("{e}/ordExame"), "o procedimento é 0281 (audiometria)");
        let d = f.v(&format!("{e}/dtExm")).to_string();
        f.erro(!dt.is_empty() && d > dt, &format!("dtExm: o exame de {d} é posterior ao ASO"));
    }
}

fn exposicao(f: &mut Conf) {
    let ag = f.itens("infoExpRisco/agNoc");
    let ini = f.v("infoExpRisco/dtIniCondicao").to_string();
    let mut algum = false;
    for a in &ag {
        let k = |c: &str| format!("{a}/{c}");
        let cod = f.v(&k("codAgNoc")).to_string();
        if cod.is_empty() {
            continue;
        }
        let sem = cod == SEM_RISCO;
        algum |= !sem;
        f.erro(sem && ag.len() > 1, "codAgNoc: 09.01.001 (ausência de risco) não pode vir junto de outro agente");
        f.exige(PEDE_DESCRICAO.contains(&cod.as_str()), &k("dscAgNoc"), &format!("o agente é {cod}"));
        f.proibe(sem && ini.as_str() >= "2024-04-22", &k("dscAgNoc"), "não há agente nocivo");
        f.exclusivo(!sem, &k("tpAval"), "haver agente nocivo");
        let quant = f.v(&k("tpAval")) == "1";
        for c in ["intConc", "unMed", "tecMedicao"] {
            f.exclusivo(quant, &k(c), "avaliação quantitativa");
        }
        f.exclusivo(quant && matches!(cod.as_str(), "01.18.001" | "02.01.014"), &k("limTol"), "sílica ou calor quantitativo");
        f.exige(cod == "05.01.001" && ini.as_str() >= "2024-01-22", &k("nrProcJud"), "o agente é 05.01.001");
        f.proibe(cod != "05.01.001", &k("nrProcJud"), "o agente não é 05.01.001");
        let epc = f.grupo(&k("epcEpi"));
        f.erro(sem && epc, "epcEpi: não informar quando não há agente nocivo");
        f.erro(!sem && !epc, &format!("epcEpi: informe EPC e EPI do agente {cod}"));
        if epc {
            f.exclusivo(f.v(&k("epcEpi/utilizEPC")) == "2", &k("epcEpi/eficEpc"), "EPC implementado");
            let usa = f.v(&k("epcEpi/utilizEPI")) == "2";
            f.exclusivo(usa, &k("epcEpi/eficEpi"), "EPI utilizado");
            for g in ["epcEpi/epi", "epcEpi/epiCompl"] {
                let tem = f.grupo(&k(g));
                f.erro(usa && !tem, &format!("{}: obrigatório quando o EPI é utilizado", curto(g)));
                f.erro(!usa && tem, &format!("{}: não informar quando o EPI não é utilizado", curto(g)));
            }
        }
    }
    for r in f.itens("infoExpRisco/respReg") {
        for c in ["ideOC", "nrOC", "ufOC"] {
            f.exige(algum, &format!("{r}/{c}"), "há agente nocivo");
        }
        f.exclusivo(f.v(&format!("{r}/ideOC")) == "9", &format!("{r}/dscOC"), "outro órgão de classe");
    }
}

fn empregador(f: &mut Conf) {
    for g in ["inclusao", "alteracao"] {
        let ini = f.v(&format!("infoEmpregador/{g}/idePeriodo/iniValid")).to_string();
        let k = format!("infoEmpregador/{g}/infoCadastro/indOptRegEletron");
        f.proibe(ini.as_str() >= "2026-02", &k, "a validade começa em 02/2026 ou depois");
    }
}

/// NT 07/2026 e 08/2026: jornada e tempo parcial, conforme a data de referência do contrato.
fn jornada(f: &mut Conf, contrato: &str, dia: &str) {
    if !f.grupo(&format!("{contrato}/horContratual")) || dia.is_empty() {
        return;
    }
    let k = |c: &str| format!("{contrato}/horContratual/{c}");
    let (jor, parc) = (f.v(&k("tpJornada")).to_string(), f.v(&k("tmpParc")).to_string());
    let categ = f.v(&format!("{contrato}/codCateg")).to_string();
    let horas: f64 = f.v(&k("qtdHrsSem")).parse().unwrap_or(0.0);
    let nova: bool = jor.parse().is_ok_and(|j: u8| j >= 13);
    f.erro(nova && dia < "2026-12-01", &format!("tpJornada: {jor} só vale de 01/12/2026 em diante"));
    f.erro(
        !nova && dia >= "2026-12-16" && !matches!(jor.as_str(), "" | "2" | "7" | "9"),
        &format!("tpJornada: {jor} deixou de valer em 16/12/2026; use 2, 7, 9 ou de 13 a 19"),
    );
    f.erro(parc == "1" && categ != "104", "tmpParc: 1 só vale para empregado doméstico (categoria 104)");
    f.erro(matches!(parc.as_str(), "2" | "3") && categ == "104", "tmpParc: 2 e 3 não valem para empregado doméstico");
    if categ != "111" {
        f.exige(true, &k("qtdHrsSem"), "a categoria não é 111");
        f.exige(true, &k("horNoturno"), "a categoria não é 111");
    }
    if dia >= "2026-11-23" {
        f.erro(jor == "2" && !matches!(parc.as_str(), "" | "0"), "tmpParc: deve ser 0 na jornada 12x36");
        if let Some((_, max)) = [("1", 25.0), ("2", 30.0), ("3", 26.0)].iter().find(|(t, _)| *t == parc) {
            f.erro(horas > *max, &format!("qtdHrsSem: com este tempo parcial o máximo é {max} horas"));
        }
    }
}

fn admissao(f: &mut Conf) {
    let d = |f: &Conf, k: &str| f.v(&format!("vinculo/{k}")).to_string();
    let adm = d(f, "infoRegimeTrab/infoCeletista/dtAdm");
    let ref_cota = [&adm, &d(f, "sucessaoVinc/dtTransf"), &d(f, "mudancaCPF/dtAltCPF")].into_iter().max().cloned();
    let dia = ref_cota.clone().into_iter().chain([d(f, "transfDom/dtTransf")]).max().unwrap_or_default();
    jornada(f, "vinculo/infoContrato", &dia);
    f.proibe(
        ref_cota.unwrap_or_default().as_str() >= "2026-10-26",
        "trabalhador/infoDeficiencia/infoCota",
        "a admissão é de 26/10/2026 em diante",
    );
}
