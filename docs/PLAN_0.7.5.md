# BrainHUD 0.7.5 — Plan maestro

**Para:** Ezequiel Alonso Valerio / TheosKek Software
**Fecha:** 2026-12-13 · **Base:** BrainHUD 0.7.1, 61 proyectos reales, remoto solo lectura verificado
**Decisión de Ezequiel:** la siguiente mejora es la **0.7.5** y contendrá todo. Él decide las versiones.
**Complemento:** [Reducir tiempos y costos de consulta aprovechando Rust](PLAN_RENDIMIENTO_0.7.5.md).
**Tesis:** tu memoria, en tu PC, con tu permiso. Todos tus agentes recuerdan lo mismo, y tú ves por qué.

---

## Principios no negociables

1. Local primero, sin nube obligatoria; todo funciona sin internet.
2. Con permiso explícito por carpeta, proyecto y agente. Nada se indexa ni comparte sin consentimiento.
3. Inspeccionable: ver qué sabe, de dónde salió y poder borrarlo.
4. Neutral entre agentes: la memoria es del usuario, no de un proveedor.
5. Español e inglés de primera clase.
6. Medir antes de optimizar.
7. Compatibilidad hacia atrás con migración automática y respaldo previo.

## Alcance completo de la 0.7.5

### 1. Propuestas de GitHub integradas
- **PR #3 (MaickFeliz), rebasado:** permisos sin carpetas corregidos, escritura atómica, filtro de archivos delicados ampliado, versión/docs alineadas. Prioridad máxima: es seguridad de permiso.
- **Issue #1, embeddings locales:** proveedor abstracto, adaptador Ollama, vectores en SQLite, indexación incremental, recuperación híbrida con FTS5/BM25, desactivado por defecto y fallback léxico. Entra solo si el benchmark bilingüe demuestra mejora sin perder precisión en código.
- **Issue #2, IdentityOS:** responder con interés y pedir el mapeo corto; no comprometer integración en 0.7.5.

### 2. Backups
- `respaldo crear/verificar/restaurar` con manifiesto, versión, conteos y SHA256.
- Rotación automática diaria/semanal y respaldo antes de migrar esquema o importar.
- Memoria separada del índice: notas y decisiones irremplazables; el índice se regenera.
- Verificación de hash e integridad SQLite antes de restaurar; cambio atómico.
- Cifrado opcional con frase del usuario. Claves solo como huellas, nunca tokens.
- Prueba CI: crear, borrar, restaurar, consultar.

### 3. Primera instalación
- Guiada y bilingüe: detecta agentes, pide permiso por carpeta con explicación clara, nunca indexa raíces de fábrica sin permiso explícito.
- Importar respaldo/migración en el primer arranque antes de indexar.
- Indexación por prioridad con progreso real; consultable desde lo ya indexado.
- Verificación final con consulta real y resumen de qué se comparte con cada agente.
- Meta: descargar a consultable en menos de 5 minutos, sin Rust.
- Desinstalación limpia: hooks/MCP fuera; índice y memoria borrables por separado.

### 4. Migración e indexación eficiente
- Export/import con remapeo de rutas; rutas relativas portables en el índice.
- `indexar --perfil`: tiempos por fase y proyecto.
- Incremental real: hash rápido, caminata en paralelo, checkpoint por proyecto, guardado por lotes.
- Niveles por proyecto completo/ligero/excluido; código ajeno y gigantes en ligero por defecto con aviso.
- `serve` disponible mientras indexa en fondo.
- Aceptación: sin cambios, segundos; tocar 10 archivos reparsea 10; migrar sin reparseo.

### 5. Español / inglés
- Alias completos de comandos y herramientas MCP en ambos idiomas, un solo núcleo.
- Búsqueda cruzada ES↔EN: diccionario técnico versionado, acentos normalizados, stemming por idioma, sinónimos de dominio.
- HUD/CLI localizados, errores accionables, fechas y números por idioma.
- Docs pares ES/EN con prueba CI de sincronización.
- Benchmark bilingüe ES, EN y cruzado; ninguna mejora rompe el otro idioma.

