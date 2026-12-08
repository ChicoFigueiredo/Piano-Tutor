#!/usr/bin/env bash
# Remove o Piano Tutor instalado por instalar.sh. Os dados do usuário ficam
# (~/.local/share/piano-tutor: perfis, progresso, Cursos, SoundFont e as suas Lições).
#
# Uso: desinstalar.sh
set -euo pipefail

dados_xdg="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$HOME/.local/opt/piano-tutor"
lancador="$HOME/.local/bin/piano-tutor"

if pids="$(pgrep -x piano-tutor-app)"; then
    echo "==> Fechando o Piano Tutor aberto (pid $(echo $pids))"
    kill $pids 2>/dev/null || true
fi

if [ -d "$app/licoes-de-fabrica" ]; then
    chmod -R u+w "$app/licoes-de-fabrica"
fi
rm -rf "$app"
# Só apaga o lançador se for o nosso.
if [ -f "$lancador" ] && grep -q 'opt/piano-tutor/piano-tutor-app' "$lancador"; then
    rm -f "$lancador"
fi
rm -f "$dados_xdg/applications/piano-tutor.desktop" \
    "$dados_xdg/icons/hicolor/scalable/apps/piano-tutor.svg"
command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database -q "$dados_xdg/applications" || true

echo "Piano Tutor removido. Seus dados continuam em $dados_xdg/piano-tutor."
