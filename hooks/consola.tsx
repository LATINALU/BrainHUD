import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register, ToolCallResult } from 'claude-code'

import type { Ahora, Clase, Cuentas, Estilo, Lugar, Tarea, TipoTarea } from '../types'
import { archivo, clase, corto, describir, duracion, leerLugar, MENTE_LLENA, MINUTO, nivel, RECORDAR, texto, uso } from './consola/datos'
import type { Uso } from './consola/datos'
import { detectarEstilo, ICONO, tira } from './consola/estilo'
import type { Segmento } from './consola/estilo'
import { quitarTarea, sumarTarea, tareaLanzada, tareaTerminada, transcurrido } from './consola/tareas'

// La consola de BrainHUD: viene con el plugin y está siempre. Todo se dibuja en la terminal y nada
// va al modelo (cero tokens). Ideas de lo más usado por la comunidad (claude-hud, ccstatusline,
// claude-powerline, better-statusline): contexto, límites, costo, caché del prompt, agentes, «qué
// hace ahora», proyecto y rama; y lo propio: las neuronas y la memoria de BrainHUD.

const NEURONAS = 16
const BARRA = 10
const TIC_MS = 30_000
const ANCHO_LEYENDA = 120
const ANCHO_PROYECTO = 150

const COLOR: Record<Clase, string> = {
  memoria: 'magenta',
  leer: 'cyan',
  editar: 'green',
  shell: 'yellow',
  agente: 'blue',
  mcp: 'white',
  otra: 'gray',
  error: 'red',
}

const NOMBRE: Record<Clase, string> = {
  memoria: 'memoria',
  leer: 'leer',
  editar: 'editar',
  shell: 'shell',
  agente: 'agentes',
  mcp: 'mcp',
  otra: 'otras',
  error: 'fallos',
}

const LEYENDA: readonly Clase[] = ['memoria', 'leer', 'editar', 'shell', 'agente']

const VERBO = {
  thinking: 'Pensando',
  requesting: 'Conectando',
  responding: 'Escribiendo',
  'tool-input': 'Preparando',
  'tool-use': 'Trabajando',
} as const

const pulsos = atom({ plugin: 'brainhud', key: 'pulsos' } as const, [] as readonly Clase[])
const cuentas = atom({ plugin: 'brainhud', key: 'cuentas' } as const, { acciones: 0, memoria: 0, recuerdos: 0 } as Cuentas)
const ahora = atom({ plugin: 'brainhud', key: 'ahora' } as const, null as Ahora)
const agentes = atom({ plugin: 'brainhud', key: 'agentes' } as const, 0)
const archivos = atom({ plugin: 'brainhud', key: 'archivos' } as const, [] as readonly string[])
const tipos = atom({ plugin: 'brainhud', key: 'tipos' } as const, {} as Partial<Record<Clase, number>>)
const avisado = atom({ plugin: 'brainhud', key: 'avisado' } as const, false)
const lugar = atom({ plugin: 'brainhud', key: 'lugar' } as const, null as Lugar | null)
const tic = atom({ plugin: 'brainhud', key: 'tic' } as const, 0)
const estilo = atom({ plugin: 'brainhud', key: 'estilo' } as const, 'simple' as Estilo)
const tareas = atom({ plugin: 'brainhud', key: 'tareas' } as const, [] as readonly Tarea[])

/** Cada clase de tarea en segundo plano con su color y su ícono (powerline) o emoji (simple). */
const TAREA: Record<TipoTarea, { color: string; icono: string; emoji: string }> = {
  shell: { color: 'yellow', icono: ICONO.terminal, emoji: '⚙' },
  agente: { color: 'blue', icono: ICONO.robot, emoji: '🤖' },
  monitor: { color: 'cyan', icono: ICONO.ojo, emoji: '👁' },
  flujo: { color: 'magenta', icono: ICONO.flujo, emoji: '🔀' },
}
/** Cuántas tareas se nombran a la derecha; el resto se cuenta como «+N». */
const TAREAS_VISIBLES = 3
const ANCHO_TAREAS = 110

function cerebro(e: Estilo): string {
  return e === 'powerline' ? ICONO.cerebro : '🧠'
}

