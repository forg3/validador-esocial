#!/usr/bin/env python3
"""Gera ativos/tabelas/esocial.json da página oficial de tabelas do leiaute.

Uso: python3 -I ferramentas/tabelas.py tabelas.html > ativos/tabelas/esocial.json
"""
import json, re, sys
from html.parser import HTMLParser


class Leitor(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tabelas, self.id, self.linha, self.celula, self.titulo = {}, None, None, None, None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "table":
            self.id = a.get("id") if re.fullmatch(r"\d\d", a.get("id") or "") else None
            if self.id:
                self.tabelas[self.id] = {"titulo": "", "linhas": []}
        elif tag == "tr":
            self.linha = []
        elif tag in ("td", "th") and self.linha is not None:
            self.celula = ""
        elif tag == "br" and self.celula is not None:
            self.celula += " "

    def handle_endtag(self, tag):
        if tag in ("td", "th") and self.celula is not None:
            self.linha.append(re.sub(r"\s+", " ", self.celula).strip())
            self.celula = None
        elif tag == "tr" and self.linha is not None:
            if self.id:
                self.tabelas[self.id]["linhas"].append(self.linha)
            self.linha = None

    def handle_data(self, d):
        if self.celula is not None:
            self.celula += d


p = Leitor()
p.feed(open(sys.argv[1], encoding="utf-8").read())
# Regras de compatibilidade e tabelas cujo código não é uma lista simples (a 04 combina FPAS e terceiros).
FORA = {"02", "04", "09", "11", "12", "22", "23"}
saida = {}
for n, t in sorted(p.tabelas.items()):
    if n in FORA:
        continue
    titulo = re.sub(r"^Tabela \d+ *[-–] *", "", t["linhas"][0][0])
    # O código é a primeira ou, quando a linha abre um grupo, a segunda célula.
    # Código repetido é o mesmo item com outra vigência: fica a última descrição.
    itens = {}
    for r in t["linhas"]:
        i = next((i for i, c in enumerate(r[:2]) if re.fullmatch(r"[\d.]+|[A-Z]{1,3}", c)), None)
        if i is not None and len(r) > i + 1:
            itens[r[i]] = r[i + 1]
    saida[n] = {"titulo": titulo, "itens": list(itens.items())}
json.dump(saida, sys.stdout, ensure_ascii=False, separators=(",", ":"))
