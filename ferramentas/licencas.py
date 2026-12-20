#!/usr/bin/env python3
"""Junta as licenças do que vai dentro do executável. Uso: licencas.py > dist/LICENCAS-TERCEIROS.txt"""
import json
import pathlib
import subprocess
import sys

sys.stdout.reconfigure(encoding="utf-8", newline="\n")
raiz = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=raiz, encoding="utf-8"))
print("Programas de terceiros incluídos no Validador eSocial.\n")
print("=== libxml2 ===\n" + (raiz / "nativo/libxml2/Copyright").read_text(encoding="utf-8"))
print("=== htmx 1 (0BSD) ===\nhttps://github.com/bigskysoftware/htmx\n")
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["name"] == "validador-esocial":
        continue
    pasta = pathlib.Path(p["manifest_path"]).parent
    print(f"=== {p['name']} {p['version']} ({p['license']}) ===\n{p['repository'] or ''}\n")
    arquivos = [a for a in sorted(pasta.iterdir()) if a.is_file() and a.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE"))]
    if p["name"] == "openssl-src":
        arquivos.append(pasta / "openssl/LICENSE.txt")
    for a in arquivos:
        print(a.read_text(encoding="utf-8", errors="replace"))
