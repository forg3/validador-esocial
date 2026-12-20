-- Banco criado pela versão 1.4.0-alpha (Go), com dados fictícios. A senha de auth.json é "senha antiga".
BEGIN TRANSACTION;
CREATE TABLE colaborador (
		id TEXT PRIMARY KEY,
		nome TEXT NOT NULL,
		cpf TEXT NOT NULL UNIQUE,
		matricula TEXT NOT NULL DEFAULT '',
		cargo TEXT NOT NULL DEFAULT '',
		cbo TEXT NOT NULL DEFAULT '',
		data_admissao TEXT NOT NULL DEFAULT '',
		setor TEXT NOT NULL DEFAULT '',
		status TEXT NOT NULL DEFAULT 'ativo',
		criado_em TEXT NOT NULL
	);
INSERT INTO "colaborador" VALUES('colab-1','Maria Fictícia','11144477735','M1','Pedreira','715210','2024-01-10','Obra','ativo','2026-11-01T10:00:00-03:00');
CREATE TABLE configuracao (
		id TEXT PRIMARY KEY,
		razao_social TEXT NOT NULL DEFAULT '',
		cnpj TEXT NOT NULL DEFAULT '',
		ambiente INTEGER NOT NULL DEFAULT 2,
		tipo_certificado TEXT NOT NULL DEFAULT 'A1',
		certificado_path TEXT NOT NULL DEFAULT '',
		certificado_valido_ate TEXT,
		atualizado_em TEXT NOT NULL
	, modo_transmissao TEXT NOT NULL DEFAULT 'simulado');
INSERT INTO "configuracao" VALUES('config','CONSTRUTORA ANTIGA LTDA','11222333000181',2,'A1','','','2026-11-01T10:00:00-03:00','simulado');
CREATE TABLE evento (
		id TEXT PRIMARY KEY,
		tipo TEXT NOT NULL,
		colaborador_id TEXT,
		ambiente INTEGER NOT NULL DEFAULT 2,
		status TEXT NOT NULL DEFAULT 'pronto',
		xml_gerado TEXT NOT NULL,
		xml_assinado TEXT NOT NULL DEFAULT '',
		protocolo TEXT NOT NULL DEFAULT '',
		recibo TEXT NOT NULL DEFAULT '',
		mensagem_retorno TEXT NOT NULL DEFAULT '',
		criado_em TEXT NOT NULL,
		atualizado_em TEXT NOT NULL,
		FOREIGN KEY (colaborador_id) REFERENCES colaborador(id) ON DELETE SET NULL
	);
INSERT INTO "evento" VALUES('ID1112223330000002026110110000000001','S-2220','colab-1',2,'aceito','<eSocial/>','','1.2.202611.1','1.1.0000000000000000042','Sucesso','2026-11-01T10:00:00-03:00','2026-11-01T10:05:00-03:00');
INSERT INTO "evento" VALUES('evt-legado-1','S-2240','colab-1',2,'assinado','<eSocial/>','<eSocial/>','','','','2026-11-01T11:00:00-03:00','2026-11-01T11:05:00-03:00');
CREATE TABLE perfil_empresa (
		id TEXT PRIMARY KEY,
		razao_social TEXT NOT NULL DEFAULT '',
		cnpj TEXT NOT NULL DEFAULT '',
		ambiente INTEGER NOT NULL DEFAULT 2,
		tipo_certificado TEXT NOT NULL DEFAULT 'A1',
		certificado_path TEXT NOT NULL DEFAULT '',
		certificado_valido_ate TEXT NOT NULL DEFAULT '',
		procurador_nome TEXT NOT NULL DEFAULT '',
		procurador_doc TEXT NOT NULL DEFAULT '',
		ativo INTEGER NOT NULL DEFAULT 0,
		criado_em TEXT NOT NULL,
		atualizado_em TEXT NOT NULL
	);
CREATE TABLE retorno_totalizacao (
		id TEXT PRIMARY KEY,
		tipo TEXT NOT NULL,
		descricao_tipo TEXT NOT NULL DEFAULT '',
		per_apur TEXT NOT NULL DEFAULT '',
		cpf_trab TEXT NOT NULL DEFAULT '',
		matricula TEXT NOT NULL DEFAULT '',
		nr_recibo TEXT NOT NULL DEFAULT '',
		valores TEXT NOT NULL DEFAULT '{}',
		total_centavos INTEGER NOT NULL DEFAULT 0,
		importado_em TEXT NOT NULL
	);
INSERT INTO "retorno_totalizacao" VALUES('ret-1','evtBasesTrab','S-5001','2026-10','11144477735','M1','1.1.1','{"vrCpSeg":"100.00"}',10000,'2026-11-01T10:00:00-03:00');
CREATE INDEX idx_retorno_per_apur ON retorno_totalizacao (per_apur);
CREATE INDEX idx_retorno_cpf ON retorno_totalizacao (cpf_trab);
CREATE UNIQUE INDEX idx_perfil_cnpj ON perfil_empresa (cnpj);
COMMIT;