/** La segunda línea en powerline: cada dato es un tramo de color. */
function tramos(u: Uso, ag: number, ya: Ahora, ancho: number): Segmento[] {
  const s: Segmento[] = []
  if (u.mente !== undefined) {
    const lleno = Math.round((Math.min(100, u.mente) / 100) * BARRA)
    s.push({ fondo: nivel(u.mente), tinta: 'black', texto: `mente ${'▰'.repeat(lleno)}${'▱'.repeat(BARRA - lleno)} ${Math.round(u.mente)}%` })
  }
  if (u.limite !== undefined) s.push({ fondo: nivel(u.limite), tinta: 'black', texto: `${ICONO.reloj} 5h ${Math.round(u.limite)}%` })
  if (u.semana !== undefined && ancho >= 100) {
    s.push({ fondo: nivel(u.semana), tinta: 'black', texto: `${ICONO.semana} 7d ${Math.round(u.semana)}%` })
  }
  if (u.cache !== undefined) {
    const resta = u.cache.resta
    s.push(
      u.cache.caliente
        ? { fondo: (resta ?? MINUTO * 10) < 2 * MINUTO ? 'yellow' : 'green', tinta: 'black', texto: `${ICONO.fuego}${resta !== undefined ? ` ${Math.ceil(resta / MINUTO)}m` : ''}` }
        : { fondo: 'cyan', tinta: 'black', texto: `${ICONO.nieve} fría` },
    )
  }
  if (u.costo !== undefined && ancho >= 90) s.push({ fondo: 'gray', tinta: 'white', texto: `${ICONO.dinero}≈${u.costo.toFixed(2)}` })
  if (ag > 0) s.push({ fondo: 'blue', tinta: 'white', texto: `${ICONO.robot} ${ag}` })
  if (ya !== null) s.push({ fondo: COLOR[ya.clase], tinta: 'black', texto: `${ICONO.rayo} ${ya.texto}` })
  return s
}

/** La consola nunca debe romper la sesión ni una herramienta: sus fallos se callan. */
const sinFallar = async (trabajo: () => Promise<unknown>): Promise<void> => {
  try {
    await trabajo()
  } catch {
    // es solo pantalla: si algo falla, la sesión sigue igual
  }
}

/** Máximo de archivos editados que se recuerdan (/cerebro muestra los últimos). */
const MAX_ARCHIVOS = 200

// El reloj de la consola: uno solo aunque la sesión arranque otra vez (/clear, reanudar).
let pararReloj: (() => void) | undefined

/** Lo que deja una acción ya hecha: su neurona, las cuentas, el archivo editado y la rama. */
async function anotar(
  $: EngineInterface,
  herramienta: string,
  tipo: Clase,
  args: Record<string, unknown>,
  r: ToolCallResult,
): Promise<void> {
  const fallo = r.deny !== undefined || r.isError === true
  const marca: Clase = fallo ? 'error' : tipo
  await update($, pulsos, p => [...(p ?? []), marca].slice(-NEURONAS))
  await update($, tipos, t => ({ ...t, [marca]: (t?.[marca] ?? 0) + 1 }))
  await update($, cuentas, c => ({
    acciones: (c?.acciones ?? 0) + 1,
    memoria: (c?.memoria ?? 0) + (tipo === 'memoria' ? 1 : 0),
    recuerdos: (c?.recuerdos ?? 0) + (herramienta === RECORDAR && !fallo ? 1 : 0),
  }))
  const ruta = texto(args.file_path) ?? texto(args.notebook_path)
  if (tipo === 'editar' && !fallo && ruta !== undefined) {
    await update($, archivos, a => (a?.includes(ruta) ? a : [...(a ?? []), ruta].slice(-MAX_ARCHIVOS)))
  }
  if (tipo === 'shell' && /\bgit\b/.test(texto(args.command) ?? '')) {
    const l = await leerLugar($)
    await update($, lugar, () => l)
  }
  if (!fallo) await anotarTarea($, herramienta, args, r)
  if (herramienta === RECORDAR && !fallo) {
    $.ui.toast(`${cerebro(await read($, estilo))} Guardado en la memoria universal de BrainHUD`)
  }
}