### 6. Lo que lo vuelve único
- Procedencia y confianza: origen, autor, fecha, evidencia y caducidad en notas y decisiones.
- Grafo de decisiones vigente/reemplazada/revertida con aviso al proponer lo ya descartado.
- Médico de la memoria: contradicciones, caducidad, rutas muertas, proyectos sin indexar.
- Compilador de contexto: tarea más presupuesto de tokens produce el paquete óptimo con explicación de exclusiones.
- Aprendizaje del resultado: lo reutilizado que compiló y pasó pruebas sube; lo corregido baja.
- Benchmark público reproducible en cada release: precisión, ruido, latencia, tamaño, ES/EN.

## Orden interno de construcción

Aunque se publica una sola 0.7.5, se construye y prueba por bloques:

1. PR #3 y permisos.
2. Backups verificar/restaurar.
3. Primera instalación ES/EN.
4. Perfil, migración e indexación incremental.
5. Benchmark bilingüe.
6. Embeddings híbridos opcionales.
7. Procedencia, decisiones, médico y compilador de contexto.
8. Release 0.7.5 con changelog ES/EN, binarios y SHA256SUMS.

## Criterios de salida de la 0.7.5

- Pruebas completas y clippy sin warnings en Windows, Linux y macOS.
- Instalación limpia, restauración de respaldo y migración probadas en CI.
- Cero indexación sin permiso y cero secretos en índice, respaldo o respuestas.
- Benchmark ES/EN publicado sin regresión frente a 0.7.1.
- Un usuario nuevo instala, concede permiso, consulta en su idioma y respalda sin ayuda.

Sin prisa por funciones: prisa por confianza. El número lo decide Ezequiel; la calidad la decide la evidencia.

---

## Avance

| Bloque | Estado | Notas |
|---|---|---|
| 1. PR #3 y permisos | hecho (3bfa51c) | PR #3 aplicado sobre `master` en la rama `v0.7.5` (dc35de0): crédito y autoría de **MaickFeliz** solo por lo que propuso; README resuelto a favor de `master`. Aparte (no es suyo): una config vieja sin `raices_proyectos` ya no hereda permiso sobre las carpetas de fábrica (+2 pruebas). 180 pruebas y clippy limpios en Windows |
| 2. Respaldos | hecho | `brainhud respaldo crear [--con-indice] [--a <carpeta>] \| lista \| verificar \| restaurar <nombre> \| podar`. Carpeta `respaldo-AAAAMMDD-HHMMSS-<motivo>` con `manifiesto.json` (formato, versión, esquema, conteos, tamaño + SHA-256 de cada archivo). Guarda memoria, config, rachas/vigías/figuras, claves (solo huellas), auditoría y bandeja; lo aprendido (lazos, toques, actividad, aportes) va aparte en `aprendido.db`; el índice solo con `--con-indice`. Se arma en temporal y se renombra. Restaurar: verifica (tamaño, hash, rutas seguras, `integrity_check`), ensaya la importación (y la deshace) antes de tocar nada, copia **solo lo que lista el manifiesto** con su SHA-256 comprobado otra vez, respalda lo actual (`antes-de-restaurar`), cambia carpetas por renombre deshaciendo las anteriores si una falla, e importa lo aprendido en una transacción nombrando las columnas comunes (sirve un respaldo de antes de una migración). Nunca sigue enlaces simbólicos. Automático 1×día al iniciar sesión, rotación 7 diarios + 4 semanales; los manuales nunca se podan y los de seguridad (`antes-de-…`) se guardan 30 días fuera de la rotación; respaldo `antes-de-migrar` al subir de esquema. Revisado con `rust-reviewer` (8 hallazgos corregidos). Con datos reales: 0,33 s, 5,9 MB, sin secretos. 200 pruebas (punta a punta: crear → borrar → restaurar → consultar). **Diferido:** cifrado con frase del usuario |
| 3–8 | pendiente | |
