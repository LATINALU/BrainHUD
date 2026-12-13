# BrainHUD — Reducir tiempos y costos de consulta aprovechando Rust

Fecha: 2026-12-13. Complemento del plan maestro 0.7.5 ([PLAN_0.7.5.md](PLAN_0.7.5.md)).
Base medida hoy: consulta remota por Tailscale 2–3 s; presupuesto actual 2,500 caracteres por pedido y 40,000 por sesión.

**Regla de Ezequiel:** reducir tiempos y costos **sin sacrificar velocidad, potencia ni precisión quirúrgica**. Toda
optimización que baje precisión, recorte capacidad o vuelva el sistema menos exacto se rechaza, aunque ahorre. El
benchmark manda: igual o mejor precisión, igual o mayor potencia, menor tiempo y menor costo, o no entra.

## La idea central

El costo de una consulta tiene tres partes: **tiempo de máquina**, **red** y **tokens del agente**. Rust ataca las
tres: cómputo sin GC ni copias, binario único caliente en memoria y respuestas mínimas ya compiladas. La meta: local
por debajo de 50 ms, remoto dominado solo por la red, y cada respuesta con el menor texto útil posible.

## 1. Medir primero, por fase

- Instrumentar cada herramienta con tiempos por fase: autenticación, SQLite/FTS, ranking, armado de respuesta, serialización.
- Registrar en auditoría sin contenido: herramienta, ms por fase, caracteres devueltos, aciertos.
- Benchmark fijo ES/EN con percentiles p50/p95 y caracteres por respuesta; ninguna optimización sin antes/después.

## 2. Servidor caliente, cero arranque por consulta

- `serve` y el MCP local como proceso residente: índice abierto, conexiones SQLite en pool de solo lectura, diccionario ES/EN y sinónimos precargados.
- Nada de reabrir la base, releer config ni reconstruir estructuras por pedido.
- Caché en memoria con invalidación por versión del índice: consultas repetidas, `proyectos`, `mapa_repo` y paquetes de contexto frecuentes.
- Precalentamiento al arrancar: páginas calientes de SQLite con `PRAGMA mmap_size`, `cache_size` generoso y `temp_store=MEMORY` en solo lectura.

## 3. SQLite y FTS5 afinados

- Índices cubrientes para las consultas reales: proyecto, lenguaje, tipo, símbolo normalizado.
- FTS5 con `detail=column` o `detail=none` donde no se necesiten posiciones; prefijos solo donde aporten.
- Consultas preparadas reutilizadas y `EXPLAIN QUERY PLAN` en pruebas para cazar escaneos completos.
- Ranking en SQL cuando sea posible; en Rust solo el reordenamiento final de pocos candidatos, sin asignaciones por fila: `&str`, `Cow`, buffers reutilizados y arenas por pedido.
- Niveles por proyecto: código ajeno fuera del camino caliente o en índice separado consultado solo bajo demanda.

## 4. Paralelismo con cabeza

- Rayon para ranking y similitud sobre candidatos, con umbral: por debajo de N candidatos, secuencial gana.
- Consultas independientes de `sobre` en paralelo: notas, decisiones, código y skills a la vez, uniendo al final.
- Embeddings opcionales con SIMD y vectores cuantizados int8: menos memoria, comparación más rápida, GPU solo si el benchmark lo justifica.

## 5. Menos red, menos espera

- Respuestas comprimidas cuando el cliente lo acepta y keep-alive con HTTP/2 en `serve`.
- Paginación y límites por defecto pequeños: primero el resumen, detalle bajo demanda con `ver_codigo`.
- ETag por versión del índice para `proyectos` y mapas: si nada cambió, 304 y cero cuerpo.
- En remoto, el objetivo es que el tiempo sea casi todo Tailscale; todo lo demás, milisegundos.

## 6. Menos tokens: el costo que paga el agente

- Presupuesto por tokens reales estimados, no solo caracteres, con compilador de contexto por valor por token.
- Respuestas en capas: titular, evidencia citada y detalle opcional; nunca volcar archivos enteros.
- Deduplicación entre resultados y contra lo ya entregado en la sesión: referencias cortas en vez de repetir texto.
- Formato compacto y estable para MCP: sin adornos, rutas relativas, firmas sin cuerpos salvo petición.
- Corte por relevancia adaptativo: si el mejor acierto es débil, decir «sin registro» en una línea en vez de rellenar.

## 7. Binario y despliegue Rust

- Release con `lto=fat`, `codegen-units=1`, `panic=abort` donde sea seguro y strip; PGO si el benchmark muestra ganancia.
- Asignador rápido evaluado con medición, no por moda.
- Un solo binario sin dependencias de sistema: arranque frío mínimo y actualización simple.

## Metas de aceptación

- Local p50 menor a 50 ms y p95 menor a 200 ms en el benchmark con 61 proyectos.
- Remoto: sobrecosto del servidor menor a 100 ms sobre la latencia de red.
- Caracteres por respuesta de `sobre` reducidos al menos 30 % sin perder precisión en el benchmark.
- Cero regresión de precisión ES/EN y cero secretos en respuestas.