/** Una llamada que quedó corriendo en segundo plano se suma; TaskStop la quita. */
async function anotarTarea($: EngineInterface, herramienta: string, args: Record<string, unknown>, r: ToolCallResult): Promise<void> {
  if (herramienta === 'TaskStop') {
    const id = texto(args.task_id) ?? texto(args.shell_id)
    if (id !== undefined) await update($, tareas, l => quitarTarea(l ?? [], id))
    return
  }
  const t = tareaLanzada(herramienta, args, r.result, Date.now())
  if (t !== null) await update($, tareas, l => sumarTarea(l ?? [], t))
}

/** Las tareas en segundo plano, a la derecha de la segunda línea. */
function bloqueTareas(Text: TextoUi, lista: readonly Tarea[], pw: boolean, ahora: number): JSX.Element | null {
  if (lista.length === 0) return null
  const vistas = lista.slice(-TAREAS_VISIBLES)
  const resto = lista.length - vistas.length
  if (pw) {
    const s: Segmento[] = [
      { fondo: 'gray', tinta: 'white', texto: `${ICONO.espera} ${lista.length}` },
      ...vistas.map(t => ({ fondo: TAREA[t.tipo].color, tinta: 'black', texto: `${TAREA[t.tipo].icono} ${t.texto} ${transcurrido(t.desde, ahora)}` })),
      ...(resto > 0 ? [{ fondo: 'gray', tinta: 'white', texto: `+${resto}` }] : []),
    ]
    return tira(Text, s)
  }
  return (
    <Text>
      <Text dimColor>⏳ {lista.length} en segundo plano: </Text>
      {vistas.map((t, i) => (
        <Text key={t.id} color={TAREA[t.tipo].color}>
          {i > 0 ? <Text dimColor> · </Text> : null}
          {TAREA[t.tipo].emoji} {t.texto} <Text dimColor>{transcurrido(t.desde, ahora)}</Text>
        </Text>
      ))}
      {resto > 0 ? <Text dimColor> +{resto}</Text> : null}
    </Text>
  )
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    // Sin terminal (`-p`, SDK) no hay consola que dibujar: ni reloj ni detección.
    if (!e.isInteractive || e.surface !== 'terminal') return r
    await sinFallar(() =>
      $.command.register({
        name: 'cerebro',
        description: 'BrainHUD: resumen de lo que hizo el cerebro en esta sesión (no gasta tokens)',
      }),
    )
    pararReloj?.()
    const reloj = $.clock.every(TIC_MS, () => void sinFallar(() => update($, tic, n => (n ?? 0) + 1)))
    pararReloj = () => reloj.cancel()
    // Lugar y estilo se detectan después: no retrasan el arranque de la sesión.
    void sinFallar(async () => {
      const [l, est] = await Promise.all([leerLugar($), detectarEstilo($)])
      await update($, lugar, () => l)
      await update($, estilo, () => est)
    })
    return r
  })

  // Cada acción enciende una neurona y dice qué se está haciendo.
  on('tool.call', async ($, e, next) => {
    const tipo = clase(e.tool)
    const args = e as unknown as Record<string, unknown>
    const esAgente = e.tool === 'Agent'
    await sinFallar(async () => {
      await update($, ahora, () => ({ clase: tipo, texto: corto(describir(e.tool, args)) }))
      if (esAgente) await update($, agentes, n => (n ?? 0) + 1)
    })

    let r: ToolCallResult
    try {
      r = await next(e)
    } finally {
      await sinFallar(async () => {
        if (esAgente) await update($, agentes, n => Math.max(0, (n ?? 1) - 1))
        await update($, ahora, () => null)
      })
    }
    // La herramienta ya corrió: anotarla nunca debe devolverle un error al modelo.
    await sinFallar(() => anotar($, e.tool, tipo, args, r))
    return r
  })

  // Una tarea en segundo plano avisa que terminó: sale de la consola. El aviso sigue igual al modelo.
  on('session.receive', async ($, e, next) => {
    if (e.origin.kind === 'task-notification') {
      const id = tareaTerminada(e.text)
      if (id !== null) await sinFallar(() => update($, tareas, l => quitarTarea(l ?? [], id)))
    }
    return next(e)
  })

  // Al terminar un turno: si la mente se está llenando, se avisa una sola vez.
  on('turn.complete', async ($, e, next) => {
    const { mente } = await uso($)
    if (mente !== undefined && mente >= MENTE_LLENA && !(await read($, avisado))) {
      await update($, avisado, () => true)
      $.ui.toast(`🧠 Mente al ${Math.round(mente)} %: un /compact la despeja sin perder el hilo`)
    }
    return next(e)
  })

  on('command.run', { command: 'cerebro' }, async $ => {
    const c = await read($, cuentas)
    const t = await read($, tipos)
    const a = await read($, archivos)
    const est = await read($, estilo)
    const u = await uso($)
    const porTipo = (Object.keys(NOMBRE) as Clase[])
      .filter(k => (t[k] ?? 0) > 0)
      .map(k => `${NOMBRE[k]} ${t[k]}`)
      .join(' · ')
    const cache = u.cache
    const lineas = [
      '🧠 BrainHUD · esta sesión',
      `  ${c.acciones} acciones · memoria consultada ${c.memoria} veces · ${c.recuerdos} recuerdos guardados`,
      `  ${porTipo || 'sin acciones todavía'}`,
      u.mente !== undefined ? `  mente (contexto) ${Math.round(u.mente)} %` : '',
      u.limite !== undefined ? `  límite de 5 h usado ${Math.round(u.limite)} %` : '',
      u.semana !== undefined ? `  límite semanal usado ${Math.round(u.semana)} %` : '',
      cache === undefined
        ? ''
        : cache.caliente
          ? `  caché del prompt caliente${cache.resta !== undefined ? `, ${Math.ceil(cache.resta / MINUTO)} min más` : ''} (seguir ahora sale más barato)`
          : '  caché del prompt fría (la próxima respuesta la vuelve a cargar)',
      u.costo !== undefined ? `  costo estimado ≈ US$ ${u.costo.toFixed(2)} (estimación, no factura)` : '',
      a.length > 0 ? `  archivos editados (${a.length}): ${a.map(archivo).slice(-8).join(', ')}` : '',
      `  estilo de la consola: ${est}${est === 'simple' ? ' (para íconos: `brainhud dependencias --instalar` y una terminal moderna)' : ''}`,
    ]
    return { text: lineas.filter(l => l !== '').join('\n'), isTextDisplayOnly: true }
  })

  // La línea de estado: la del usuario (si tiene) y debajo el cerebro.
  on('ui.render', { component: 'StatusLine' }, async ($, e, next) => {
    if (e.props.maxRows < 1) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    const [p, c, ya, ag, donde, est, enFondo] = await Promise.all([
      read($, pulsos),
      read($, cuentas),
      read($, ahora),
      read($, agentes),
      read($, lugar),
      read($, estilo),
      read($, tareas),
    ])
    await read($, tic)
    const u = await uso($)
    const ancho = e.props.columns
    const propia = e.props.text ? await next(e) : null
    const pw = est === 'powerline'

    const neuronas = (
      <Text>
        <Text dimColor>{'·'.repeat(Math.max(0, NEURONAS - p.length))}</Text>
        {p.map((k, i) => (
          <Text key={String(i)} color={COLOR[k]} bold={i === p.length - 1}>
            ●
          </Text>
        ))}
        <Text dimColor>
          {'  '}memoria {c.memoria} · recuerdos {c.recuerdos} · {c.acciones} acciones
        </Text>
        {ancho >= ANCHO_LEYENDA ? (
          <Text dimColor>
            {'  '}
            {LEYENDA.map(k => (
              <Text key={k}>
                <Text color={COLOR[k]}>●</Text> {NOMBRE[k]}{' '}
              </Text>
            ))}
          </Text>
        ) : null}
      </Text>
    )

    const marca = pw ? (
      tira(Text, [{ fondo: 'magenta', tinta: 'black', texto: `${ICONO.cerebro} BrainHUD` }])
    ) : (
      <Text color="magenta" bold>
        🧠 BrainHUD{' '}
      </Text>
    )

    const proyecto =
      donde === null || ancho < ANCHO_PROYECTO ? null : pw ? (
        <Text>
          {'  '}
          {tira(Text, [
            { fondo: 'gray', tinta: 'white', texto: `${ICONO.carpeta} ${donde.carpeta}` },
            ...(donde.rama !== null ? [{ fondo: 'green', tinta: 'black', texto: `${ICONO.rama} ${donde.rama}` }] : []),
          ])}
        </Text>
      ) : (
        <Text dimColor>
          {'  '}📁 {donde.carpeta}
          {donde.rama !== null ? <Text color="green"> ⎇ {donde.rama}</Text> : null}
        </Text>
      )

    const izquierda = pw ? tira(Text, tramos(u, ag, ya, ancho)) : lineaSimple(Text, u, ag, ya, ancho)
    const derecha = ancho >= ANCHO_TAREAS ? bloqueTareas(Text, enFondo, pw, Date.now()) : null
    const segunda =
      derecha === null ? (
        izquierda
      ) : (
        <Box flexDirection="row" justifyContent="space-between" width={ancho}>
          {izquierda}
          {derecha}
        </Box>
      )

    return (
      <Box flexDirection="column">
        {propia}
        <Text>
          {marca}
          {pw ? ' ' : null}
          {neuronas}
          {proyecto}
        </Text>
        {e.props.maxRows >= 2 ? segunda : null}
      </Box>
    )
  })

  on('ui.render', { component: 'Spinner' }, async ($, e, next) => {
    if (e.props.message !== null) return next(e)
    const est = await read($, estilo)
    return next({ ...e, props: { ...e.props, word: `${cerebro(est)} ${VERBO[e.props.mode] ?? 'Trabajando'}` } })
  })

  on('ui.render', { component: 'TurnDuration' }, async ($, e, next) => {
    if (e.props.isExpanded || e.props.waitingFor !== undefined) return next(e)
    const { Text } = $.ui.resolve(e)
    const est = await read($, estilo)
    return (
      <Text dimColor>
        {cerebro(est)} Pensado en {duracion(e.props.durationMs)}
      </Text>
    )
  })

  on('ui.render', { component: 'Placeholder' }, ($, e, next) =>
    next({ ...e, props: { ...e.props, text: 'Pídele algo a tu cerebro… (BrainHUD recuerda tus proyectos · /cerebro para el resumen)' } }),
  )
}

