#!/bin/sh
# Lanzador de BrainHUD para sh (Git Bash en Windows, macOS, Linux).
# Los hooks pasan «args \; . brainhud.exe args» para servir también en PowerShell:
# aquí se descarta todo desde el «;».
dir=$(cd "$(dirname "$0")" && pwd)
n=0
for a in "$@"; do
  [ "$a" = ";" ] && break
  n=$((n + 1))
done
i=0
for a in "$@"; do
  shift
  i=$((i + 1))
  [ "$i" -le "$n" ] && set -- "$@" "$a"
done
if [ -x "$dir/brainhud.exe" ]; then
  exec "$dir/brainhud.exe" "$@"
elif [ -x "$dir/brainhud" ]; then
  exec "$dir/brainhud" "$@"
fi

# Sin binario: es la primera vez (un clon o un plugin recién instalado).
# Al abrir una sesión se compila solo, en segundo plano, si hay Rust; si no, se explica qué falta.
contexto() {
  printf '{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"%s"}}\n' "$1"
}
if [ "$1" = "hook" ] && [ "$2" = "inicio" ]; then
  raiz=$(cd "$dir/.." && pwd)
  marca="$dir/.compilando"
  if [ -f "$marca" ] && [ -z "$(find "$marca" -mmin +30 2>/dev/null)" ]; then
    contexto "BrainHUD se está compilando por primera vez (puede tardar unos minutos); estará listo en la próxima sesión."
  elif command -v cargo >/dev/null 2>&1; then
    : > "$marca"
    ( sh "$raiz/herramientas/construir.sh" > "$dir/compilar.log" 2>&1; rm -f "$marca" ) </dev/null >/dev/null 2>&1 &
    contexto "BrainHUD recién instalado: se está compilando en segundo plano (unos minutos; registro en $dir/compilar.log). Cuando termine, la próxima sesión ya tendrá memoria y búsqueda de código. Avísale al usuario en una línea."
  else
    contexto "BrainHUD está instalado pero le falta su programa y no encontré Rust para compilarlo. Dile al usuario en dos líneas que instale Rust desde https://rustup.rs y corra: sh \\\"$raiz/herramientas/construir.sh\\\" (o que use una versión publicada que ya trae el binario en bin/)."
  fi
  exit 0
fi
if [ "$1" = "hook" ]; then
  exit 0
fi
echo "brainhud: falta el binario; corre herramientas/construir.sh (necesita Rust: https://rustup.rs)" >&2
exit 1
