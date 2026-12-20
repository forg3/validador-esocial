#!/bin/sh
# Abre o programa instalado, espera a tela de entrada e fecha. Uso: experimentar.sh <executável> [versão]
set -eu
[ -z "${2:-}" ] || [ "$("$1" -versao | tr -d '\r')" = "$2" ]
pasta=$(mktemp -d)
"$1" -sem-navegador -porta 8765 -dados "$pasta" > "$pasta/saida.txt" 2>&1 &
pid=$!
n=0
until curl -fs http://localhost:8765/login | grep -q csrf_token; do
  n=$((n + 1))
  [ $n -lt 60 ] || { cat "$pasta/saida.txt"; exit 1; }
  sleep 0.5
done
grep -q 'SENHA DE ACESSO' "$pasta/saida.txt"
kill $pid
echo "abriu: $1"
