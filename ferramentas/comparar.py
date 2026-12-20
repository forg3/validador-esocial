"""Confronta os roteiros de tests/plataforma.rs. Uso: comparar.py a.tsv b.tsv ... ; sai com erro se algum resultado diferir."""
import pathlib
import sys

casos = {p.stem: dict(l.split("\t", 1) for l in p.read_text(encoding="utf-8").splitlines()) for p in map(pathlib.Path, sys.argv[1:])}
nomes = list(casos)
assert len(nomes) > 1, "preciso de pelo menos dois roteiros"
chaves = list(dict.fromkeys(k for c in casos.values() for k in c))
linha = lambda *c: print("| " + " | ".join(c) + " |")

func = [k for k in chaves if not k.startswith("medida.")]
grupos = {}
difs = []
for k in func:
    v = {n: casos[n].get(k, "AUSENTE") for n in nomes}
    g = grupos.setdefault(k.split(".")[0], [0, 0])
    g[0] += 1
    if len(set(v.values())) > 1:
        g[1] += 1
        difs.append((k, v))

print(f"## {len(func)} verificações em {len(nomes)} sistemas, {len(difs)} diferenças\n")
linha("Grupo", "Verificações", "Diferenças")
linha(":--", "--:", "--:")
for g, (n, d) in grupos.items():
    linha(g, str(n), str(d))
print("\n## Medidas\n")
linha("Medida", *nomes)
linha(":--", *["--:"] * len(nomes))
for k in chaves:
    if k.startswith("medida."):
        linha(k[7:], *[casos[n].get(k, "") for n in nomes])
for k, v in difs:
    print(f"\n### DIFERENTE: {k}")
    for n in nomes:
        print(f"- {n}: {v[n][:300]}")
sys.exit(bool(difs))
