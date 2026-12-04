"""Mide el contexto automático del hook `pedido` contra un banco de pedidos.

Uso: python herramientas/banco_contexto.py [ruta/brainhud.exe]

Corre sobre una COPIA de ~/.brainhud (no ensucia la actividad real) y reporta:
- ruido: pedidos de charla a los que se les agregó contexto,
- aciertos: pedidos con tema cuyo contexto trae la nota esperada,
- tokens: lo que se agregó en total (aprox. caracteres / 3,5).
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
binario = Path(sys.argv[1]) if len(sys.argv) > 1 else RAIZ / "target" / "release" / "brainhud.exe"
# El banco personal (con pedidos y notas propias) no va en el repo.
personal = Path(os.environ.get("BRAINHUD_BANCO", Path.home() / ".brainhud" / "banco_contexto.json"))
ruta_banco = personal if personal.exists() else RAIZ / "herramientas" / "banco_contexto.ejemplo.json"
banco = json.loads(ruta_banco.read_text(encoding="utf-8"))
print(f"banco: {ruta_banco}")

copia = Path(tempfile.mkdtemp(prefix="brainhud_banco_"))
for f in ("brainhud.db", "brainhud.db-wal", "brainhud.db-shm", "config.json"):
    src = Path.home() / ".brainhud" / f
    if src.exists():
        shutil.copy2(src, copia / f)
env = dict(os.environ, BRAINHUD_DATOS=str(copia), BRAINHUD_DEPURAR="1")

ruido = aciertos = temas = 0
total = 0
for i, caso in enumerate(banco["pedidos"]):
    entrada = json.dumps({"prompt": caso["p"], "session_id": f"banco-{i}", "cwd": str(Path.home())})
    r = subprocess.run([str(binario), "hook", "pedido"], input=entrada.encode(), capture_output=True, env=env)
    salida = r.stdout.decode("utf-8", "replace").strip()
    texto = ""
    if salida:
        try:
            texto = json.loads(salida)["hookSpecificOutput"]["additionalContext"]
        except Exception:
            texto = salida
    total += len(texto)
    tok = round(len(texto) / 3.5)
    if caso.get("callar"):
        ok = not texto
        ruido += 0 if ok else 1
        marca = "ok " if ok else "RUIDO"
    else:
        temas += 1
        ok = caso["espera"].lower() in texto.lower()
        aciertos += 1 if ok else 0
        marca = "ok " if ok else "FALTA"
    print(f"[{marca:5}] {tok:4} tok  {caso['p'][:60]}")
    if not ok or os.environ.get("TODO"):
        for l in r.stderr.decode("utf-8", "replace").splitlines():
            if l.startswith("brainhud pedido"):
                print("        " + l)
    if os.environ.get("VER") and texto:
        print("        " + texto.replace("\n", "\n        ")[:1500])

callar = sum(1 for c in banco["pedidos"] if c.get("callar"))
print(f"\nruido {ruido}/{callar}  ·  aciertos {aciertos}/{temas}  ·  {round(total / 3.5)} tokens agregados en total")
shutil.rmtree(copia, ignore_errors=True)
