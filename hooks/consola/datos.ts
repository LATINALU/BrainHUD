import type { EngineInterface } from 'claude-code'

import type { Clase, Lugar } from '../../types'

// Lo que la consola sabe de la sesión: qué hace cada acción, cuánto se usa y dónde se trabaja.
// Nada de esto va al modelo.

export const MEMORIA = 'mcp__plugin_brainhud_brainhud__'
export const RECORDAR = `${MEMORIA}recordar`
export const MENTE_LLENA = 80
export const MINUTO = 60_000
const LARGO_AHORA = 48

export function clase(tool: string): Clase {
  if (tool.startsWith(MEMORIA)) return 'memoria'
  if (tool === 'Read' || tool === 'Grep' || tool === 'Glob') return 'leer'
  if (tool === 'Edit' || tool === 'Write' || tool === 'NotebookEdit') return 'editar'
  if (tool === 'Bash' || tool === 'PowerShell') return 'shell'
  if (tool === 'Agent' || tool === 'Skill' || tool === 'Workflow') return 'agente'
  if (tool.startsWith('mcp__')) return 'mcp'
  return 'otra'
}

export function texto(v: unknown): string | undefined {
  return typeof v === 'string' && v.trim() !== '' ? v.trim() : undefined
}

export function corto(s: string, n: number = LARGO_AHORA): string {
  const una = s.replace(/\s+/g, ' ')
  return una.length > n ? `${una.slice(0, n - 1)}…` : una
}

export function archivo(ruta: string): string {
  return ruta.split(/[\\/]/).pop() ?? ruta
}

/** Qué hace la acción, en pocas palabras. */
export function describir(tool: string, args: Record<string, unknown>): string {
  const ruta = texto(args.file_path) ?? texto(args.notebook_path)
  switch (tool) {
    case 'Read':
      return `leyendo ${archivo(ruta ?? '')}`
    case 'Edit':
    case 'Write':
    case 'NotebookEdit':
      return `editando ${archivo(ruta ?? '')}`
    case 'Grep':
    case 'Glob':
      return `buscando ${texto(args.pattern) ?? ''}`
    case 'Bash':
    case 'PowerShell':
      return texto(args.description) ?? texto(args.command) ?? 'comando'
    case 'Agent':
      return `agente: ${texto(args.description) ?? 'tarea'}`
    case 'Skill':
      return `skill ${texto(args.skill) ?? ''}`
    default:
      if (tool.startsWith(MEMORIA)) return `memoria: ${tool.slice(MEMORIA.length)}`
      if (tool.startsWith('mcp__')) return tool.split('__').slice(1).join(' ')
      return tool
  }
}

export function duracion(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000))
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`
}

/** El color de un nivel: verde, amarillo, rojo. */
export function nivel(pct: number): string {
  return pct >= MENTE_LLENA ? 'red' : pct >= 50 ? 'yellow' : 'green'
}

export type Uso = {
  mente?: number
  limite?: number
  semana?: number
  costo?: number
  cache?: { caliente: boolean; resta?: number }
}

/** Contexto, límites, costo (estimado) y caché del prompt, como los da el motor. */
export async function uso($: EngineInterface): Promise<Uso> {
  try {
    const u = await $.session.usage()
    const c = u.context
    const mente = c.percent ?? (c.tokens !== undefined && c.window > 0 ? (100 * c.tokens) / c.window : undefined)
    const limite = u.rateLimits.find(r => r.kind === 'five_hour')?.percentUsed
    const semana = u.rateLimits.find(r => r.kind === 'seven_day')?.percentUsed
    const pc = u.promptCache
    const ya = await $.clock.now()
    const cache =
      pc === undefined
        ? undefined
        : { caliente: pc.isWarm, resta: pc.expiresAt !== undefined ? Math.max(0, pc.expiresAt - ya) : undefined }
    return { mente, limite, semana, costo: u.cost?.usd, cache }
  } catch {
    return {}
  }
}

/** La carpeta del proyecto y su rama, leyendo .git/HEAD (sin lanzar git). */
export async function leerLugar($: EngineInterface): Promise<Lugar | null> {
  try {
    const cwd = await $.session.cwd()
    const carpeta = archivo(cwd.replace(/[\\/]+$/, ''))
    let rama: string | null = null
    try {
      const head = (await $.fs.read(`${cwd}/.git/HEAD`)).trim()
      rama = head.startsWith('ref: refs/heads/') ? head.slice(16) : head.slice(0, 7)
    } catch {
      rama = null
    }
    return { carpeta, rama }
  } catch {
    return null
  }
}
