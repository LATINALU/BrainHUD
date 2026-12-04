#!/bin/sh
# Compila BrainHUD en modo release y deja el binario en bin/ (donde lo buscan el plugin, los hooks y el MCP).
set -e
cd "$(dirname "$0")/.."
cargo build --release
if [ -f target/release/brainhud.exe ]; then
  cp -f target/release/brainhud.exe bin/brainhud.exe
else
  cp -f target/release/brainhud bin/brainhud
fi
echo "Listo: bin/"
