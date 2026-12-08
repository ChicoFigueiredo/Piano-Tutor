#!/usr/bin/env bash
# Compila, gera a release pura e instala o Piano Tutor como aplicativo, conforme a plataforma.
# Uso: scripts/release.sh [comando] [opções]   (ver scripts/release/linux.sh --ajuda)
#
# Por plataforma:
#   Linux   -> scripts/release/linux.sh   (pronto)
#   macOS   -> ainda não; por ora use scripts/empacotar-app-macos.sh (gera o .app, sem instalar)
#   Windows -> ainda não
set -euo pipefail

raiz="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

case "$(uname -s)" in
    Linux)
        exec "$raiz/scripts/release/linux.sh" "$@"
        ;;
    Darwin)
        echo "macOS: o instalador ainda não existe. Por ora, gere o .app com:" >&2
        echo "  scripts/empacotar-app-macos.sh" >&2
        exit 1
        ;;
    MINGW* | MSYS* | CYGWIN*)
        echo "Windows: o instalador ainda não existe." >&2
        exit 1
        ;;
    *)
        echo "Plataforma não suportada: $(uname -s)" >&2
        exit 1
        ;;
esac
