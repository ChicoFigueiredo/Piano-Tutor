#!/usr/bin/env bash
# Piano Tutor no Linux: compila, gera a release pura (.tar.gz) e instala como aplicativo.
#
# Uso: scripts/release/linux.sh [comando] [opções]
#
# Comandos (sem comando = tudo):
#   tudo          compilar + pacote + instalar
#   compilar      cargo build --release do app
#   pacote        monta a release pura em target/release-pura/ (pasta e .tar.gz)
#   instalar      instala a release pura já montada (chama o instalar.sh dela)
#   desinstalar   remove o aplicativo; os dados e as Lições do usuário ficam
#
# Opções (repassadas ao instalar.sh):
#   --abrir       abre o app ao fim da instalação (se ele estava aberto, já reabre sozinho)
#   --nao-fechar  não fecha o app aberto; a troca vale na próxima vez que ele abrir
#
# A release pura é autossuficiente: copie o .tar.gz para outro PC Linux (mesma arquitetura),
# descompacte e rode ./instalar.sh. Instala só para o usuário (~/.local), sem sudo.
set -euo pipefail

raiz="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
modelos="$raiz/scripts/release/linux"
saida_base="$raiz/target/release-pura"
binario="$raiz/target/release/piano-tutor-app"

ajuda() { awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "${BASH_SOURCE[0]}"; }

if [ "$(uname -s)" != "Linux" ]; then
    echo "Este script é só para Linux (detectado: $(uname -s))." >&2
    exit 1
fi

comando="tudo"
case "${1:-}" in
    tudo | compilar | pacote | instalar | desinstalar) comando="$1"; shift ;;
    -h | --ajuda | --help) ajuda; exit 0 ;;
esac

versao="$(sed -n 's/^version = "\(.*\)"/\1/p' "$raiz/Cargo.toml" | head -n 1)"
arquitetura="$(uname -m)"
nome="piano-tutor-${versao}-linux-${arquitetura}"
pasta="$saida_base/$nome"

compilar() {
    echo "==> Compilando o Piano Tutor (release)"
    command -v cargo >/dev/null 2>&1 || {
        echo "cargo não encontrado. Rode antes: scripts/bootstrap-linux.sh --sim" >&2
        exit 1
    }
    (cd "$raiz" && cargo build --release --locked -p piano-tutor-app --bin piano-tutor-app)
}

pacote() {
    [ -x "$binario" ] || {
        echo "Binário não encontrado em $binario. Rode antes: $0 compilar" >&2
        exit 1
    }
    echo "==> Montando a release pura em $pasta"
    rm -rf "$pasta"
    mkdir -p "$pasta/licoes-de-fabrica"

    install -m 755 "$binario" "$pasta/piano-tutor-app"
    # Release pura: sem símbolos de depuração (o binário fica bem menor).
    if command -v strip >/dev/null 2>&1; then
        strip --strip-unneeded "$pasta/piano-tutor-app"
    fi
    install -m 644 "$raiz/assets/icones/piano-tutor.svg" "$pasta/piano-tutor.svg"
    install -m 755 "$modelos/instalar.sh" "$pasta/instalar.sh"
    install -m 755 "$modelos/desinstalar.sh" "$pasta/desinstalar.sh"
    install -m 644 "$modelos/LEIA-ME-licoes.md" "$pasta/LEIA-ME-licoes.md"
    install -m 644 "$raiz/docs/referencias/FORMATO-LICOES.md" "$pasta/FORMATO-LICOES.md"
    for f in README.md LICENSE-MIT LICENSE-APACHE; do
        install -m 644 "$raiz/$f" "$pasta/$f"
    done
    # Cópia legível das Lições de fábrica (as mesmas que já vão embutidas no binário),
    # para servir de modelo às Lições do usuário.
    (cd "$raiz/assets/licoes" && find . -name '*.toml' -print0 |
        while IFS= read -r -d '' f; do
            install -D -m 644 "$f" "$pasta/licoes-de-fabrica/$f"
        done)

    {
        echo "Piano Tutor $versao ($arquitetura)"
        echo "commit: $(git -C "$raiz" rev-parse --short HEAD 2>/dev/null || echo '?')"
        echo "branch: $(git -C "$raiz" branch --show-current 2>/dev/null || echo '?')"
        if [ -n "$(git -C "$raiz" status --porcelain 2>/dev/null)" ]; then
            echo "atenção: compilado com alterações não commitadas"
        fi
        echo "gerado em: $(date '+%Y-%m-%d %H:%M')"
    } >"$pasta/VERSAO"

    tar -C "$saida_base" -czf "$saida_base/$nome.tar.gz" "$nome"
    echo "    pasta:  $pasta"
    echo "    pacote: $saida_base/$nome.tar.gz ($(du -h "$saida_base/$nome.tar.gz" | cut -f1))"
}

instalar() {
    [ -x "$pasta/instalar.sh" ] || {
        echo "Release pura não encontrada em $pasta. Rode antes: $0 pacote" >&2
        exit 1
    }
    "$pasta/instalar.sh" "$@"
}

case "$comando" in
    compilar) compilar ;;
    pacote) pacote ;;
    instalar) instalar "$@" ;;
    desinstalar) "$modelos/desinstalar.sh" ;;
    tudo)
        compilar
        pacote
        instalar "$@"
        ;;
esac
