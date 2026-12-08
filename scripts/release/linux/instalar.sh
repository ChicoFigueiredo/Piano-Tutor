#!/usr/bin/env bash
# Instala o Piano Tutor para o usuário atual (sem sudo), a partir desta release pura.
#
# Uso: ./instalar.sh [--abrir] [--nao-fechar]
#   --abrir       abre o app ao fim (se ele estava aberto, já reabre sozinho)
#   --nao-fechar  não fecha o app aberto; a nova versão vale na próxima vez que ele abrir
#
# O que instala:
#   ~/.local/opt/piano-tutor/                 binário, ícone, Lições de fábrica (modelos), docs
#   ~/.local/bin/piano-tutor                  lançador (põe ~/.local/bin no PATH, onde fica o piper)
#   ~/.local/share/applications/piano-tutor.desktop   entrada no menu, com atalhos para as Lições
#   ~/.local/share/icons/hicolor/scalable/apps/piano-tutor.svg
#   ~/.local/share/piano-tutor/licoes/        pasta das Lições do usuário (criada se não existir)
#
# Nunca apaga nem sobrescreve dados do usuário (~/.local/share/piano-tutor).
set -euo pipefail

origem="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
abrir=0
fechar=1
for arg in "$@"; do
    case "$arg" in
        --abrir) abrir=1 ;;
        --nao-fechar) fechar=0 ;;
        -h | --ajuda | --help) awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "${BASH_SOURCE[0]}"; exit 0 ;;
        *) echo "Opção desconhecida: $arg (use --ajuda)" >&2; exit 2 ;;
    esac
done

[ -x "$origem/piano-tutor-app" ] || {
    echo "piano-tutor-app não encontrado em $origem: rode este script de dentro da release pura." >&2
    exit 1
}

dados_xdg="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/opt/piano-tutor"
bin="$HOME/.local/bin"
lancador="$bin/piano-tutor"
aplicacoes="$dados_xdg/applications"
icones="$dados_xdg/icons/hicolor/scalable/apps"
dados="$dados_xdg/piano-tutor"
licoes="$dados/licoes"

# 1. Bibliotecas do sistema: falha cedo se faltar alguma que o binário exige.
if command -v ldd >/dev/null 2>&1; then
    faltando="$(ldd "$origem/piano-tutor-app" 2>/dev/null | awk '/not found/ {print $1}' | sort -u)"
    if [ -n "$faltando" ]; then
        echo "Faltam bibliotecas do sistema para o Piano Tutor:" >&2
        echo "$faltando" | sed 's/^/  /' >&2
        echo "No Ubuntu/Kubuntu, instale com: sudo apt install libasound2t64 libxkbcommon0 libgl1" >&2
        exit 1
    fi
fi

# 2. Fecha o app aberto (para não haver duas versões ao mesmo tempo).
estava_aberto=0
if pids="$(pgrep -x piano-tutor-app)"; then
    estava_aberto=1
    if [ "$fechar" -eq 1 ]; then
        echo "==> Fechando o Piano Tutor aberto (pid $(echo $pids))"
        kill $pids 2>/dev/null || true
        for _ in $(seq 1 20); do
            pgrep -x piano-tutor-app >/dev/null || break
            sleep 0.5
        done
        if pgrep -x piano-tutor-app >/dev/null; then
            echo "    O app não fechou em 10 s; a nova versão vale quando ele for reaberto." >&2
        fi
    else
        echo "==> O Piano Tutor está aberto; a nova versão vale na próxima vez que ele abrir."
    fi
fi

# 3. Arquivos do aplicativo. O binário entra por renomeação, que funciona mesmo com o
#    antigo ainda em execução.
echo "==> Instalando em $app"
mkdir -p "$app" "$bin" "$aplicacoes" "$icones" "$licoes"
install -m 755 "$origem/piano-tutor-app" "$app/.piano-tutor-app.novo"
mv -f "$app/.piano-tutor-app.novo" "$app/piano-tutor-app"
install -m 644 "$origem/piano-tutor.svg" "$app/piano-tutor.svg"
install -m 644 "$origem/piano-tutor.svg" "$icones/piano-tutor.svg"
for f in VERSAO README.md FORMATO-LICOES.md LICENSE-MIT LICENSE-APACHE; do
    if [ -f "$origem/$f" ]; then install -m 644 "$origem/$f" "$app/$f"; fi
