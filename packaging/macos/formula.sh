#!/bin/sh
# Escreve a fórmula do Homebrew. Uso: formula.sh <versão> <endereço base> <pasta com os .tar.gz>
set -eu
sha() { shasum -a 256 "$3/validador-esocial-$1-$2.tar.gz" | cut -d' ' -f1; }
caso() { printf '    on_%s do\n      url "%s/validador-esocial-%s-%s.tar.gz"\n      sha256 "%s"\n    end\n' "$1" "$4" "$3" "$2" "$(sha "$3" "$2" "$5")"; }
cat <<F
class ValidadorEsocial < Formula
  desc "Gera, valida, assina e transmite eventos do eSocial"
  homepage "https://github.com/forg3/validador-esocial"
  version "$1"
  license "MIT"

  on_macos do
$(caso arm macos-arm64 "$@")
$(caso intel macos-amd64 "$@")
  end
  on_linux do
$(caso arm linux-arm64 "$@")
$(caso intel linux-amd64 "$@")
  end

  def install
    bin.install "validador-esocial"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/validador-esocial -versao")
  end
end
F