type TextoUi = Parameters<typeof tira>[0]

/** La segunda línea en estilo simple: texto con color, sin íconos especiales. */
function lineaSimple(Text: TextoUi, u: Uso, ag: number, ya: Ahora, ancho: number): JSX.Element {
  const lleno = u.mente === undefined ? 0 : Math.round((Math.min(100, u.mente) / 100) * BARRA)
  const cache = u.cache
  return (
    <Text>
      {u.mente !== undefined ? (
        <Text>
          <Text dimColor>mente </Text>
          <Text color={nivel(u.mente)}>{'▰'.repeat(lleno)}</Text>
          <Text dimColor>{'▱'.repeat(BARRA - lleno)}</Text>
          <Text color={nivel(u.mente)}> {Math.round(u.mente)}%</Text>
        </Text>
      ) : null}
      {u.limite !== undefined ? (
        <Text>
          <Text dimColor> · 5h </Text>
          <Text color={nivel(u.limite)}>{Math.round(u.limite)}%</Text>
        </Text>
      ) : null}
      {u.semana !== undefined && ancho >= 100 ? (
        <Text>
          <Text dimColor> · 7d </Text>
          <Text color={nivel(u.semana)}>{Math.round(u.semana)}%</Text>
        </Text>
      ) : null}
      {cache === undefined ? null : cache.caliente ? (
        <Text color={(cache.resta ?? MINUTO * 10) < 2 * MINUTO ? 'yellow' : 'green'}>
          {' '}· 🔥 caché{cache.resta !== undefined ? ` ${Math.ceil(cache.resta / MINUTO)}m` : ''}
        </Text>
      ) : (
        <Text color="cyan"> · ❄ caché fría</Text>
      )}
      {u.costo !== undefined && ancho >= 90 ? <Text dimColor> · ≈ US$ {u.costo.toFixed(2)}</Text> : null}
      {ag > 0 ? (
        <Text color="blue">
          {' '}
          · 🤖 {ag} {ag === 1 ? 'agente' : 'agentes'}
        </Text>
      ) : null}
      {ya !== null ? (
        <Text>
          <Text dimColor> · </Text>
          <Text color={COLOR[ya.clase]}>⚡ {ya.texto}</Text>
        </Text>
      ) : null}
    </Text>
  )
}