done
install -m 755 "$origem/desinstalar.sh" "$app/desinstalar.sh"
# Os modelos ficam sem escrita (ver abaixo): devolve a escrita para poder trocá-los.
[ -d "$app/licoes-de-fabrica" ] && chmod -R u+w "$app/licoes-de-fabrica"
rm -rf "$app/licoes-de-fabrica"
cp -r "$origem/licoes-de-fabrica" "$app/licoes-de-fabrica"
chmod -R a-w "$app/licoes-de-fabrica" # são modelos: copiar para a pasta das Lições e editar lá

# 4. Lançador.
cat >"$lancador" <<EOF
#!/bin/sh
# Piano Tutor (instalado por instalar.sh da release pura; ver $app/VERSAO)
export PATH="\$HOME/.local/bin:\$PATH"
exec "$app/piano-tutor-app" "\$@"
EOF
chmod 755 "$lancador"

# 5. Entrada no menu de aplicativos, com atalhos para as Lições (botão direito no ícone).
cat >"$aplicacoes/piano-tutor.desktop" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Piano Tutor
GenericName=Professor de piano
Comment=Ouve o teclado MIDI e ensina piano com Lições, Cursos e partituras
Exec="$lancador"
Icon=piano-tutor
StartupWMClass=piano-tutor
Terminal=false
Categories=Education;Music;Audio;
Keywords=piano;música;midi;lições;partitura;
Actions=minhas-licoes;licoes-de-fabrica;

[Desktop Action minhas-licoes]
Name=Abrir a pasta das minhas Lições
Exec=xdg-open "$licoes"

[Desktop Action licoes-de-fabrica]
Name=Ver as Lições de fábrica (modelos)
Exec=xdg-open "$app/licoes-de-fabrica"
EOF

# 6. Pasta das Lições do usuário: o app lê os .toml daqui e eles substituem a Lição de
#    fábrica de mesmo id. O LEIA-ME só é criado se ainda não existir.
if [ ! -e "$licoes/LEIA-ME.md" ]; then
    sed -e "s#{{LICOES_DE_FABRICA}}#$app/licoes-de-fabrica#g" \
        -e "s#{{FORMATO}}#$app/FORMATO-LICOES.md#g" \
        "$origem/LEIA-ME-licoes.md" >"$licoes/LEIA-ME.md"
fi

# 7. Atualiza os caches do menu (cada ambiente usa o seu; os ausentes são ignorados).
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$aplicacoes" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 &&
    gtk-update-icon-cache -q -t "$dados_xdg/icons/hicolor" 2>/dev/null || true
for k in kbuildsycoca6 kbuildsycoca5; do
    if command -v "$k" >/dev/null 2>&1; then
        "$k" >/dev/null 2>&1 || true
        break
    fi
done

echo "    $(head -n 1 "$app/VERSAO" 2>/dev/null) | $(sed -n 's/^commit: //p' "$app/VERSAO" 2>/dev/null)"
echo "    Menu: Piano Tutor | terminal: piano-tutor"
echo "    Suas Lições: $licoes"

# 8. Recursos opcionais: avisa o que não está presente, sem impedir a instalação.
# (grep sem -q: com pipefail, o -q sai no primeiro acerto e o SIGPIPE do ldconfig vira falha.)
if command -v ldconfig >/dev/null 2>&1 && ! ldconfig -p 2>/dev/null | grep 'libmpv\.so' >/dev/null; then
    echo "    Aviso: libmpv ausente; vídeos dos Cursos não tocam (sudo apt install libmpv2)."
fi
if ! PATH="$HOME/.local/bin:$PATH" command -v piper >/dev/null 2>&1; then
    echo "    Aviso: piper ausente; o Professor falante fica mudo."
fi
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "    Aviso: $bin não está no PATH; pelo terminal, use $lancador." ;;
esac

# 9. Reabre se estava aberto (ou se pediram --abrir).
if [ "$abrir" -eq 1 ] || { [ "$estava_aberto" -eq 1 ] && [ "$fechar" -eq 1 ]; }; then
    # Fora de uma sessão gráfica (ex.: via SSH), tenta a sessão do próprio usuário.
    if [ -z "${WAYLAND_DISPLAY:-}" ] && [ -z "${DISPLAY:-}" ]; then
        export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
        [ -S "$XDG_RUNTIME_DIR/wayland-0" ] && export WAYLAND_DISPLAY=wayland-0
        [ -S /tmp/.X11-unix/X0 ] && export DISPLAY=:0
    fi
    echo "==> Abrindo o Piano Tutor"
    setsid -f "$lancador" >/dev/null 2>&1 </dev/null
fi
echo "Pronto."
